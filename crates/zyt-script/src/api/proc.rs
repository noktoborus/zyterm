//! Programs a script starts. The worker drains both pipes while Lua waits
//! or sends input. The registry owns the lifetime of each process group.

use super::{Context, external};
use crate::error::ScriptError;
use crate::host::NoticeKind;
use crate::interrupt::Cancel;
use crate::process::{own_group, shell_command, spawn_thread};
use crate::registry::{ProcId, Status};
use crate::runtime;
use mlua::{Lua, Table, UserData, UserDataMethods};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::ChildStdin;
use tokio::sync::{Mutex, watch};
use zyt_bytes::ByteSwap;

const PIPE: usize = 8 * 1024;

/// EOF and buffered bytes are independent. A program can exit before
/// the last read, and Lua can wait for exit before taking the output.
#[derive(Clone)]
struct Pipe {
    data: Arc<ByteSwap>,
    eof: watch::Receiver<()>,
}

impl Pipe {
    fn new(reader: Option<impl AsyncRead + Unpin + Send + 'static>) -> mlua::Result<Self> {
        let data = ByteSwap::with_capacity(PIPE);
        let (done, eof) = watch::channel(());
        if let Some(mut reader) = reader {
            let buffer = data.clone();
            runtime().map_err(external)?.spawn(async move {
                let mut bytes = vec![0; PIPE];
                loop {
                    match reader.read(&mut bytes).await {
                        Ok(0) => break,
                        Ok(n) => buffer.push(&bytes[..n]),
                        Err(error) => {
                            log::warn!("child pipe read failed: {error}");
                            break;
                        }
                    }
                }
                drop(done);
            });
        }
        Ok(Self { data, eof })
    }

    async fn next(&mut self, spare: &mut Vec<u8>) -> bool {
        loop {
            let closed = tokio::select! {
                _ = self.eof.changed() => true,
                _ = self.data.wait_for_data() => false,
            };
            self.data.take_into(spare);
            if closed || !spare.is_empty() {
                return !spare.is_empty();
            }
        }
    }

    async fn forward(mut self, mut send: impl FnMut(&[u8])) {
        let mut bytes = Vec::new();
        while self.next(&mut bytes).await {
            send(&bytes);
            tokio::task::yield_now().await;
        }
    }
}

#[derive(Default)]
struct Input {
    bytes: Vec<u8>,
    start: usize,
    spare: Vec<u8>,
}

impl Input {
    fn take(
        &mut self,
        context: &Context,
        pipe: &mut Pipe,
        timeout: Duration,
        line: bool,
        count: Option<usize>,
    ) -> mlua::Result<&[u8]> {
        let ready = context.wait(Some(timeout), async {
            let mut scanned = 0;
            loop {
                let left = &self.bytes[self.start..];
                if line {
                    if let Some(at) = left[scanned..].iter().position(|b| *b == b'\n') {
                        break scanned + at + 1;
                    }
                    scanned = left.len();
                } else if let Some(n) = count {
                    if left.len() >= n {
                        break n;
                    }
                } else if !left.is_empty() {
                    break left.len();
                }
                if !pipe.next(&mut self.spare).await {
                    break left.len();
                }
                if left.is_empty() {
                    std::mem::swap(&mut self.bytes, &mut self.spare);
                } else {
                    self.bytes.drain(..self.start);
                    self.bytes.append(&mut self.spare);
                }
                self.start = 0;
            }
        })?;
        let start = self.start;
        self.start += ready.unwrap_or(if line { 0 } else { self.bytes.len() - start });
        Ok(&self.bytes[start..self.start])
    }
}

struct Spawned {
    id: ProcId,
    name: String,
    pid: u32,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    out: Pipe,
    err: Pipe,
    stdout: Input,
    stderr: Input,
    status: Status,
    attached: bool,
    context: Arc<Context>,
}

async fn exit(status: &Status) -> mlua::Result<Option<i32>> {
    let mut status = status.clone();
    if status.borrow().is_none() {
        let _ = status.changed().await;
    }
    match &*status.borrow() {
        Some(Ok(exit)) => Ok(exit.code()),
        Some(Err(error)) => Err(external(ScriptError::Wait {
            source: std::io::Error::new(error.kind(), error.to_string()),
        })),
        None => Err(external(ScriptError::Finished)),
    }
}

impl Spawned {
    async fn finish(&self) -> mlua::Result<Option<i32>> {
        let _ = self.out.eof.clone().changed().await;
        let _ = self.err.eof.clone().changed().await;
        exit(&self.status).await
    }

    async fn write(&self, bytes: &[u8]) -> mlua::Result<()> {
        let mut slot = self.stdin.lock().await;
        let pipe = slot.as_mut().ok_or_else(|| closed(&self.name))?;
        async {
            pipe.write_all(bytes).await?;
            pipe.flush().await
        }
        .await
        .map_err(|source| {
            external(ScriptError::Spawn {
                command: self.name.clone(),
                source,
            })
        })
    }

    fn kill(&self) -> mlua::Result<()> {
        self.context
            .processes
            .lock()
            .map_err(|_| closed(&self.name))?
            .kill(self.id)
            .map_err(external)
    }
}

impl UserData for Spawned {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("pid", |_, this, ()| Ok(this.pid));
        methods.add_method("running", |_, this, ()| Ok(this.status.borrow().is_none()));
        methods.add_method("write", |_, this, data: mlua::LuaString| {
            this.context
                .wait(None, this.write(&data.as_bytes()))?
                .transpose()
                .map(|_| ())
        });
        methods.add_method("close_stdin", |_, this, ()| {
            this.stdin.blocking_lock().take();
            Ok(())
        });
        for (read, read_line, err) in [
            ("read", "read_line", false),
            ("read_err", "read_err_line", true),
        ] {
            methods.add_method_mut(
                read,
                move |lua, this, (count, timeout): (Option<usize>, Option<u64>)| {
                    let (input, pipe) = if err {
                        (&mut this.stderr, &mut this.err)
                    } else {
                        (&mut this.stdout, &mut this.out)
                    };
                    let bytes = input.take(
                        &this.context,
                        pipe,
                        Duration::from_millis(timeout.unwrap_or(0)),
                        false,
                        count,
                    )?;
                    (!bytes.is_empty())
                        .then(|| lua.create_string(bytes))
                        .transpose()
                },
            );
            methods.add_method_mut(read_line, move |_, this, timeout: Option<u64>| {
                let (input, pipe) = if err {
                    (&mut this.stderr, &mut this.err)
                } else {
                    (&mut this.stdout, &mut this.out)
                };
                let bytes = input.take(
                    &this.context,
                    pipe,
                    Duration::from_millis(timeout.unwrap_or(0)),
                    true,
                    None,
                )?;
                Ok((!bytes.is_empty()).then(|| text_of(bytes)))
            });
        }
        methods.add_method("wait", |_, this, timeout: Option<u64>| {
            this.context
                .wait(
                    Some(Duration::from_millis(timeout.unwrap_or(30_000))),
                    this.finish(),
                )?
                .transpose()
                .map(Option::flatten)
        });
        methods.add_method("kill", |_, this, ()| this.kill());
        methods.add_method_mut("attach_to_line", |_, this, how: Option<Table>| {
            attach(this, how)
        });
    }
}

struct Attached {
    status: Status,
    done: watch::Receiver<()>,
    detached: Arc<Cancel>,
    context: Arc<Context>,
}

impl UserData for Attached {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("detach", |_, this, ()| {
            this.detached.ask();
            Ok(())
        });
        methods.add_method("wait", |_, this, timeout: Option<u64>| {
            this.context
                .wait(
                    Some(Duration::from_millis(timeout.unwrap_or(600_000))),
                    async {
                        let _ = this.done.clone().changed().await;
                        exit(&this.status).await
                    },
                )?
                .transpose()
                .map(Option::flatten)
        });
    }
}
/// Builds the table.
pub(crate) fn table(lua: &Lua, context: &Arc<Context>) -> mlua::Result<Table> {
    let proc = lua.create_table()?;

    proc.set(
        "spawn",
        lua.create_function({
            let context = context.clone();
            move |_, how: Table| spawn(&context, &how)
        })?,
    )?;

    proc.set(
        "run",
        lua.create_function({
            let context = context.clone();
            move |lua, how: Table| {
                let timeout = how.get::<u64>("timeout").unwrap_or(600_000);
                let program = spawn(&context, &how)?;
                let input = how.get::<Option<mlua::LuaString>>("input")?;
                let result = context.wait(Some(Duration::from_millis(timeout)), async {
                    if let Some(input) = input {
                        program.write(&input.as_bytes()).await?;
                    }
                    program.stdin.lock().await.take();
                    program.finish().await
                })?;
                let code = match result {
                    Some(code) => code?,
                    None => {
                        program.kill()?;
                        None
                    }
                };
                let mut out = Vec::new();
                let mut err = Vec::new();
                program.out.data.take_into(&mut out);
                program.err.data.take_into(&mut err);
                Ok((code, lua.create_string(&out)?, lua.create_string(&err)?))
            }
        })?,
    )?;

    proc.set(
        "beside",
        lua.create_function({
            let context = context.clone();
            move |_, how: Table| {
                let title: String = how.get("title").unwrap_or_else(|_| "job".to_string());
                let line = line_of(&how)?;
                let mut jobs = context.jobs.lock().map_err(|_| closed(&title))?;
                let id = jobs.start(&title, &line, None).map_err(external)?;
                Ok(id.0)
            }
        })?,
    )?;

    proc.set(
        "job_state",
        lua.create_function({
            let context = context.clone();
            move |lua, id: u64| {
                let mut jobs = context.jobs.lock().map_err(|_| closed("a job"))?;
                let _ = jobs.poll();
                let Some(state) = jobs
                    .jobs()
                    .into_iter()
                    .find(|state| state.id == crate::runner::JobId(id))
                else {
                    return Ok(mlua::Value::Nil);
                };
                let table = lua.create_table()?;
                table.set("running", state.is_running())?;
                table.set("log", state.log.to_string_lossy().to_string())?;
                table.set(
                    "outcome",
                    state.outcome.map(|outcome| match outcome {
                        crate::detached::Outcome::Done => "done",
                        crate::detached::Outcome::Failed(_) => "failed",
                        crate::detached::Outcome::Cancelled => "cancelled",
                    }),
                )?;
                Ok(mlua::Value::Table(table))
            }
        })?,
    )?;

    Ok(proc)
}

/// Starts a program and takes it into the list of what this script started.
fn spawn(context: &Arc<Context>, how: &Table) -> mlua::Result<Spawned> {
    context.check()?;

    let (name, mut command) = command_of(how)?;
    command
        .stdin(pipe_of(how, "stdin"))
        .stdout(pipe_of(how, "stdout"))
        .stderr(pipe_of(how, "stderr"));
    if let Ok(cwd) = how.get::<String>("cwd") {
        command.current_dir(cwd);
    }
    if let Ok(environment) = how.get::<Table>("env") {
        for pair in environment.pairs::<String, String>() {
            let (key, value) = pair?;
            command.env(key, value);
        }
    }

    let mut child = crate::process::spawn(command, &name).map_err(external)?;
    let pid = child.id().ok_or_else(|| closed(&name))?;
    let stdin = Arc::new(Mutex::new(child.stdin.take()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (id, status) = context
        .processes
        .lock()
        .map_err(|_| closed(&name))?
        .adopt(child)
        .map_err(external)?;
    Ok(Spawned {
        id,
        name,
        pid,
        stdin,
        out: Pipe::new(stdout)?,
        err: Pipe::new(stderr)?,
        status,
        stdout: Input::default(),
        stderr: Input::default(),
        attached: false,
        context: context.clone(),
    })
}

/// The host may block on a terminal or a diagnostic stream. Drive all
/// three directions together off the shared I/O worker.
fn attach(program: &mut Spawned, how: Option<Table>) -> mlua::Result<Attached> {
    if program.attached {
        return Err(external(ScriptError::MissingPipes));
    }
    let notices = how
        .as_ref()
        .and_then(|how| how.get::<String>("stderr").ok())
        .is_none_or(|s| s == "notice");
    let (finished, done) = watch::channel(());
    let detached = Cancel::new();
    let attached = Attached {
        status: program.status.clone(),
        done,
        detached: detached.clone(),
        context: program.context.clone(),
    };
    let context = program.context.clone();
    let mut status = program.status.clone();
    let out = program.out.clone();
    let err = program.err.clone();
    let stdin = program.stdin.clone();
    let io = runtime().map_err(external)?;
    spawn_thread("zyt-script-line", move || {
        io.block_on(async {
            let output = out.forward(|bytes| context.line.write(bytes));
            let diagnostics = async {
                if notices {
                    let mut left = Vec::new();
                    err.forward(|bytes| {
                        for &byte in bytes {
                            if matches!(byte, b'\n' | b'\r') {
                                if !left.is_empty() {
                                    context.prompt.notice(NoticeKind::Info, text_of(&left));
                                    left.clear();
                                }
                            } else {
                                left.push(byte);
                            }
                        }
                    })
                    .await;
                    if !left.is_empty() {
                        context.prompt.notice(NoticeKind::Info, text_of(&left));
                    }
                }
            };
            tokio::select! {
                _ = detached.interrupted(false) => (),
                _ = context.cancel.interrupted(false) => (),
                _ = async { let _ = tokio::join!(output, diagnostics, status.changed()); } => (),
                _ = async {
                    let mut bytes = Vec::new();
                    while context.line.is_open() {
                        context.line.read(&mut bytes);
                        if bytes.is_empty() {
                            context.line.readable().await;
                            continue;
                        }
                        let mut slot = stdin.lock().await;
                        let Some(pipe) = slot.as_mut() else { break };
                        if pipe.write_all(&bytes).await.is_err() || pipe.flush().await.is_err() {
                            break;
                        }
                    }
                    std::future::pending::<()>().await
                } => (),
            }
        });
        drop(finished);
    })
    .map_err(external)?;
    program.attached = true;
    Ok(attached)
}

/// The program a script asked for, and what to call it in a message.
///
/// A list of words is run as it stands, which is what keeps a path with a
/// space in it one argument; a line asks for the shell of the platform and is
/// then the script's business to have written safely.
fn command_of(how: &Table) -> mlua::Result<(String, Command)> {
    if let Ok(line) = how.get::<String>("line") {
        if line.trim().is_empty() {
            return Err(external(ScriptError::EmptyCommand));
        }
        return Ok((line.clone(), shell_command(&line)));
    }

    let program: String = how
        .get("command")
        .or_else(|_| how.get::<String>(1))
        .map_err(|_| external(ScriptError::EmptyCommand))?;
    if program.trim().is_empty() {
        return Err(external(ScriptError::EmptyCommand));
    }

    let mut arguments: Vec<String> = how.get("args").unwrap_or_default();
    if arguments.is_empty() {
        let mut at = 2;
        while let Ok(word) = how.get::<String>(at) {
            arguments.push(word);
            at += 1;
        }
    }

    let mut command = Command::new(&program);
    command.args(&arguments);
    own_group(&mut command);

    let named = if arguments.is_empty() {
        program.clone()
    } else {
        format!("{program} {}", arguments.join(" "))
    };
    Ok((named, command))
}

/// The command line of a job beside the line.
fn line_of(how: &Table) -> mlua::Result<String> {
    if let Ok(line) = how.get::<String>("line") {
        return Ok(line);
    }
    let program: String = how
        .get("command")
        .map_err(|_| external(ScriptError::EmptyCommand))?;
    let arguments: Vec<String> = how.get("args").unwrap_or_default();
    let mut words = vec![crate::quote::quote_for_shell(&program)];
    words.extend(
        arguments
            .iter()
            .map(|word| crate::quote::quote_for_shell(word)),
    );
    Ok(words.join(" "))
}

/// Which way a channel of the program goes.
fn pipe_of(how: &Table, which: &str) -> Stdio {
    match how.get::<String>(which).as_deref() {
        Ok("null") => Stdio::null(),
        Ok("inherit") => Stdio::inherit(),
        _ => Stdio::piped(),
    }
}

/// One line of a pipe as text, without what ends it.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_string()
}

/// The error of a handle whose program is gone.
fn closed(name: &str) -> mlua::Error {
    external(ScriptError::Spawn {
        command: name.to_string(),
        source: std::io::Error::from(std::io::ErrorKind::BrokenPipe),
    })
}
