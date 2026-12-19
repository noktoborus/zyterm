//! Shared Rust declarations for native sources.
use std::ffi::{c_char, c_void};

/// Borrowed arguments for one source call. Only state and the wake pair survive.
#[repr(C)]
pub struct Step {
    /// Plugin state. Starts null.
    pub state: *mut c_void,
    /// Host context. Retain only with wake until stop.
    pub host: *mut c_void,
    /// Schedule a step from any thread.
    pub wake: unsafe extern "C" fn(*mut c_void),
    /// Report a named UTF-8 JSON event during the call.
    pub event: unsafe extern "C" fn(*mut c_void, u64, *const c_char, *const c_char),
    /// Source type ID.
    pub kind: *const c_char,
    /// Command name or null for I/O.
    pub op: *const c_char,
    /// Request or session ID.
    pub id: u64,
    /// UTF-8 JSON arguments or null.
    pub args: *const c_char,
    /// Borrowed TX bytes.
    pub tx: *const u8,
    /// Length of TX in bytes.
    pub tx_len: usize,
    /// Set the accepted prefix length.
    pub tx_used: usize,
    /// Maximum RX bytes for this call. Zero pauses input.
    pub rx_room: usize,
    /// Publish one nonempty RX block before returning.
    pub rx: unsafe extern "C" fn(*mut c_void, *const u8, usize),
}
/// Export this signature under the name zyt_source_v1.
pub type Entry = unsafe extern "C" fn(*mut Step);
