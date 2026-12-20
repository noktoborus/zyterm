//! A deferred open and a one-byte device queue for cancellation tests.
#[path = "../../plugins/abi.rs"]
pub mod abi;
use std::{ffi::CStr, thread};

#[derive(Default)]
struct State {
    scans: usize,
    selected: bool,
    pending: Option<u64>,
    signal: bool,
    opening: Option<u64>,
    write: Option<thread::JoinHandle<u8>>,
}

impl State {
    fn finish(&mut self) -> Option<u8> {
        let worker = self.write.take()?;
        worker.thread().unpark();
        Some(worker.join().unwrap())
    }
}

/// Wake before open returns. Hold the device write until RX or cancellation.
///
/// # Safety
/// Supply a valid step and call stop before freeing its context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(s: *mut abi::Step) {
    let s = unsafe { &mut *s };
    let op = (!s.op.is_null()).then(|| unsafe { CStr::from_ptr(s.op) }.to_bytes());
    if s.state.is_null() {
        s.state = Box::into_raw(Box::<State>::default()).cast();
    }
    let state = unsafe { &mut *s.state.cast::<State>() };
    let reply = |id, name: &CStr| unsafe { (s.event)(s.host, id, name.as_ptr(), c"{}".as_ptr()) };
    match op {
        Some(b"discover") => {
            if s.args.is_null()
                || unsafe { CStr::from_ptr(s.args) } != c"{\"general\":{\"limit\":5}}"
            {
                return reply(s.id, c"error");
            }
            state.scans += 1;
            if state.selected {
                if state.pending.is_some() {
                    return reply(s.id, c"error");
                }
                state.pending = Some(s.id);
                state.signal = true;
                return;
            }
            if let Some(old) = state.pending.take() {
                reply(old, c"error");
            }
            let rows = if state.scans == 1 {
                c"{\"targets\":[{\"id\":\"a:1\",\"name\":\"Alpha\"},{\"id\":\"b\",\"name\":\"Beta\"}]}"
            } else {
                c"{\"targets\":[{\"id\":\"b\",\"name\":\"Beta\"},{\"id\":\"a:1\",\"name\":\"Alpha\"}]}"
            };
            unsafe { (s.event)(s.host, s.id, c"ok".as_ptr(), rows.as_ptr()) }
        }
        Some(b"cancel") => {
            if let Some(id) = state.pending
                && !s.args.is_null()
                && unsafe { CStr::from_ptr(s.args) }.to_bytes()
                    == format!(r#"{{"request":{id}}}"#).as_bytes()
            {
                state.selected = false;
            }
            reply(s.id, c"ok")
        }
        Some(b"open") => {
            if state.scans != 0 {
                if s.args.is_null()
                    || unsafe { CStr::from_ptr(s.args) }
                        != c"{\"profile\":{\"baud\":9600},\"target\":\"a:1\"}"
                {
                    return reply(s.id, c"error");
                }
                state.selected = true;
            }
            state.opening = Some(s.id);
            let wake = s.wake;
            let host = s.host.expose_provenance();
            thread::spawn(move || unsafe { wake(std::ptr::with_exposed_provenance_mut(host)) })
                .join()
                .unwrap();
        }
        Some(b"stop") => {
            state.finish();
            drop(unsafe { Box::from_raw(s.state.cast::<State>()) });
            s.state = std::ptr::null_mut();
        }
        Some(b"close") => {
            state.finish();
            reply(s.id, c"ok");
        }
        Some(b"discard_tx") => {
            let removed = state.finish().is_some();
            reply(s.id, if removed { c"ok" } else { c"error" });
        }
        Some(_) => reply(s.id, c"error"),
        None => {
            if let Some(id) = state.opening.take() {
                reply(id, c"ok");
                return;
            }
            if s.rx_room > 0 && std::mem::take(&mut state.signal) {
                unsafe { (s.rx)(s.host, b"!".as_ptr(), 1) }
            }
            if state.write.is_none() && s.tx_len > 0 {
                let byte = unsafe { *s.tx };
                state.write = Some(thread::spawn(move || {
                    thread::park();
                    byte
                }));
                s.tx_used = 1;
            }
            if s.rx_room > 0
                && let Some(byte) = state.finish()
            {
                unsafe { (s.rx)(s.host, &byte, 1) }
            }
        }
    }
}
