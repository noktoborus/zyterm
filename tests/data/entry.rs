use super::{State, abi, step};
use std::ffi::CStr;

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
    step(s, state, op);
    if op == Some(b"stop") {
        drop(unsafe { Box::from_raw(s.state.cast::<State>()) });
        s.state = std::ptr::null_mut();
    }
}
