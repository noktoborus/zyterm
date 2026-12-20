//! Keep a discovered engine worker alive until the command form closes.
use crate::plugins::{Connection, Target as Source};
use std::sync::Arc;

/// One container on its original engine.
#[derive(Clone)]
pub struct Target {
    /// The plugin instance that negotiated this engine's API.
    pub worker: Arc<Connection>,
    /// Stable engine ID.
    pub id: String,
    /// Local engine label.
    pub engine: &'static str,
    /// Display name.
    pub name: String,
}

impl Target {
    /// Keep matching names on two engines separate.
    pub fn key(&self) -> String {
        format!("exec:{}:{}", self.engine, self.id)
    }
}

struct Engine {
    name: &'static str,
    source: Source,
}
impl Engine {
    fn new(name: &'static str, path: String) -> Self {
        Self {
            name,
            source: Source::engine(name, path),
        }
    }
}

/// Independent menus for local engines.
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
    /// Bind each row to the worker before opening a form.
    pub fn entries(&self) -> impl Iterator<Item = Target> + '_ {
        self.0.iter().flat_map(|e| {
            e.source.rows.iter().flatten().filter_map(move |row| {
                Some(Target {
                    worker: e.source.worker()?,
                    engine: e.name,
                    id: row.id.clone(),
                    name: row.name.clone(),
                })
            })
        })
    }
    /// Release idle workers and cancel outstanding scans.
    pub fn close(&mut self) {
        for e in &mut self.0 {
            e.source.close_list()
        }
    }
    /// Start one scan per engine.
    pub fn refresh(&mut self, context: &egui::Context) {
        for e in &mut self.0 {
            e.source.refresh(context)
        }
    }
    /// Name the first unavailable plugin in the menu notice.
    pub fn failed(&self) -> Option<&str> {
        self.0.iter().find(|e| e.source.failed).map(|e| e.name)
    }
    /// Read all replies, even if the first engine changed.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        for e in &mut self.0 {
            changed |= e.source.update()
        }
        changed
    }
}

#[cfg(all(test, unix))]
mod tests;
