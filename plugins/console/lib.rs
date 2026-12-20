//! One local child per open. The PTY owns its reader and writer.
#[path = "../abi.rs"]
pub mod abi;
use abi::Step;
use ptry_driver::{PtyConfig, PtyError, PtySession};
use serde::Deserialize;
use std::ffi::{CStr, CString};
use std::sync::Arc;

#[derive(Deserialize)]
struct Size {
    columns: u16,
    rows: u16,
    #[serde(default)]
    cell: (u16, u16),
}

#[derive(Deserialize)]
struct Start {
    program: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    environment: Vec<(String, String)>,
    #[serde(flatten)]
    size: Size,
}

struct Console {
    pty: PtySession,
    block: Vec<u8>,
    offset: usize,
    session: u64,
}

impl Drop for Console {
    /// No worker may wake the host after stop returns.
    fn drop(&mut self) {
        self.pty.shutdown_and_wait();
    }
}

fn args<T: serde::de::DeserializeOwned>(s: &Step) -> Option<T> {
    if s.args.is_null() {
        return None;
    }
    serde_json::from_slice(unsafe { CStr::from_ptr(s.args) }.to_bytes()).ok()
}

fn reply(s: &Step, event: &CStr, data: &CStr) {
    unsafe { (s.event)(s.host, s.id, event.as_ptr(), data.as_ptr()) }
}

fn open(s: &mut Step, start: Start) {
    let config = PtyConfig {
        program: Some(start.program),
        args: start.args,
        environment: start.environment,
        columns: start.size.columns,
        rows: start.size.rows,
        cell: start.size.cell,
    };
    let wake = s.wake;
    let host = s.host.expose_provenance();
    let notify = Arc::new(move || unsafe { wake(std::ptr::with_exposed_provenance_mut(host)) });
    match PtySession::spawn(&config, Some(notify)) {
        Ok(pty) => {
            s.state = Box::into_raw(Box::new(Console {
                pty,
                block: Vec::new(),
                offset: 0,
                session: s.id,
            }))
            .cast();
            reply(s, c"ok", c"{}")
        }
        Err(e) => {
            let data = match e {
                PtyError::Spawn { .. } => c"{\"code\":\"spawn\"}",
                PtyError::Open { .. } | PtyError::Pipes { .. } => c"{\"code\":\"open\"}",
                _ => c"{\"code\":\"ended\"}",
            };
            reply(s, c"error", data)
        }
    }
}

impl Console {
    fn transfer(&mut self, s: &mut Step) {
        if s.tx_len > 0 && self.pty.pending_output() == 0 {
            let n = s.tx_len.min(64 * 1024);
            self.pty
                .write(unsafe { std::slice::from_raw_parts(s.tx, n) });
            s.tx_used = n;
        }
        let held = s.rx_room == 0;
        if held != self.pty.read_hold() {
            self.pty.set_read_hold(held)
        }
        if !held && self.offset == self.block.len() {
            self.pty.read_into(&mut self.block);
            self.offset = 0;
        }
        let bytes = &self.block[self.offset..];
        let n = bytes.len().min(s.rx_room);
        if n > 0 {
            unsafe { (s.rx)(s.host, bytes.as_ptr(), n) }
            self.offset += n;
        }
        if self.offset == self.block.len() && !self.pty.is_running() {
            let data =
                CString::new(serde_json::json!({"code":self.pty.exit_code()}).to_string()).unwrap();
            reply(s, c"rx_end", &data);
        }
    }
}

/// Run one console command or advance the byte stream.
///
/// # Safety
/// Supply a live ABI step and serialize calls through stop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(step: *mut Step) {
    let s = unsafe { &mut *step };
    let op = (!s.op.is_null()).then(|| unsafe { CStr::from_ptr(s.op) }.to_bytes());
    let state = s.state.cast::<Console>();
    match op {
        Some(b"close" | b"stop") => {
            if !state.is_null() {
                drop(unsafe { Box::from_raw(state) });
                s.state = std::ptr::null_mut();
            }
            if op == Some(b"close") {
                reply(s, c"ok", c"{}")
            }
            return;
        }
        Some(b"open") if state.is_null() => {
            if let Some(start) = args(s) {
                return open(s, start);
            }
        }
        Some(b"resize") if !state.is_null() => {
            if let Some(size) = args::<Size>(s)
                && unsafe { &*state }
                    .pty
                    .resize(size.columns, size.rows, size.cell)
                    .is_ok()
            {
                return reply(s, c"ok", c"{}");
            }
        }
        None if !state.is_null() && s.id == unsafe { &*state }.session => {
            return unsafe { &mut *state }.transfer(s);
        }
        _ => {}
    }
    reply(s, c"error", c"{}")
}
