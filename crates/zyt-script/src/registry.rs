//! Each child has one waiter. Stopping a script signals the whole process
//! group and leaves the waiter responsible for collecting the exit status.

use crate::error::{Result, ScriptError};
use crate::jobobject::JobGroup;
use crate::process::{kill_group, stop_group};
use crate::runtime;
use std::collections::BTreeMap;
use std::process::ExitStatus;
use std::sync::Arc;
use tokio::process::Child;
use tokio::sync::{oneshot, watch};

/// Number of a process of this script, handed out in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProcId(pub u64);

pub(crate) type Status = watch::Receiver<Option<std::io::Result<ExitStatus>>>;

#[derive(Debug)]
pub(crate) struct Tracked {
    pub pid: u32,
    pub status: Status,
    stop: oneshot::Sender<()>,
}

impl Tracked {
    pub fn new(mut child: Child, notify: Option<Arc<dyn Fn() + Send + Sync>>) -> Result<Self> {
        let pid = child.id().ok_or(ScriptError::Finished)?;
        let (stop, stopped) = oneshot::channel();
        let (done, status) = watch::channel(None);
        runtime()?.spawn(async move {
            let result = tokio::select! {
                status = child.wait() => status,
                _ = stopped => match child.start_kill() {
                    Ok(()) => child.wait().await,
                    Err(error) => child.try_wait().and_then(|status| status.ok_or(error)),
                },
            };
            done.send_replace(Some(result));
            if let Some(notify) = notify {
                notify();
            }
        });
        Ok(Self { pid, status, stop })
    }

    pub fn terminate(self) {
        kill_group(self.pid);
        let _ = self.stop.send(());
    }
}

/// The processes of one script.
#[derive(Debug)]
pub struct ProcessRegistry {
    next: u64,
    group: JobGroup,
    children: BTreeMap<ProcId, Tracked>,
}

impl ProcessRegistry {
    /// An empty list, with the group its children will belong to.
    pub fn new() -> Result<Self> {
        Ok(Self {
            next: 1,
            group: JobGroup::new()?,
            children: BTreeMap::new(),
        })
    }

    /// Takes a freshly spawned child after the caller has taken its pipes.
    pub fn adopt(&mut self, mut child: Child) -> Result<(ProcId, Status)> {
        if let Err(error) = self.group.adopt(&child) {
            if let Some(pid) = child.id() {
                kill_group(pid);
            }
            let _ = child.start_kill();
            return Err(error);
        }
        let entry = Tracked::new(child, None)?;
        let id = ProcId(self.next);
        self.next += 1;
        let status = entry.status.clone();
        self.children.insert(id, entry);
        Ok((id, status))
    }

    /// Stops one program and its group, then waits for its exit.
    pub fn kill(&mut self, id: ProcId) -> Result<()> {
        let Some(mut entry) = self.children.remove(&id) else {
            return Ok(());
        };
        stop_group(entry.pid);
        let _ = entry.stop.send(());
        runtime()?
            .block_on(entry.status.changed())
            .map_err(|_| ScriptError::Finished)?;
        if let Some(Err(error)) = &*entry.status.borrow() {
            return Err(ScriptError::Kill {
                source: std::io::Error::new(error.kind(), error.to_string()),
            });
        }
        Ok(())
    }

    /// Kills every process group without waiting on the caller's thread.
    pub fn kill_all(&mut self) {
        for entry in std::mem::take(&mut self.children).into_values() {
            entry.terminate();
        }
        self.group.terminate();
    }

    /// Removes completed children and names each one once.
    pub fn reap(&mut self) -> Vec<ProcId> {
        let mut ended = Vec::new();
        self.children.retain(|id, entry| {
            let gone = entry.status.borrow().is_some();
            if gone {
                ended.push(*id);
            }
            !gone
        });
        ended
    }

    /// How many children are registered.
    pub fn len(&self) -> usize {
        self.children.len()
    }

    /// True if no children are registered.
    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }
}

impl Drop for ProcessRegistry {
    fn drop(&mut self) {
        self.kill_all();
    }
}
