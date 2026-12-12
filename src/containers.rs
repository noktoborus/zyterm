//! Local engines and interactive commands in running containers.
use crate::screen::Wire;
use bollard::{
    Docker,
    errors::Error,
    exec::{CreateExecOptions, ResizeExecOptions, StartExecOptions, StartExecResults},
    models::ContainerSummaryStateEnum,
    query_parameters::ListContainersOptionsBuilder,
};
use futures_util::StreamExt;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    sync::{Notify, oneshot, watch},
    task::JoinHandle,
};
use zyt_bytes::ByteSwap;

/// One result bound to the engine that returned it.
#[derive(Clone)]
pub struct Target {
    client: Docker,
    id: String,
    /// Name of the local engine.
    pub engine: &'static str,
    /// Container name or ID.
    pub name: String,
}

impl Target {
    /// Stable menu key even when a name changes hands.
    pub fn key(&self) -> String {
        format!("exec:{}:{}", self.engine, self.id)
    }
}

struct Engine {
    name: &'static str,
    path: String,
    client: Option<Docker>,
    pending: Option<oneshot::Receiver<(Option<Docker>, Vec<Target>)>>,
    task: Option<JoinHandle<()>>,
    entries: Vec<Target>,
}

impl Engine {
    fn new(name: &'static str, path: String) -> Self {
        Self {
            name,
            path,
            client: None,
            pending: None,
            task: None,
            entries: Vec::new(),
        }
    }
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

async fn list(client: Docker, engine: &'static str) -> Result<Vec<Target>, Error> {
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
                .unwrap_or_else(|| id.clone());
            Some(Target {
                client: client.clone(),
                engine,
                id,
                name,
            })
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// Each engine has at most one list request in flight.
pub struct Discovery(Vec<Engine>);

impl Default for Discovery {
    fn default() -> Self {
        #[cfg(unix)]
        let paths = (
            "/var/run/docker.sock".into(),
            std::env::var("XDG_RUNTIME_DIR")
                .map(|dir| format!("{dir}/podman/podman.sock"))
                .unwrap_or_else(|_| "/run/podman/podman.sock".into()),
        );
        #[cfg(windows)]
        let paths = (
            r"\\.\pipe\docker_engine".into(),
            r"\\.\pipe\podman-machine-default".into(),
        );
        Self(vec![
            Engine::new("Docker", paths.0),
            Engine::new("Podman", paths.1),
        ])
    }
}

impl Discovery {
    /// Current entries in engine order.
    pub fn entries(&self) -> impl Iterator<Item = &Target> {
        self.0.iter().flat_map(|e| &e.entries)
    }

    /// Cancel old requests and forget their results.
    pub fn close(&mut self) {
        for e in &mut self.0 {
            if let Some(task) = e.task.take() {
                task.abort()
            }
            e.pending = None;
            e.entries.clear();
        }
    }

    /// Start a scan on the shared I/O runtime.
    pub fn refresh(&mut self, context: &egui::Context) {
        let Ok(runtime) = zyt_script::runtime() else {
            return;
        };
        for e in &mut self.0 {
            if e.pending.is_some() {
                continue;
            }
            let (send, recv) = oneshot::channel();
            e.pending = Some(recv);
            let name = e.name;
            let path = e.path.clone();
            let client = e.client.take();
            let ctx = context.clone();
            e.task = Some(runtime.spawn(async move {
                let scan = async {
                    let client = match client {
                        Some(client) => client,
                        None => {
                            Docker::connect_with_local(&path, 5, bollard::API_DEFAULT_VERSION)?
                                .negotiate_version()
                                .await?
                        }
                    };
                    list(client.clone(), name)
                        .await
                        .map(|rows| (Some(client), rows))
                };
                let rows = match tokio::time::timeout(Duration::from_secs(3), scan).await {
                    Ok(Ok(rows)) => rows,
                    Ok(Err(error)) => {
                        log::debug!("{name} discovery: {error}");
                        (None, Vec::new())
                    }
                    Err(_) => (None, Vec::new()),
                };
                if send.send(rows).is_ok() {
                    ctx.request_repaint()
                }
            }));
        }
    }

    /// Apply completed scans without waiting for the other engine.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        for e in &mut self.0 {
            let Some(recv) = &mut e.pending else { continue };
            match recv.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => continue,
                Ok((client, entries)) => {
                    e.entries = entries;
                    e.client = client
                }
                Err(_) => e.entries.clear(),
            }
            e.pending = None;
            changed = true;
        }
        changed
    }
}

struct Buffers {
    rx: Arc<ByteSwap>,
    tx: Arc<ByteSwap>,
    held: AtomicBool,
    writing: AtomicUsize,
    read: Notify,
    write: Notify,
}

/// A command owns only its upgraded stream.
pub struct Exec {
    data: Arc<Buffers>,
    size: watch::Sender<(u16, u16)>,
    task: JoinHandle<()>,
    result: std::sync::Mutex<oneshot::Receiver<Result<Option<i64>, Error>>>,
    started: Arc<AtomicBool>,
}

impl Exec {
    /// Start once, even if the engine loses the start reply.
    pub fn start(
        target: Target,
        cmd: Vec<String>,
        size: (u16, u16),
        limit: usize,
        ring: Arc<dyn Fn() + Send + Sync>,
        ctx: egui::Context,
    ) -> crate::error::Result<Self> {
        let data = Arc::new(Buffers {
            rx: ByteSwap::with_capacity(8192),
            tx: ByteSwap::with_capacity(8192),
            held: AtomicBool::new(false),
            writing: AtomicUsize::new(0),
            read: Notify::new(),
            write: Notify::new(),
        });
        data.rx.set_size(limit);
        let (size, grid) = watch::channel(size);
        let (send, result) = oneshot::channel();
        let io = data.clone();
        let started = Arc::new(AtomicBool::new(false));
        let active = started.clone();
        let task = zyt_script::runtime()?.spawn(async move {
            let outcome = io.run(target, cmd, grid, ring, &active, &ctx).await;
            let _ = send.send(outcome);
            ctx.request_repaint();
        });
        Ok(Self {
            data,
            size,
            task,
            result: std::sync::Mutex::new(result),
            started,
        })
    }

    /// Whether the engine has handed over the stream.
    pub fn started(&self) -> bool {
        self.started.load(SeqCst)
    }

    /// Wait for the screen to take the last bytes before disconnecting.
    pub fn end(&self) -> Option<Result<Option<i64>, Error>> {
        let mut result = self.result.lock().ok()?;
        if result.is_empty() || self.waiting() != 0 {
            return None;
        }
        result.try_recv().ok()
    }

    /// Keep the latest grid while a resize is pending.
    pub fn resize(&self, w: u16, h: u16) {
        self.size.send_if_modified(|old| {
            let changed = *old != (w, h);
            *old = (w, h);
            changed
        });
    }
    /// Stop reading this stream only.
    pub fn hold(&self, held: bool) {
        self.data.held.store(held, SeqCst);
        self.data.read.notify_one()
    }
    /// Change the threshold for back pressure.
    pub fn limit(&self, n: usize) {
        self.data.rx.set_size(n);
        self.data.read.notify_one()
    }
    /// Bytes waiting and whether the reader is blocked.
    pub fn buffer(&self) -> (usize, bool) {
        (self.waiting(), self.data.rx.is_full())
    }
}

impl Drop for Exec {
    fn drop(&mut self) {
        self.task.abort()
    }
}

impl Wire for Exec {
    fn read_into(&self, spare: &mut Vec<u8>) {
        self.data.rx.take_into(spare);
        self.data.read.notify_one()
    }
    fn write(&self, bytes: &[u8]) {
        self.data.tx.push(bytes);
        self.data.write.notify_one()
    }
    fn waiting(&self) -> usize {
        self.data.rx.len()
    }
    fn pending_output(&self) -> usize {
        self.data.tx.len() + self.data.writing.load(SeqCst)
    }
}

impl Buffers {
    async fn run(
        &self,
        target: Target,
        cmd: Vec<String>,
        mut grid: watch::Receiver<(u16, u16)>,
        ring: Arc<dyn Fn() + Send + Sync>,
        active: &AtomicBool,
        ctx: &egui::Context,
    ) -> Result<Option<i64>, Error> {
        let client = target.client;
        let id = client
            .create_exec(
                &target.id,
                CreateExecOptions {
                    attach_stdin: Some(true),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    tty: Some(true),
                    cmd: Some(cmd),
                    ..Default::default()
                },
            )
            .await?
            .id;
        let StartExecResults::Attached {
            mut output,
            mut input,
        } = client
            .start_exec(
                &id,
                Some(StartExecOptions {
                    tty: true,
                    ..Default::default()
                }),
            )
            .await?
        else {
            return Ok(None);
        };
        active.store(true, SeqCst);
        ctx.request_repaint();
        let resize = async {
            loop {
                let (width, height) = *grid.borrow_and_update();
                if let Err(error) = client
                    .resize_exec(&id, ResizeExecOptions { width, height })
                    .await
                {
                    log::warn!("exec resize: {error}")
                }
                if grid.changed().await.is_err() {
                    break;
                }
            }
        };
        let write = async {
            let mut spare = Vec::new();
            loop {
                self.write.notified().await;
                self.tx.take_into(&mut spare);
                self.writing.store(spare.len(), SeqCst);
                let result = input.write_all(&spare).await;
                self.writing.store(0, SeqCst);
                if let Err(error) = result {
                    break error;
                }
            }
        };
        let read = async {
            loop {
                while self.held.load(SeqCst) || self.rx.is_full() {
                    self.read.notified().await
                }
                let chunk = tokio::select! {
                    biased;
                    _ = self.read.notified() => continue,
                    chunk = output.next() => chunk,
                };
                let Some(chunk) = chunk else { break };
                let chunk = chunk?;
                let mut bytes = chunk.as_ref();
                while !bytes.is_empty() {
                    while self.held.load(SeqCst) || self.rx.is_full() {
                        self.read.notified().await
                    }
                    let limit = self.rx.size();
                    let n = if limit == 0 {
                        bytes.len()
                    } else {
                        limit.saturating_sub(self.rx.len()).min(bytes.len())
                    };
                    self.rx.push(&bytes[..n]);
                    bytes = &bytes[n..];
                    ring();
                }
            }
            Ok::<(), Error>(())
        };
        tokio::select! {
            result = read => result?,
            error = write => return Err(error.into()),
            _ = resize => return Ok(None),
        }
        let status = client.inspect_exec(&id).await?;
        Ok(status.exit_code.filter(|_| status.running == Some(false)))
    }
}

#[cfg(all(test, unix))]
mod tests;
