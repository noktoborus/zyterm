//! The shared I/O worker. Blocking callers drive only their own wait.

use crate::{Result, ScriptError};
use std::sync::LazyLock;
use tokio::runtime::{Builder, Runtime};

/// Starts the process-wide I/O worker on the first request.
pub fn runtime() -> Result<&'static Runtime> {
    static IO: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
        Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("zyt-io")
            .enable_all()
            .build()
    });
    IO.as_ref().map_err(|error| ScriptError::ThreadStart {
        source: std::io::Error::new(error.kind(), error.to_string()),
    })
}
