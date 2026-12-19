//! Echo one fixed binary source.
#![deny(missing_docs)]

#[path = "../abi.rs"]
pub mod abi;
use std::ffi::CStr;

/// Echo as much of the current block as fits.
///
/// # Safety
/// The host supplies a live step, valid callbacks and a terminated command.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(step: *mut abi::Step) {
    let s = unsafe { &mut *step };
    if s.op.is_null() {
        let n = s.tx_len.min(s.rx_room);
        if n != 0 {
            unsafe { (s.rx)(s.host, s.tx, n) };
        }
        s.tx_used = n;
        return;
    }
    let (name, data) = match unsafe { CStr::from_ptr(s.op) }.to_bytes() {
        b"stop" => return,
        b"open" | b"close" => (c"ok", c"{}"),
        _ => (c"error", c"{\"code\":\"unsupported\"}"),
    };
    unsafe { (s.event)(s.host, s.id, name.as_ptr(), data.as_ptr()) };
}
