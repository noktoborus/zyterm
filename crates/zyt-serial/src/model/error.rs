//! Error type of the crate. Every failure is a distinct variant; lower level
//! errors are wrapped, never converted to text.

/// Result alias used by every public function of this crate.
pub type Result<T> = std::result::Result<T, PortError>;

/// All failures produced by this crate.
#[derive(Debug, thiserror::Error, serde::Serialize, serde::Deserialize)]
pub enum PortError {
    /// The requested port path does not exist in the system.
    #[error("port not found: {path}")]
    NotFound {
        /// Operating system path of the port.
        path: String,
    },

    /// The process is not allowed to open the port.
    #[error("permission denied: {path}")]
    PermissionDenied {
        /// Operating system path of the port.
        path: String,
    },

    /// The port exists but is already opened by another process.
    #[error("port busy: {path}")]
    Busy {
        /// Operating system path of the port.
        path: String,
    },

    /// A text that should name a port does not.
    #[error("not the text form of a port identity: {text}")]
    Key {
        /// The text as it was read.
        text: String,
    },

    /// A text names a port of a kind this version does not know.
    #[error("a port of a kind this version does not know: {text}")]
    Kind {
        /// The text as it was read.
        text: String,
    },

    /// The device vanished while the port was open.
    #[error("port disconnected")]
    Disconnected,

    /// A read or write did not finish inside the configured timeout.
    #[error("operation timed out")]
    Timeout,

    /// The driver rejected the requested line parameters.
    #[error("unsupported line parameters")]
    UnsupportedParams,

    /// Port enumeration failed.
    #[error("port enumeration failed")]
    Enumerate {
        /// Underlying driver error.
        #[source]
        #[serde(with = "io_error")]
        source: std::io::Error,
    },

    /// Any other driver error that has no dedicated variant.
    #[error("serial driver error")]
    Driver {
        /// Underlying driver error.
        #[source]
        #[serde(with = "io_error")]
        source: std::io::Error,
    },

    /// Plain I/O failure on an open port.
    #[error("io error")]
    Io {
        /// Underlying I/O error.
        #[source]
        #[serde(with = "io_error")]
        source: std::io::Error,
    },

    /// The supervisor worker thread is gone.
    #[error("supervisor worker stopped")]
    WorkerStopped,

    /// The supervisor worker thread could not be started.
    #[error("supervisor worker could not start")]
    WorkerStart {
        /// Underlying I/O error.
        #[source]
        #[serde(with = "io_error")]
        source: std::io::Error,
    },
}

impl PortError {
    /// True when the error means the device is no longer reachable.
    pub fn is_fatal_for_connection(&self) -> bool {
        matches!(
            self,
            Self::Disconnected | Self::NotFound { .. } | Self::Io { .. } | Self::Driver { .. }
        )
    }
}

/// Keep the native error number when one exists.
mod io_error {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::io::Error;
    pub fn serialize<S: Serializer>(error: &Error, s: S) -> Result<S::Ok, S::Error> {
        (error.raw_os_error(), error.to_string()).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Error, D::Error> {
        let (code, message) = <(Option<i32>, String)>::deserialize(d)?;
        Ok(code
            .map(Error::from_raw_os_error)
            .unwrap_or_else(|| Error::other(message)))
    }
}
