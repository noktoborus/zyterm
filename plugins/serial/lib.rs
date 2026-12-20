//! Serial device plugin. The supervisor owns the driver on its own thread.
#[path = "../abi.rs"]
pub mod abi;
mod source;

/// Dispatch one serialized call.
///
/// # Safety
/// Keep the ABI context alive until stop returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(step: *mut abi::Step) {
    unsafe { source::step(step, || Box::new(serial_driver::SystemBackend::new())) }
}
