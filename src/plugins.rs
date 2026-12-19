//! Fixed native sources. Each active source owns a worker and two byte buffers.

use crate::config::Settings;
use crate::screen::Wire;
use crate::session::ConnectionState;
use std::io::{self, Error};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    mpsc::SyncSender,
};
use std::time::{Duration, Instant};
use zyt_bytes::ByteSwap;
use zyterm::{Instance, Manifest};

/// An explicitly enabled source. Listing it does not execute its library.
pub struct Target {
    /// Source type in the manifest.
    pub kind: String,
    manifest: io::Result<Arc<Manifest>>,
    busy: Arc<AtomicBool>,
}

/// Read only the manifests named by the user. Keep broken entries selectable.
pub fn targets(settings: &Settings) -> Vec<Target> {
    settings
        .plugins
        .iter()
        .map(|(kind, path)| {
            let manifest = if path.is_absolute() {
                Manifest::read(path).and_then(|m| {
                    m.fixed_name(kind, "en")?;
                    Ok(Arc::new(m))
                })
            } else {
                Err(Error::other("plugin manifest path must be absolute"))
            };
            Target {
                kind: kind.clone(),
                manifest,
                busy: Arc::default(),
            }
        })
        .collect()
}

impl Target {
    /// Show the configured ID if the manifest could not be read.
    pub fn name(&self, locale: &str) -> &str {
        self.manifest
            .as_ref()
            .ok()
            .and_then(|m| m.fixed_name(&self.kind, locale).ok())
            .unwrap_or(&self.kind)
    }

    /// Keep library loading and callbacks on a dedicated worker.
    pub fn start(
        &self,
        limit: usize,
        ring: Arc<dyn Fn() + Send + Sync>,
        ctx: egui::Context,
    ) -> io::Result<Connection> {
        let manifest = self
            .manifest
            .as_ref()
            .cloned()
            .map_err(|e| Error::new(e.kind(), e.to_string()))?;
        let kind = self.kind.clone();
        let data = Arc::new(Buffers {
            rx: ByteSwap::with_capacity(8192),
            tx: ByteSwap::with_capacity(8192),
            ..Default::default()
        });
        data.rx.set_size(limit);
        let io = data.clone();
        let busy = self.busy.clone();
        if busy.swap(true, SeqCst) {
            return Err(Error::other("plugin already active"));
        }
        let active = Active(busy);
        let worker = std::thread::Builder::new()
            .name(format!("plugin-{kind}"))
            .spawn(move || {
                let result = io.run(&manifest, &kind, ring, &ctx);
                drop(active);
                *io.result.lock().unwrap() = Some(result);
                ctx.request_repaint();
            })?;
        Ok(Connection(data, Mutex::new(Some(worker))))
    }
}

struct Active(Arc<AtomicBool>);
impl Drop for Active {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

#[derive(Default)]
struct Buffers {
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
        manifest: &Manifest,
        kind: &str,
        ring: Arc<dyn Fn() + Send + Sync>,
        ctx: &egui::Context,
    ) -> io::Result<()> {
        let mut plugin = unsafe { Instance::load(manifest, kind, self.rx.clone())? };
        self.wake.set(plugin.waker()).unwrap();
        if self.stop.load(SeqCst) {
            return Ok(());
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut result = plugin.step(1, Some((c"open", None)), &[], true)?;
        loop {
            if self.stop.load(SeqCst) {
                return Ok(());
            }
            if !result.events.is_empty() {
                if result.events.len() != 1 || result.events[0].0 != 1 || result.events[0].1 != "ok"
                {
                    return Err(Error::other("plugin rejected open"));
                }
                break;
            }
            if Instant::now() >= deadline || !plugin.wait(Some(deadline)) {
                return Err(Error::other("plugin open timed out"));
            }
            if self.stop.load(SeqCst) {
                return Ok(());
            }
            result = plugin.step(0, None, &[], true)?;
        }
        self.opened.store(true, SeqCst);
        ctx.request_repaint();
        let mut block = Vec::new();
        let mut offset = 0;
        while !self.stop.load(SeqCst) {
            if offset == block.len() {
                self.tx.take_into(&mut block);
                offset = 0;
            }
            let progress = plugin.step(1, None, &block[offset..], self.held.load(SeqCst))?;
            if progress.received != 0 {
                ring();
            }
            if progress.sent != 0 {
                offset += progress.sent;
                self.pending.fetch_sub(progress.sent, SeqCst);
            }
            for (id, event, _) in progress.events {
                if id != 1 {
                    continue;
                }
                match event.as_str() {
                    "rx_end" => return Ok(()),
                    "error" => return Err(Error::other("plugin transfer failed")),
                    _ => {}
                }
            }
            if progress.sent == 0 && progress.received == 0 {
                plugin.wait(None);
            }
        }
        plugin.step(2, Some((c"close", None)), &[], true)?;
        Ok(())
    }
}

/// The line holds this handle until the screen and script detach.
pub struct Connection(Arc<Buffers>, Mutex<Option<std::thread::JoinHandle<()>>>);

impl Connection {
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
    fn only_enabled_fixed_sources_can_start() {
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
        m["types"][0]["capabilities"] = serde_json::json!(["discover"]);
        fs::write(&path, m.to_string()).unwrap();
        assert!(targets(&settings)[0].manifest.is_err());
        fs::copy("plugins/echo/plugin.json", path).unwrap();
        let target = targets(&settings).pop().unwrap();
        assert_eq!(target.name("ru"), "Эхо");
        let session = target
            .start(8, Arc::new(|| {}), egui::Context::default())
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
