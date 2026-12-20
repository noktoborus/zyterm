//! Local console library for the native source host.
#[path = "../abi.rs"]
pub mod abi;
mod source;

/// Native console entry point.
///
/// # Safety
/// Keep the ABI context alive through stop and call one step at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zyt_source_v1(step: *mut abi::Step) {
    unsafe { source::step(step) }
}
