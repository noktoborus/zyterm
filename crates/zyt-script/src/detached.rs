//! A program that runs beside the line instead of on it.
//!
//! A program that needs no terminal of its own is handed no line and no keys:
//! its standard input is closed, and everything it says on either output
//! channel goes into a file of its own, which outlives the program so whoever
//! started it can read it afterwards. Nothing here opens that file again — the
//! caller is told where it stands and decides what to do with it.

use crate::error::{Result, ScriptError};
use crate::process::{shell_command, spawn};
use crate::registry::{Status, Tracked};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

/// How a program that ran beside the line ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It ended by itself and said nothing went wrong.
    Done,
    /// It ended by itself with this exit code, or none when a signal ended it.
    Failed(Option<i32>),
    /// It was stopped from here.
    Cancelled,
}

impl Outcome {
    /// True when the program did what it was started for.
    pub fn is_done(self) -> bool {
        matches!(self, Self::Done)
    }
}

/// One program running beside the line, with its output in a file.
#[derive(Debug)]
pub struct DetachedJob {
    child: Option<Tracked>,
    log: PathBuf,
    status: Status,
}

impl DetachedJob {
    /// Starts one resolved command line with its output in `log`.
    ///
    /// The line runs through the shell of the platform, so it may use shell
    /// syntax. Both output channels are joined into the one file, in the order
    /// the program wrote them, because a line of a diagnostic belongs beside
    /// the output it explains.
    ///
    /// `notify` is called when the program ends, so a caller that sleeps
    /// between frames knows to wake up.
    pub fn start(
        line: &str,
        log: &Path,
        notify: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<Self> {
        if line.trim().is_empty() {
            return Err(ScriptError::EmptyCommand);
        }

        let file = std::fs::File::create(log).map_err(|source| ScriptError::Log {
            path: log.to_path_buf(),
            source,
        })?;
        let errors = file.try_clone().map_err(|source| ScriptError::Log {
            path: log.to_path_buf(),
            source,
        })?;

        let mut command = shell_command(line);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::from(file))
            .stderr(Stdio::from(errors));

        let child = Tracked::new(spawn(command, line)?, notify)?;
        Ok(Self {
            log: log.to_path_buf(),
            status: child.status.clone(),
            child: Some(child),
        })
    }

    /// File the program writes everything it says into.
    pub fn log(&self) -> &Path {
        &self.log
    }

    /// How it ended, or nothing while it is still running.
    pub fn outcome(&self) -> Option<Outcome> {
        let status = self.status.borrow();
        let result = status.as_ref()?;
        if self.is_cancelled() {
            return Some(Outcome::Cancelled);
        }
        Some(match result.as_ref().ok().and_then(|s| s.code()) {
            Some(0) => Outcome::Done,
            code => Outcome::Failed(code),
        })
    }

    /// True once the program is gone.
    pub fn is_finished(&self) -> bool {
        self.outcome().is_some()
    }

    /// True once it was asked to stop, whether or not it has.
    pub fn is_cancelled(&self) -> bool {
        self.child.is_none()
    }

    /// Stops the group. The shared worker collects its exit status.
    pub fn cancel(&mut self) {
        if !self.is_finished()
            && let Some(child) = self.child.take()
        {
            child.terminate();
        }
    }
}

impl Drop for DetachedJob {
    fn drop(&mut self) {
        self.cancel();
    }
}
