//! The serial protocol owns one supervisor per open path.
use super::abi::Step;
use serde_json::{Value, json};
use serial_driver::{PortBackend, PortError, PortSupervisor, Result, SupervisorConfig};
use std::{
    ffi::{CStr, CString},
    sync::{Arc, Mutex},
};

struct Serial {
    live: Arc<Mutex<bool>>,
    port: PortSupervisor,
    block: Vec<u8>,
    offset: usize,
    session: u64,
}

impl Drop for Serial {
    /// A stalled driver can outlive the supervisor's stop deadline.
    fn drop(&mut self) {
        *self.live.lock().unwrap() = false
    }
}

fn value<T: serde::de::DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).map_err(|_| PortError::UnsupportedParams)
}

fn command(
    s: &mut Step,
    op: &[u8],
    args: Value,
    backend: impl FnOnce() -> Box<dyn PortBackend>,
) -> Result<Value> {
    if op == b"discover" {
        let ports = serial_driver::available_ports()?;
        let targets: Vec<_> = ports
            .iter()
            .filter(|p| p.accessible)
            .map(|p| json!({"id":p.id(),"name":p.path}))
            .collect();
        return Ok(json!({"targets":targets,"ports":ports}));
    }
    if op == b"open" && s.state.is_null() {
        let mut config = SupervisorConfig::new(value(args["target"].clone())?);
        config.params = value(args["params"].clone())?;
        config.rts = value(args["rts"].clone())?;
        config.dtr = value(args["dtr"].clone())?;
        config.lines_interval = value(args["lines_interval"].clone())?;
        config.scan_interval = std::time::Duration::from_millis(20);
        let live = Arc::new(Mutex::new(true));
        let guard = live.clone();
        let host = s.host.expose_provenance();
        let wake = s.wake;
        let ring = Arc::new(move || {
            let alive = guard.lock().unwrap();
            if *alive {
                unsafe { wake(std::ptr::with_exposed_provenance_mut(host)) }
            }
        });
        let port = PortSupervisor::spawn(config, backend(), Some(ring))?;
        s.state = Box::into_raw(Box::new(Serial {
            live,
            port,
            block: Vec::new(),
            offset: 0,
            session: s.id,
        }))
        .cast();
        return Ok(Value::Null);
    }
    let serial = unsafe { s.state.cast::<Serial>().as_mut() }.ok_or(PortError::Disconnected)?;
    let port = &serial.port;
    Ok(match op {
        b"status" => json!(port.status()),
        b"event" => json!(port.try_event()),
        b"history" => {
            let mut rows = Vec::new();
            let scale = port.history(value(args)?, &mut rows);
            json!((scale, rows))
        }
        b"buffer" => {
            let (n, full) = port.read_buffer();
            json!((n + serial.block.len() - serial.offset, full))
        }
        b"limit" => json!(port.set_read_buffer(value(args)?)),
        b"hold" => json!(port.set_read_hold(value(args)?)?),
        b"params" => json!(port.set_params(value(args)?)?),
        b"apply_params" => json!(port.apply_params(value(args)?)?),
        b"rts" => json!(port.set_rts(value(args)?)?),
        b"dtr" => json!(port.set_dtr(value(args)?)?),
        b"apply_rts" => json!(port.apply_rts(value(args)?)?),
        b"apply_dtr" => json!(port.apply_dtr(value(args)?)?),
        b"break" => json!(port.set_break(value(args)?)?),
        b"interval" => json!(port.set_lines_interval(value(args)?)?),
        b"discard_tx" => json!(port.discard_output()?),
        b"reopen" => json!(port.reopen()?),
        _ => return Err(PortError::UnsupportedParams),
    })
}

/// # Safety
/// Serialize calls and retain the host wake context until stop.
pub unsafe fn step(step: *mut Step, backend: impl FnOnce() -> Box<dyn PortBackend>) {
    let s = unsafe { &mut *step };
    if s.op.is_null() {
        let Some(serial) = (unsafe { s.state.cast::<Serial>().as_mut() }) else {
            return;
        };
        if s.id != serial.session {
            return;
        }
        if s.tx_len > 0 {
            serial
                .port
                .write(unsafe { std::slice::from_raw_parts(s.tx, s.tx_len) });
            s.tx_used = s.tx_len;
        }
        if s.rx_room == 0 {
            return;
        }
        if serial.offset == serial.block.len() {
            serial.port.read_into(&mut serial.block);
            serial.offset = 0;
        }
        let bytes = &serial.block[serial.offset..];
        let n = bytes.len().min(s.rx_room);
        if n > 0 {
            unsafe { (s.rx)(s.host, bytes.as_ptr(), n) }
            serial.offset += n;
        }
        return;
    }
    let op = unsafe { CStr::from_ptr(s.op) }.to_bytes();
    let result = if matches!(op, b"stop" | b"close") {
        if !s.state.is_null() {
            drop(unsafe { Box::from_raw(s.state.cast::<Serial>()) });
            s.state = std::ptr::null_mut();
        }
        if op == b"stop" {
            return;
        }
        Ok(Value::Null)
    } else {
        let args = if s.args.is_null() {
            Value::Null
        } else {
            serde_json::from_slice(unsafe { CStr::from_ptr(s.args) }.to_bytes()).unwrap_or_default()
        };
        command(s, op, args, backend)
    };
    let (name, value) = match result {
        Ok(data) => (c"ok", data),
        Err(error) => (c"error", json!(error)),
    };
    let text = CString::new(value.to_string()).unwrap();
    unsafe { (s.event)(s.host, s.id, name.as_ptr(), text.as_ptr()) }
}
