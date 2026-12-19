//! One worker owns the library state. Only wake may run on another thread.
use crate::Manifest;
use crate::abi::{Entry, Step};
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    io,
    path::Path,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};
use zyt_bytes::ByteSwap;

struct Wake {
    worker: thread::Thread,
    ready: AtomicBool,
}

#[derive(Default)]
struct Frame {
    room: usize,
    received: usize,
    events: Vec<(u64, String, serde_json::Value)>,
    failed: bool,
}

#[repr(C)]
struct Context {
    wake: Wake,
    rx: Arc<ByteSwap>,
    frame: RefCell<Frame>,
}

/// The first field is shared. The rest belongs to the calling thread.
unsafe extern "C" fn wake(host: *mut c_void) {
    let signal = unsafe { &*host.cast::<Wake>() };
    signal.ready.store(true, Ordering::Release);
    signal.worker.unpark();
}

unsafe extern "C" fn rx(host: *mut c_void, data: *const u8, n: usize) {
    let ctx = unsafe { &*host.cast::<Context>() };
    let mut f = ctx.frame.borrow_mut();
    if data.is_null() || n == 0 || n > f.room || n > isize::MAX as usize || f.received != 0 {
        f.failed = true;
        return;
    }
    ctx.rx.push(unsafe { std::slice::from_raw_parts(data, n) });
    f.received = n;
}

unsafe extern "C" fn event(host: *mut c_void, id: u64, name: *const c_char, json: *const c_char) {
    let ctx = unsafe { &*host.cast::<Context>() };
    let mut f = ctx.frame.borrow_mut();
    if name.is_null() || json.is_null() || f.events.len() >= 256 {
        f.failed = true;
        return;
    }
    let name = unsafe { CStr::from_ptr(name) }.to_str();
    let data = unsafe { CStr::from_ptr(json) }.to_bytes();
    if let (Ok(name), Ok(value)) = (name, serde_json::from_slice(data)) {
        f.events.push((id, name.to_owned(), value));
    } else {
        f.failed = true
    }
}

/// A source bound to the worker that loaded it.
pub struct Instance {
    entry: Entry,
    state: *mut c_void,
    kind: CString,
    ctx: Box<Context>,
}

/// Results of one call. The caller retains the unaccepted TX suffix.
pub struct Progress {
    /// Bytes accepted by the source.
    pub sent: usize,
    /// Bytes appended to the host buffer.
    pub received: usize,
    /// Request ID, event name and control data.
    pub events: Vec<(u64, String, serde_json::Value)>,
}

impl Instance {
    /// Load a trusted source from the manifest directory on the current thread.
    ///
    /// # Safety
    /// The library must follow plugins/abi.rs, including callback lifetimes and stop.
    pub unsafe fn load(path: &Path, kind: &str, rx: Arc<ByteSwap>) -> io::Result<Self> {
        let file = Manifest::read(path)?.resolve(path, kind)?;
        let lib = unsafe { libloading::Library::new(file.as_path()) }.map_err(io::Error::other)?;
        let entry = *unsafe { lib.get::<Entry>(c"zyt_source_v1") }.map_err(io::Error::other)?;
        std::mem::forget(lib);
        Ok(Self {
            entry,
            state: null_mut(),
            kind: CString::new(kind).unwrap(),
            ctx: Box::new(Context {
                wake: Wake {
                    worker: thread::current(),
                    ready: AtomicBool::new(false),
                },
                rx,
                frame: RefCell::default(),
            }),
        })
    }

    /// Wait for a retained plugin wake. Return false on timeout.
    pub fn wait(&self, until: Instant) -> bool {
        let signal = &self.ctx.wake;
        while !signal.ready.swap(false, Ordering::Acquire) {
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return false;
            };
            thread::park_timeout(left);
        }
        true
    }

    /// Pass a command or advance I/O. Only the worker may call this.
    pub fn step(
        &mut self,
        id: u64,
        command: Option<(&CStr, Option<&CStr>)>,
        tx: &[u8],
        held: bool,
    ) -> io::Result<Progress> {
        let cap = self.ctx.rx.size();
        let room = if held || command.is_some() {
            0
        } else if cap == 0 {
            usize::MAX
        } else {
            cap.saturating_sub(self.ctx.rx.len())
        };
        let tx = if command.is_some() { &[][..] } else { tx };
        self.ctx.frame.borrow_mut().room = room;
        let mut step = Step {
            state: self.state,
            host: std::ptr::from_ref(&*self.ctx).cast_mut().cast(),
            wake,
            event,
            kind: self.kind.as_ptr(),
            op: command.map_or(null(), |c| c.0.as_ptr()),
            id,
            args: command.and_then(|c| c.1).map_or(null(), CStr::as_ptr),
            tx: tx.as_ptr(),
            tx_len: tx.len(),
            tx_used: 0,
            rx_room: room,
            rx,
        };
        unsafe { (self.entry)(&mut step) };
        self.state = step.state;
        let f = self.ctx.frame.take();
        if f.failed || step.tx_used > tx.len() {
            return Err(io::Error::other("invalid plugin result"));
        }
        Ok(Progress {
            sent: step.tx_used,
            received: f.received,
            events: f.events,
        })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.step(0, Some((c"stop", None)), &[], true);
    }
}
