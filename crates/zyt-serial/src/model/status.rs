//! State, events and timing of a serial connection.

use super::{ControlLines, LineParams, PortError};
use std::sync::Arc;
use std::time::Duration;

/// Connection state of the supervised port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PortState {
    /// No device; the worker scans for the target.
    Disconnected,
    /// The device was found and is being opened.
    Opening,
    /// The port is open and data flows.
    Connected,
}

/// Control plane message from the worker to the user interface.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum PortEvent {
    /// The port was opened at this path.
    Opened {
        /// Operating system path the device appeared at.
        path: String,
    },
    /// The connection was lost; the worker keeps scanning.
    Lost {
        /// Reason the connection ended.
        error: PortError,
    },
    /// An operation failed without ending the connection.
    Failed {
        /// Reason of the failure.
        error: PortError,
    },
    /// New modem line levels.
    Lines(ControlLines),
    /// The line read back from the driver changed with nothing of this side
    /// asking: another program set it.
    LineChanged {
        /// The line the driver has now.
        params: LineParams,
    },
    /// The worker stopped.
    Stopped,
}

/// How long the worker waits between two snapshots of the modem lines, before
/// a caller says otherwise.
///
/// Four readings a second is what a line changing under somebody's hand looks
/// like, and each of them is one call into the driver.
pub const DEFAULT_LINES_INTERVAL: Duration = Duration::from_millis(250);

/// The shortest and the longest wait between two snapshots a caller may ask
/// for.
///
/// Nought is not an interval: a worker polling the lines with no wait at all
/// spends the whole thread on one ioctl, and the reading of the port waits
/// behind it. The far end of the range is a line looked at once a minute, which
/// is a port nobody is watching.
pub const LINES_INTERVAL_RANGE: std::ops::RangeInclusive<Duration> =
    Duration::from_millis(10)..=Duration::from_secs(60);

/// Observable state of the port, kept up to date by the worker.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PortStatus {
    /// Connection state.
    pub state: PortState,
    /// Path the port is open at, when connected.
    pub path: Option<String>,
    /// Last known modem line levels.
    pub lines: ControlLines,
    /// Whether the transmission line is held in the break condition from here.
    pub held_break: bool,
    /// Bytes the driver has taken off the line and nobody has read yet.
    pub input_queue: usize,
    /// Bytes the driver has taken from this side and not put on the line yet.
    pub output_queue: usize,
    /// The line as the driver has it, read back after every set and with the
    /// modem lines. While no port is open, or nothing could be read, it is
    /// what was asked.
    pub params: LineParams,
    /// Bytes waiting to go out: our own buffer plus the queue of the driver.
    pub pending_output: usize,
}

/// Callback used to wake the user interface when bytes or events arrive.
pub type Notify = Arc<dyn Fn() + Send + Sync>;
