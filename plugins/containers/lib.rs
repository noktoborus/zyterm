//! Docker and Podman exec on local sockets.
#[path = "../abi.rs"]
pub mod abi;
use abi::Step;
use bollard::{
    Docker,
    errors::Error,
    exec::{CreateExecOptions, ResizeExecOptions, StartExecOptions, StartExecResults},
    models::ContainerSummaryStateEnum,
    query_parameters::ListContainersOptionsBuilder,
};

use bollard::container::LogOutput;
use futures_util::future::LocalBoxFuture;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
    sync::{Arc, Mutex},
    task::{Context, Poll, Wake, Waker},
    time::Duration,
};

#[derive(serde::Serialize)]
struct Target {
    id: String,
    name: String,
}

/// A new engine state can make Bollard reject the whole list.
/// Decode each row separately so the other containers stay visible.
fn known_rows(contents: &str) -> Result<Vec<bollard::models::ContainerSummary>, Error> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(contents)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| serde_json::from_value(row).ok())
        .collect())
}

async fn list(client: &Docker) -> Result<Vec<Target>, Error> {
    let options = ListContainersOptionsBuilder::default()
        .filters(&HashMap::from([("status", vec!["running"])]))
        .build();
    let rows = match client.list_containers(Some(options)).await {
        Ok(rows) => rows,
        Err(Error::JsonDataError { contents, .. }) => known_rows(&contents)?,
        Err(error) => return Err(error),
    };
    let mut entries: Vec<_> = rows
        .into_iter()
        .filter_map(|row| {
            if row.state != Some(ContainerSummaryStateEnum::RUNNING) {
                return None;
            }
            let id = row.id.filter(|s| !s.is_empty())?;
            let name = row
                .names
                .and_then(|names| names.into_iter().next())
                .map(|s| s.trim_start_matches('/').to_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| id.clone());
            Some(Target { id, name })
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// A reactor may keep a waker after the last poll.
struct Signal {
    host: Mutex<Option<usize>>,
    wake: unsafe extern "C" fn(*mut std::ffi::c_void),
}
impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref()
    }
    fn wake_by_ref(self: &Arc<Self>) {
        let host = self.host.lock().unwrap();
        if let Some(address) = *host {
            unsafe { (self.wake)(std::ptr::with_exposed_provenance_mut(address)) }
        }
    }
}

fn event(s: &Step, id: u64, name: &CStr, value: Value) {
    let data = CString::new(value.to_string()).unwrap();
    unsafe { (s.event)(s.host, id, name.as_ptr(), data.as_ptr()) }
}

#[derive(serde::Deserialize)]
struct Size {
    columns: u16,
    rows: u16,
}
#[derive(serde::Deserialize)]
struct Open {
    target: String,
    cmd: Vec<String>,
    #[serde(flatten)]
    size: Size,
}

type Job<T> = LocalBoxFuture<'static, T>;

struct Stream {
    client: Docker,
    id: String,
    io: StartExecResults,
    block: Option<LogOutput>,
    offset: usize,
    resize: Option<Job<()>>,
    size: Option<Size>,
    status: Option<Job<Option<i64>>>,
}

async fn start(client: Docker, open: Open) -> Result<Stream, Error> {
    let id = client
        .create_exec(
            &open.target,
            CreateExecOptions {
                attach_stdin: Some(true),
                attach_stdout: Some(true),
                attach_stderr: Some(true),
                tty: Some(true),
                cmd: Some(open.cmd),
                ..Default::default()
            },
        )
        .await?
        .id;
    let io = client
        .start_exec(
            &id,
            Some(StartExecOptions {
                tty: true,
                ..Default::default()
            }),
        )
        .await?;
    Ok(Stream {
        client,
        id,
        io,
        block: None,
        offset: 0,
        resize: None,
        size: Some(open.size),
        status: None,
    })
}

impl Stream {
    fn poll(&mut self, s: &mut Step, cx: &mut Context<'_>) -> Result<Poll<Option<i64>>, ()> {
        loop {
            if let Some(job) = &mut self.resize {
                if job.as_mut().poll(cx).is_pending() {
                    break;
                }
                self.resize = None;
            }
            let Some(size) = self.size.take() else { break };
            let client = self.client.clone();
            let id = self.id.clone();
            self.resize = Some(Box::pin(async move {
                let _ = client
                    .resize_exec(
                        &id,
                        ResizeExecOptions {
                            width: size.columns,
                            height: size.rows,
                        },
                    )
                    .await;
            }));
        }
        let StartExecResults::Attached { input, output } = &mut self.io else {
            return Err(());
        };
        if self.status.is_none() && s.tx_len > 0 {
            let tx = unsafe { std::slice::from_raw_parts(s.tx, s.tx_len) };
            if let Poll::Ready(n) = input.as_mut().poll_write(cx, tx) {
                s.tx_used = n.map_err(|_| ())?;
                if s.tx_used == 0 {
                    return Err(());
                }
            }
        }
        while self.status.is_none() && s.rx_room > 0 {
            if let Some(block) = &self.block {
                let bytes = &block.as_ref()[self.offset..];
                let n = bytes.len().min(s.rx_room);
                if n > 0 {
                    unsafe { (s.rx)(s.host, bytes.as_ptr(), n) }
                }
                self.offset += n;
                if n == bytes.len() {
                    self.block = None;
                    self.offset = 0;
                }
                if n > 0 {
                    break;
                }
            }
            match output.as_mut().poll_next(cx) {
                Poll::Pending => break,
                Poll::Ready(Some(Ok(block))) => self.block = Some(block),
                Poll::Ready(Some(Err(_))) => return Err(()),
                Poll::Ready(None) => {
                    let client = self.client.clone();
                    let id = self.id.clone();
                    self.status = Some(Box::pin(async move {
                        let status = client.inspect_exec(&id).await.ok()?;
                        status.exit_code.filter(|_| status.running == Some(false))
                    }));
                }
            }
        }
        Ok(self
            .status
            .as_mut()
            .map_or(Poll::Pending, |job| job.as_mut().poll(cx)))
    }
}

type Scan = Job<Option<(Docker, Vec<Target>)>>;

struct Engine {
    signal: Arc<Signal>,
    client: Option<Docker>,
    scan: Option<(u64, Scan)>,
    opening: Option<Job<Result<Stream, Error>>>,
    stream: Option<Stream>,
    session: u64,
}

impl Engine {
    fn poll(&mut self, s: &mut Step) {
        let waker = Waker::from(self.signal.clone());
        let cx = &mut Context::from_waker(&waker);
        if let Some((id, job)) = &mut self.scan
            && let Poll::Ready(result) = job.as_mut().poll(cx)
        {
            let rows = if let Some((client, targets)) = result {
                self.client = Some(client);
                targets
            } else {
                self.client = None;
                Vec::new()
            };
            event(s, *id, c"ok", json!({"targets":rows}));
            self.scan = None;
        }
        if let Some(job) = &mut self.opening
            && let Poll::Ready(result) = job.as_mut().poll(cx)
        {
            self.opening = None;
            self.stream = result
                .ok()
                .filter(|v| matches!(v.io, StartExecResults::Attached { .. }));
            event(
                s,
                self.session,
                if self.stream.is_some() {
                    c"ok"
                } else {
                    c"error"
                },
                json!({}),
            );
            return;
        }
        if let Some(stream) = &mut self.stream {
            match stream.poll(s, cx) {
                Ok(Poll::Pending) => return,
                Ok(Poll::Ready(code)) => event(s, self.session, c"rx_end", json!({"code":code})),
                Err(()) => event(s, self.session, c"error", json!({})),
            }
            self.stream = None;
        }
    }

    fn command(&mut self, s: &Step, op: &[u8], args: Value) -> Option<()> {
        match op {
            b"discover" if self.scan.is_none() => {
                let path = args["path"].as_str()?.to_owned();
                let cached = self.client.clone();
                let scan = async move {
                    let client = match cached {
                        Some(client) => client,
                        None => Docker::connect_with_local(&path, 5, bollard::API_DEFAULT_VERSION)
                            .ok()?
                            .negotiate_version()
                            .await
                            .ok()?,
                    };
                    let rows = list(&client).await.ok()?;
                    Some((client, rows))
                };
                self.scan = Some((
                    s.id,
                    Box::pin(async move {
                        tokio::time::timeout(Duration::from_secs(3), scan)
                            .await
                            .ok()
                            .flatten()
                    }),
                ));
                self.signal.wake_by_ref();
                return Some(());
            }
            b"cancel" => {
                if self
                    .scan
                    .as_ref()
                    .is_some_and(|(id, _)| Some(*id) == args["request"].as_u64())
                {
                    self.scan = None
                }
            }
            b"open" if self.stream.is_none() && self.opening.is_none() => {
                let open: Open = serde_json::from_value(args).ok()?;
                if open.target.is_empty() || open.cmd.is_empty() {
                    return None;
                }
                self.opening = Some(Box::pin(start(self.client.clone()?, open)));
                self.session = s.id;
                self.signal.wake_by_ref();
                return Some(());
            }
            b"resize" => self.stream.as_mut()?.size = Some(serde_json::from_value(args).ok()?),
            b"close" => {
                self.opening = None;
                self.stream = None
            }
            _ => return None,
        }
        event(s, s.id, c"ok", json!({}));
        Some(())
    }
}

/// Poll every operation on the calling thread. Dropping a future cancels it.
///
/// # Safety
/// Keep the ABI context alive through stop and serialize all calls.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(step: *mut Step) {
    let s = unsafe { &mut *step };
    let op = (!s.op.is_null()).then(|| unsafe { CStr::from_ptr(s.op) }.to_bytes());
    if op == Some(b"stop") {
        if !s.state.is_null() {
            let engine = unsafe { Box::from_raw(s.state.cast::<Engine>()) };
            *engine.signal.host.lock().unwrap() = None;
            s.state = std::ptr::null_mut();
        }
        return;
    }
    let Ok(runtime) = zyt_script::runtime() else {
        return event(s, s.id, c"error", json!({}));
    };
    let _guard = runtime.enter();
    if s.state.is_null() {
        let signal = Arc::new(Signal {
            host: Mutex::new(Some(s.host.expose_provenance())),
            wake: s.wake,
        });
        s.state = Box::into_raw(Box::new(Engine {
            signal,
            client: None,
            scan: None,
            opening: None,
            stream: None,
            session: 0,
        }))
        .cast();
    }
    let engine = unsafe { &mut *s.state.cast::<Engine>() };
    if let Some(op) = op {
        let args = if s.args.is_null() {
            Value::Null
        } else {
            serde_json::from_slice(unsafe { CStr::from_ptr(s.args) }.to_bytes()).unwrap_or_default()
        };
        if engine.command(s, op, args).is_none() {
            event(s, s.id, c"error", json!({}))
        }
    } else {
        engine.poll(s)
    }
}
