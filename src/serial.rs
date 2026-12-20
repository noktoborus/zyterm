//! Typed controls for the serial plugin. Device I/O stays on its private worker.
use crate::screen::Wire;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    ffi::{CStr, CString},
    sync::{Arc, Mutex},
    time::Duration,
};
use zyt_bytes::ByteSwap;
use zyt_serial::{
    ControlLines, LineHold, LineParams, LineSample, LineScale, PortError, PortEvent, PortInfo,
    PortStatus, Result,
};
use zyterm::Instance;

struct Driver(Instance);

/// The serial entry owns a thread-safe supervisor. A single mutex serializes
/// ABI calls from the line, the script and the window, including stop.
unsafe impl Send for Driver {}

/// Byte stream and controls of a single open serial plugin.
pub struct Serial {
    driver: Mutex<Driver>,
    rx: Arc<ByteSwap>,
}

impl Serial {
    /// Load only the serial library installed with this executable.
    pub fn load() -> crate::error::Result<Self> {
        let rx = ByteSwap::with_capacity(8192);
        let plugin = crate::plugins::bundled("serial")
            .and_then(|m| unsafe { Instance::load(&m, "serial", rx.clone()) })
            .map_err(|source| crate::error::AppError::Plugin { source })?;
        Ok(Self {
            driver: Mutex::new(Driver(plugin)),
            rx,
        })
    }

    /// Drive the same protocol with the test device.
    #[cfg(test)]
    ///
    /// # Safety
    /// The entry must support serialized calls from different threads.
    pub unsafe fn fixture(entry: zyterm::abi::Entry) -> Self {
        let rx = ByteSwap::with_capacity(8192);
        let plugin = unsafe { Instance::from_entry(entry, "serial", rx.clone()) }.unwrap();
        Self {
            driver: Mutex::new(Driver(plugin)),
            rx,
        }
    }

    fn call<T: DeserializeOwned>(&self, op: &CStr, args: impl Serialize) -> Result<T> {
        let text = serde_json::to_string(&args).map_err(|_| PortError::UnsupportedParams)?;
        let data = CString::new(text).map_err(|_| PortError::UnsupportedParams)?;
        let mut driver = self.driver.lock().unwrap();
        let mut result = driver
            .0
            .step(1, Some((op, Some(&data))), &[], true)
            .map_err(|source| PortError::Driver { source })?;
        let Some((1, event, data)) = result.events.pop() else {
            return Err(PortError::WorkerStopped);
        };
        if event == "error" {
            return Err(serde_json::from_value(data).unwrap_or(PortError::WorkerStopped));
        }
        if event != "ok" {
            return Err(PortError::WorkerStopped);
        }
        serde_json::from_value(data).map_err(|_| PortError::WorkerStopped)
    }

    /// List available paths and the access rights of this process.
    pub fn discover() -> crate::error::Result<Vec<PortInfo>> {
        #[derive(serde::Deserialize)]
        struct List {
            ports: Vec<PortInfo>,
        }
        Ok(Self::load()?.call::<List>(c"discover", ())?.ports)
    }

    /// Attach the line before the driver can publish its first input.
    pub fn open(&mut self, options: serde_json::Value, ring: zyt_serial::Notify) -> Result<()> {
        self.driver.get_mut().unwrap().0.notify_with(ring);
        self.call(c"open", options)
    }

    /// Read the supervisor snapshot without polling the device.
    pub fn status(&self) -> PortStatus {
        self.call(c"status", ()).unwrap_or_else(|_| PortStatus {
            state: zyt_serial::PortState::Disconnected,
            path: None,
            lines: Default::default(),
            held_break: false,
            input_queue: 0,
            output_queue: 0,
            params: Default::default(),
            pending_output: 0,
        })
    }
    /// Take one pending modem or connection event.
    pub fn try_event(&self) -> Option<PortEvent> {
        self.call(c"event", ()).ok().flatten()
    }
    /// Read samples only when the history is visible.
    pub fn history(&self, count: usize, out: &mut Vec<LineSample>) -> LineScale {
        let (scale, rows) = self.call(c"history", count).unwrap_or_default();
        *out = rows;
        scale
    }
    /// Change the device read threshold.
    pub fn set_read_buffer(&self, n: usize) {
        let _ = self.call::<()>(c"limit", n);
    }
    /// Return the queued byte count and back pressure state.
    pub fn read_buffer(&self) -> (usize, bool) {
        self.call(c"buffer", ()).unwrap_or_default()
    }
    /// Ask for new line parameters.
    pub fn set_params(&self, p: LineParams) -> Result<()> {
        self.call(c"params", p)
    }
    /// Wait for the applied parameters.
    pub fn apply_params(&self, p: LineParams) -> Result<LineParams> {
        self.call(c"apply_params", p)
    }
    /// Set RTS.
    pub fn set_rts(&self, h: LineHold) -> Result<()> {
        self.call(c"rts", h)
    }
    /// Set DTR.
    pub fn set_dtr(&self, h: LineHold) -> Result<()> {
        self.call(c"dtr", h)
    }
    /// Set RTS and wait for confirmation.
    pub fn apply_rts(&self, h: LineHold) -> Result<ControlLines> {
        self.call(c"apply_rts", h)
    }
    /// Set DTR and wait for confirmation.
    pub fn apply_dtr(&self, h: LineHold) -> Result<ControlLines> {
        self.call(c"apply_dtr", h)
    }
    /// Set BREAK.
    pub fn set_break(&self, on: bool) -> Result<()> {
        self.call(c"break", on)
    }
    /// Pause or resume reading at the device.
    pub fn set_read_hold(&self, on: bool) -> Result<()> {
        self.call(c"hold", on)
    }
    /// Change the modem sampling period.
    pub fn set_lines_interval(&self, interval: Duration) -> Result<()> {
        self.call(c"interval", interval)
    }
    /// Clear pending writes and the driver queue.
    pub fn discard_output(&self) -> Result<()> {
        self.call(c"discard_tx", ())
    }
    /// Reopen the original path.
    pub fn reopen(&self) -> Result<()> {
        self.call(c"reopen", ())
    }
}

impl Wire for Serial {
    fn read_into(&self, spare: &mut Vec<u8>) {
        let mut driver = self.driver.lock().unwrap();
        if let Err(e) = driver.0.step(1, None, &[], false) {
            log::error!("serial read: {e}")
        }
        self.rx.take_into(spare)
    }
    fn write(&self, data: &[u8]) {
        let mut driver = self.driver.lock().unwrap();
        if !matches!(driver.0.step(1,None,data,true),Ok(p) if p.sent==data.len()) {
            log::error!("serial plugin rejected output")
        }
    }
    fn waiting(&self) -> usize {
        self.read_buffer().0
    }
    fn pending_output(&self) -> usize {
        self.status().pending_output
    }
}
