//! Native sources. Each active source owns a worker and two byte buffers.

pub mod prepare;
use crate::config::Settings;
use crate::screen::Wire;
use crate::session::ConnectionState;
use std::ffi::CString;
use std::io::{self, Error};
use std::sync::mpsc;
use std::sync::{
    Arc, Mutex, OnceLock, Weak,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst},
    mpsc::SyncSender,
};
use std::time::{Duration, Instant};
use zyt_bytes::ByteSwap;
use zyterm::{Instance, Manifest};

/// Shipped plugins have an explicit location. Never search the current directory.
pub fn bundled(name: &str) -> io::Result<Manifest> {
    #[cfg(test)]
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug");
    #[cfg(not(test))]
    let dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| Error::other("missing program directory"))?
        .to_owned();
    Manifest::read(&dir.join("zyterm-plugins").join(name).join("plugin.json"))
}

/// One target from a complete discovery reply.
#[derive(serde::Deserialize)]
pub struct Entry {
    /// Opaque ID within the source type.
    pub id: String,
    /// Label for the menu and session.
    pub name: String,
}

#[derive(serde::Deserialize)]
struct Listing {
    targets: Vec<Entry>,
}

fn entries(value: serde_json::Value) -> Option<Vec<Entry>> {
    let list: Listing = serde_json::from_value(value).ok()?;
    let mut ids = std::collections::HashSet::new();
    if list
        .targets
        .iter()
        .any(|t| t.id.trim().is_empty() || t.name.trim().is_empty() || !ids.insert(&t.id))
    {
        return None;
    }
    Some(list.targets)
}

/// An explicitly enabled source type.
pub struct Target {
    /// Source type in the manifest.
    pub kind: String,
    /// Static settings are available before the library loads.
    pub manifest: io::Result<Arc<Manifest>>,
    initial_args: io::Result<Option<serde_json::Value>>,
    busy: Arc<AtomicBool>,
    idle: Option<Arc<Connection>>,
    active: Weak<Connection>,
    pending: Option<u64>,
    /// Stop retries until the next list open.
    pub failed: bool,
    /// Most recent discovery for permission settings, including offline selections in the form.
    pub choices: std::collections::BTreeMap<String, String>,
    /// Dynamic rows, or None for a fixed source.
    pub rows: Option<Vec<Entry>>,
}

/// Read only the manifests named by the user. Keep broken entries selectable.
pub fn targets(settings: &Settings) -> Vec<Target> {
    settings
        .plugins
        .iter()
        .map(|(kind, path)| {
            let mut rows = None;
            let manifest = if path.is_absolute() {
                Manifest::read(path).and_then(|m| {
                    if m.source(kind, "en")?.1 {
                        rows = Some(Vec::new());
                    }
                    Ok(Arc::new(m))
                })
            } else {
                Err(Error::other("plugin manifest path must be absolute"))
            };
            let mut target = Target::new(kind.clone(), manifest, rows, None);
            target.configure(settings);
            target
        })
        .collect()
}

impl Target {
    fn new(
        kind: String,
        manifest: io::Result<Arc<Manifest>>,
        rows: Option<Vec<Entry>>,
        initial_args: Option<serde_json::Value>,
    ) -> Self {
        Self {
            kind,
            manifest,
            rows,
            initial_args: Ok(initial_args),
            choices: Default::default(),
            idle: None,
            active: Weak::new(),
            pending: None,
            failed: false,
            busy: Arc::default(),
        }
    }

    /// Apply settings to the next worker. A live session keeps its original values.
    pub fn configure(&mut self, settings: &Settings) {
        if let Ok(m) = &self.manifest {
            self.initial_args = m.general(&self.kind, &settings.plugin_settings);
        }
    }

    /// Keep the local engine endpoint with its discovery worker.
    pub fn engine(name: &str, path: String) -> Self {
        let args = serde_json::json!({"path":path});
        Self::new(
            name.to_ascii_lowercase(),
            bundled("containers").map(Arc::new),
            Some(Vec::new()),
            Some(args),
        )
    }

    /// Show the configured ID if the manifest could not be read.
    pub fn name(&self, locale: &str) -> &str {
        self.manifest
            .as_ref()
            .ok()
            .and_then(|m| m.source(&self.kind, locale).ok().map(|x| x.0))
            .unwrap_or(&self.kind)
    }

    /// Retain the worker while a command form is open.
    pub fn worker(&self) -> Option<Arc<Connection>> {
        self.idle.clone().or_else(|| self.active.upgrade())
    }

    /// Invalidate a pending reply before releasing the menu's worker.
    pub fn close_list(&mut self) {
        if let Some(rows) = &mut self.rows {
            rows.clear();
        }
        self.failed = false;
        if self.pending.take().is_some()
            && let Some(w) = self.worker()
        {
            w.0.request.store(0, SeqCst);
            w.0.notify();
        }
        if let Some(idle) = self.idle.take() {
            self.active = Arc::downgrade(&idle);
        }
    }

    /// Start at most one scan per type.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        if self.rows.is_none() || self.failed || self.pending.is_some() {
            return;
        }
        let w = if let Some(w) = self.worker() {
            w
        } else {
            if self.busy.load(SeqCst) {
                return;
            }
            let Ok(w) = self.spawn(ctx.clone()) else {
                self.failed = true;
                return;
            };
            self.idle = Some(w.clone());
            w
        };
        let id = w.0.next.fetch_add(2, SeqCst) + 3;
        self.pending = Some(id);
        w.0.request.store(id, SeqCst);
        w.0.notify();
    }

    /// Accept only the current menu's reply.
    pub fn update(&mut self) -> bool {
        let Some(id) = self.pending else { return false };
        if let Some(w) = self.worker() {
            if let Some((reply, rows)) = w.0.list.lock().unwrap().take()
                && reply == id
            {
                self.pending = None;
                self.failed = rows.is_none();
                if let Some(rows) = &rows
                    && self.manifest.as_ref().ok().is_some_and(|m| {
                        [m.fields(&self.kind), m.profile(&self.kind)]
                            .into_iter()
                            .flatten()
                            .any(|(_, fields)| fields.iter().any(|f| f.kind == "target_set"))
                    })
                {
                    self.choices = rows
                        .iter()
                        .map(|r| (r.id.clone(), r.name.clone()))
                        .collect();
                }
                self.rows = Some(rows.unwrap_or_default());
                return true;
            }
            if self.busy.load(SeqCst) {
                return false;
            }
        }
        self.pending = None;
        self.failed = self.idle.is_some();
        self.rows = Some(Vec::new());
        true
    }

    /// Transfer the menu worker to the session on selection.
    pub fn start(
        &mut self,
        id: Option<&str>,
        profile: Option<serde_json::Value>,
        limit: usize,
        ring: Arc<dyn Fn() + Send + Sync>,
        ctx: egui::Context,
    ) -> io::Result<Arc<Connection>> {
        let w = match (&self.rows, id) {
            (None, None) => match self.idle.take() {
                Some(w) => w,
                None => self.spawn(ctx)?,
            },
            (Some(rows), Some(id)) if rows.iter().any(|t| t.id == id) => self
                .idle
                .take()
                .ok_or_else(|| Error::other("plugin already active"))?,
            _ => return Err(Error::other("unknown plugin target")),
        };
        self.active = Arc::downgrade(&w);
        self.close_list();
        let mut args = match id {
            Some(id) => Some(serde_json::json!({"target":id})),
            None => self.initial_args.as_ref().ok().cloned().flatten(),
        };
        if let Some(profile) = profile {
            args.get_or_insert_with(|| serde_json::json!({}))["profile"] = profile;
        }
        w.open(args, limit, ring)?;
        Ok(w)
    }

    fn spawn(&self, ctx: egui::Context) -> io::Result<Arc<Connection>> {
        let manifest = self
            .manifest
            .as_ref()
            .cloned()
            .map_err(|e| Error::new(e.kind(), e.to_string()))?;
        let kind = self.kind.clone();
        let busy = self.busy.clone();
        if busy.swap(true, SeqCst) {
            return Err(Error::other("plugin already active"));
        }
        let active = Active(busy);
        let repaint = ctx.clone();
        let initial_args = self
            .initial_args
            .as_ref()
            .map_err(|e| Error::new(e.kind(), e.to_string()))?
            .as_ref()
            .filter(|_| self.rows.is_some())
            .map(|v| CString::new(v.to_string()))
            .transpose()?;
        Connection::spawn(
            format!("plugin-{kind}"),
            move |io, sizes| {
                let _active = active;
                let plugin = unsafe { Instance::load(&manifest, &kind, io.rx.clone())? };
                io.run(plugin, &|| ctx.request_repaint(), initial_args, sizes)
            },
            move || repaint.request_repaint(),
        )
    }
}

struct Active(Arc<AtomicBool>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

struct Open {
    ring: Arc<dyn Fn() + Send + Sync>,
    args: Option<CString>,
}

#[derive(Default)]
struct Buffers {
    open: OnceLock<Open>,
    setup: OnceLock<prepare::Setup>,
    exit: Mutex<Option<i32>>,
    /// Open and close use 1 and 2. Each scan reserves the next ID for cancel.
    next: AtomicU64,
    request: AtomicU64,
    list: Mutex<Option<(u64, Option<Vec<Entry>>)>>,
    rx: Arc<ByteSwap>,
    tx: Arc<ByteSwap>,
    pending: AtomicUsize,
    held: AtomicBool,
    opened: AtomicBool,
    stop: AtomicBool,
    wake: OnceLock<SyncSender<()>>,
    result: Mutex<Option<io::Result<()>>>,
}

impl Buffers {
    fn notify(&self) {
        if let Some(wake) = self.wake.get() {
            let _ = wake.try_send(());
        }
    }

    fn run(
        &self,
        mut plugin: Instance,
        repaint: &dyn Fn(),
        initial_args: Option<CString>,
        sizes: mpsc::Receiver<Resize>,
    ) -> io::Result<()> {
        self.wake.set(plugin.waker()).unwrap();

        let mut block = Vec::new();
        let mut offset = 0;
        let mut opening = None;
        let mut scan = None;
        let mut prepared = None;
        let mut last = 0;
        let timeout = Duration::from_secs(5);
        loop {
            let stop = self.stop.load(SeqCst);
            let request = self.request.load(SeqCst);

            let opened = self.opened.load(SeqCst);
            let open = self.open.get();
            let mut command = true;
            let progress = if let Some(deadline) = scan
                && (stop || request != last || Instant::now() >= deadline)
            {
                scan = None;
                if request == last {
                    *self.list.lock().unwrap() = Some((last, None));
                    repaint();
                }
                let args = CString::new(format!(r#"{{"request":{last}}}"#)).unwrap();
                plugin.step(last + 1, Some((c"cancel", Some(&args))), &[], true)?
            } else if !opened
                && opening.is_none()
                && prepared.is_none()
                && let Some(setup) = self.setup.get()
            {
                prepared = self.prepare(&mut plugin, setup, repaint)?;
                if prepared.is_none() {
                    break;
                }
                continue;
            } else if stop {
                break;
            } else if opened && let Ok(size) = sizes.try_recv() {
                let result =
                    plugin.step(u64::MAX, Some((c"resize", Some(&size.args))), &[], true)?;
                if let Some(reply) = size.reply {
                    let _ = reply.send(
                        result
                            .events
                            .iter()
                            .any(|(id, event, _)| *id == u64::MAX && event == "ok"),
                    );
                }
                result
            } else if opening.is_some_and(|end| Instant::now() >= end) {
                return Err(Error::other("plugin open timed out"));
            } else if let Some(open) = open
                && !opened
                && opening.is_none()
            {
                opening = Some(Instant::now() + timeout);
                plugin.step(
                    1,
                    Some((c"open", prepared.as_deref().or(open.args.as_deref()))),
                    &[],
                    true,
                )?
            } else if request != 0 && request != last {
                last = request;
                scan = Some(Instant::now() + timeout);
                plugin.step(
                    last,
                    Some((c"discover", initial_args.as_deref())),
                    &[],
                    true,
                )?
            } else if !opened && opening.is_none() && scan.is_none() {
                plugin.wait(None);
                continue;
            } else {
                command = false;
                if opened && offset == block.len() {
                    self.tx.take_into(&mut block);
                    offset = 0;
                }
                plugin.step(
                    u64::from(opened),
                    None,
                    &block[offset..],
                    !opened || self.held.load(SeqCst),
                )?
            };
            if progress.received != 0 {
                (open.unwrap().ring)();
            }
            if progress.sent != 0 {
                offset += progress.sent;
                self.pending.fetch_sub(progress.sent, SeqCst);
            }
            for (id, event, value) in progress.events {
                if scan.is_some() && id == last && matches!(event.as_str(), "ok" | "error") {
                    scan = None;
                    let rows = if event == "ok" { entries(value) } else { None };
                    *self.list.lock().unwrap() = Some((id, rows));
                    repaint();
                    continue;
                }
                if id != 1 {
                    continue;
                }
                if opening.is_some() {
                    if event != "ok" {
                        return Err(Error::other("plugin rejected open"));
                    }
                    opening = None;
                    self.opened.store(true, SeqCst);
                    repaint();
                    command = true;
                    continue;
                }
                match event.as_str() {
                    "rx_end" => {
                        *self.exit.lock().unwrap() = value
                            .get("code")
                            .and_then(|code| code.as_i64())
                            .and_then(|code| i32::try_from(code).ok());
                        return Ok(());
                    }
                    "error" => return Err(Error::other("plugin transfer failed")),
                    _ => {}
                }
            }
            if !command && progress.sent == 0 && progress.received == 0 {
                plugin.wait(opening.into_iter().chain(scan).min());
            }
        }
        if self.opened.load(SeqCst) {
            plugin.step(2, Some((c"close", None)), &[], true)?;
        }
        Ok(())
    }
}

struct Resize {
    args: CString,
    reply: Option<mpsc::Sender<bool>>,
}

/// The line holds this handle until the screen and script detach.
pub struct Connection(
    Arc<Buffers>,
    Mutex<Option<std::thread::JoinHandle<()>>>,
    mpsc::Sender<Resize>,
);

impl Connection {
    fn spawn(
        name: String,
        run: impl FnOnce(&Buffers, mpsc::Receiver<Resize>) -> io::Result<()> + Send + 'static,
        ended: impl FnOnce() + Send + 'static,
    ) -> io::Result<Arc<Self>> {
        let data = Arc::new(Buffers {
            rx: ByteSwap::with_capacity(8192),
            tx: ByteSwap::with_capacity(8192),
            ..Default::default()
        });
        let (resize, sizes) = mpsc::channel();

        let io = data.clone();
        let worker = std::thread::Builder::new().name(name).spawn(move || {
            let result = run(&io, sizes);
            *io.result.lock().unwrap() = Some(result);
            ended();
        })?;
        Ok(Arc::new(Self(data, Mutex::new(Some(worker)), resize)))
    }

    /// Start a stream on the worker that discovered the target.
    pub fn open(
        &self,
        args: Option<serde_json::Value>,
        limit: usize,
        ring: Arc<dyn Fn() + Send + Sync>,
    ) -> io::Result<()> {
        let args = args.map(|v| CString::new(v.to_string())).transpose()?;
        self.0
            .open
            .set(Open { ring, args })
            .map_err(|_| Error::other("plugin already active"))?;
        self.0.rx.set_size(limit);
        self.0.notify();
        Ok(())
    }

    /// The console reports spawn errors before the session takes the line.
    pub fn console(
        args: serde_json::Value,
        limit: usize,
        ring: Arc<dyn Fn() + Send + Sync>,
    ) -> crate::error::Result<Arc<Self>> {
        use crate::error::AppError;
        let (ready, opened) = mpsc::channel();
        let ended = ring.clone();
        let connection = Self::spawn(
            "plugin-console".into(),
            move |io, sizes| {
                io.rx.set_size(limit);
                let manifest = bundled("console")?;
                let mut plugin = unsafe { Instance::load(&manifest, "console", io.rx.clone())? };
                let args = CString::new(args.to_string())?;
                let result = plugin.step(1, Some((c"open", Some(&args))), &[], true)?;
                match result.events.as_slice() {
                    [(1, event, _)] if event == "ok" => {}
                    [(1, event, data)] if event == "error" => {
                        let key = match data.get("code").and_then(|c| c.as_str()) {
                            Some("spawn") => "error.pty.spawn",
                            Some("open") => "error.pty.open",
                            _ => "error.pty.ended",
                        };
                        let _ = ready.send(Err(AppError::Pty { key }));
                        return Ok(());
                    }
                    _ => return Err(Error::other("invalid console open response")),
                }
                io.open.set(Open { ring, args: None }).ok().unwrap();
                io.opened.store(true, SeqCst);
                if ready.send(Ok(())).is_err() {
                    return Ok(());
                }
                io.run(plugin, &|| {}, None, sizes)
            },
            move || ended(),
        )
        .map_err(|source| AppError::Plugin { source })?;
        opened
            .recv_timeout(Duration::from_secs(5))
            .map_err(|e| AppError::Plugin {
                source: Error::other(e),
            })??;
        Ok(connection)
    }

    /// Queue a window resize without waiting for the worker.
    pub fn resize(
        &self,
        columns: u16,
        rows: u16,
        cell: (u16, u16),
        reply: Option<mpsc::Sender<bool>>,
    ) -> io::Result<()> {
        let args = CString::new(
            serde_json::json!({"columns":columns,"rows":rows,"cell":cell}).to_string(),
        )?;
        self.2.send(Resize { args, reply }).map_err(Error::other)?;
        self.0.notify();
        Ok(())
    }

    /// Keep the session until the screen or script takes the final bytes.
    pub fn is_running(&self) -> bool {
        self.0.result.lock().unwrap().is_none() || self.waiting() != 0
    }

    /// Child status reported with the end of the stream.
    pub fn exit_code(&self) -> Option<i32> {
        *self.0.exit.lock().unwrap()
    }

    /// Wait only on the exit thread, under the window exit deadline.
    pub fn shutdown(&self) {
        self.stop();
        if let Some(worker) = self.1.lock().unwrap().take() {
            let _ = worker.join();
        }
    }

    fn stop(&self) {
        self.0.stop.store(true, SeqCst);
        self.0.notify()
    }

    /// The window can show the opening state while the library starts.
    pub fn state(&self) -> ConnectionState {
        if self.0.opened.load(SeqCst) {
            ConnectionState::Connected
        } else {
            ConnectionState::Opening
        }
    }
    /// Report completion after the last block leaves RX.
    pub fn end(&self) -> Option<io::Result<()>> {
        let mut result = self.0.result.lock().ok()?;
        if self.waiting() == 0 {
            result.take()
        } else {
            None
        }
    }
    /// Pause or resume reading without stopping commands.
    pub fn hold(&self, held: bool) {
        self.0.held.store(held, SeqCst);
        self.0.notify()
    }
    /// Change the RX threshold without dropping buffered data.
    pub fn limit(&self, n: usize) {
        self.0.rx.set_size(n);
        self.0.notify()
    }
    /// Bytes available and whether the reader is blocked.
    pub fn buffer(&self) -> (usize, bool) {
        (self.waiting(), self.0.rx.is_full())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop()
    }
}

impl Wire for Connection {
    fn read_into(&self, spare: &mut Vec<u8>) {
        self.0.rx.take_into(spare);
        if !spare.is_empty() {
            self.0.notify()
        }
    }
    fn write(&self, bytes: &[u8]) {
        self.0.pending.fetch_add(bytes.len(), SeqCst);
        self.0.tx.push(bytes);
        self.0.notify();
    }
    fn waiting(&self) -> usize {
        self.0.rx.len()
    }
    fn pending_output(&self) -> usize {
        self.0.pending.load(SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn discovery_rejects_bad_rows() {
        for rows in [
            serde_json::json!([{"id":"a","name":"A"},{"id":"a","name":"B"}]),
            serde_json::json!([{"id":" ","name":"A"}]),
            serde_json::json!([{"id":"a","name":""}]),
            serde_json::json!([{"name":"A"}]),
        ] {
            assert!(entries(serde_json::json!({"targets":rows})).is_none());
        }
    }

    #[test]
    fn only_declared_settings_reach_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugin.json");
        let mut m: serde_json::Value =
            serde_json::from_str(include_str!("../plugins/echo/plugin.json")).unwrap();
        m["types"][0]["general"] = serde_json::json!([
            {"key":"speed","type":"integer","min":1,"max":10,"default":1,"label":{"en":"Speed","ru":"Скорость"}},
            {"key":"flag","type":"bool","default":false,"label":{"en":"Flag","ru":"Флаг"}},
            {"key":"text","type":"string","label":{"en":"Text","ru":"Текст"}}
        ]);
        fs::write(&path, m.to_string()).unwrap();
        let mut settings = Settings::default();
        settings.plugins.insert("echo".into(), path);
        settings.plugin_settings = serde_yaml_ng::from_str(
            "echo:
  general: {speed: 2, text: hello, unknown: secret}
  types: {echo: {speed: 3}, other: {flag: true}}
absent:
  general: {x: 4}",
        )
        .unwrap();
        let yaml = serde_yaml_ng::to_string(&settings).unwrap();
        let mut restored: Settings = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(restored.plugin_settings, settings.plugin_settings);
        let target = targets(&restored).pop().unwrap();
        let args = target.initial_args.unwrap().unwrap();
        assert_eq!(
            args,
            serde_json::json!({"general":{"speed":3,"flag":false,"text":"hello"}})
        );
        restored
            .plugin_settings
            .get_mut("echo")
            .unwrap()
            .types
            .get_mut("echo")
            .unwrap()["speed"] = 11.into();
        assert!(targets(&restored)[0].initial_args.is_err());
    }

    #[test]
    fn unsupported_setup_and_missing_libraries_fail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugin.json");
        let mut settings = Settings::default();
        settings
            .plugins
            .insert("echo".into(), Path::new("plugin.json").into());
        assert!(targets(&settings)[0].manifest.is_err());
        settings.plugins.insert("echo".into(), path.clone());
        assert!(targets(&settings)[0].manifest.is_err());
        let mut m: serde_json::Value =
            serde_json::from_str(include_str!("../plugins/echo/plugin.json")).unwrap();
        m["types"][0]["capabilities"] = serde_json::json!(["unknown"]);
        fs::write(&path, m.to_string()).unwrap();
        assert!(targets(&settings)[0].manifest.is_err());
        fs::copy("plugins/echo/plugin.json", path).unwrap();
        let mut target = targets(&settings).pop().unwrap();
        assert_eq!(target.name("ru"), "Эхо");
        let session = target
            .start(None, None, 8, Arc::new(|| {}), egui::Context::default())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(result) = session.end() {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now()
        }
        assert!(!target.busy.load(SeqCst));
    }
}
