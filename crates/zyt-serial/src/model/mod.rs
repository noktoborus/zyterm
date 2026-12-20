//! Serial connection values shared with callers.

mod error;
mod history;
mod lines;
mod params;
mod port;
mod status;

pub use error::{PortError, Result};
pub use history::{LINE_HISTORY_SAMPLES, LineHistory, LineSample, LineScale, Signal};
pub use lines::{ControlLines, LineEdges, LineHold, LineHolds};
pub use params::{
    COMMON_BAUD_RATES, DataBits, FlowControl, HUPCL_SUPPORTED, LineParams, Parity, StopBits,
};
pub use port::{PortId, PortInfo, PortKind, UsbInfo};
pub use status::{
    DEFAULT_LINES_INTERVAL, LINES_INTERVAL_RANGE, Notify, PortEvent, PortState, PortStatus,
};
