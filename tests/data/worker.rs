//! A source that wakes the host before open returns.
#[path = "../../plugins/abi.rs"]
pub mod abi;
use std::ffi::CStr;
/// Complete an open on the following call.
///
/// # Safety
/// The host must provide a valid step and call stop before freeing its context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(s: *mut abi::Step) {
    let s = unsafe { &mut *s };
    if s.op.is_null() {
        if s.state.is_null() {
            return;
        }
        let id = unsafe { Box::from_raw(s.state.cast::<u64>()) };
        s.state = std::ptr::null_mut();
        unsafe { (s.event)(s.host, *id, c"ok".as_ptr(), c"{}".as_ptr()) }
    } else if s.state.is_null() && unsafe { CStr::from_ptr(s.op) } == c"open" {
        s.state = Box::into_raw(Box::new(s.id)).cast();
        let wake = s.wake;
        let host = s.host.expose_provenance();
        std::thread::spawn(move || unsafe { wake(std::ptr::with_exposed_provenance_mut(host)) })
            .join()
            .unwrap();
    } else if !s.state.is_null() {
        drop(unsafe { Box::from_raw(s.state.cast::<u64>()) });
        s.state = std::ptr::null_mut();
    }
}
