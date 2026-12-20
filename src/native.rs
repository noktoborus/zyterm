//! Serialize calls to each instance. Wake may run concurrently.
use crate::Manifest;
use crate::abi::{Entry, Step};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    io,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        Arc, LazyLock, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::Instant,
};
use zyt_bytes::ByteSwap;

#[derive(Default)]
struct Frame {
    room: usize,
    received: usize,
    events: Vec<(u64, String, serde_json::Value)>,
    failed: bool,
}

struct Signal {
    wake: SyncSender<()>,
    ring: std::sync::OnceLock<Arc<dyn Fn() + Send + Sync>>,
}

#[repr(C)]
struct Context {
    signal: Signal,
    rx: Arc<ByteSwap>,
    frame: RefCell<Frame>,
}

/// The first field is shared. The rest belongs to the calling thread.
unsafe extern "C" fn wake(host: *mut c_void) {
    let signal = unsafe { &*host.cast::<Signal>() };
    if let Some(ring) = signal.ring.get() {
        ring()
    } else {
        let _ = signal.wake.try_send(());
    }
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

/// A source with a stable host callback context.
pub struct Instance {
    entry: Entry,
    state: *mut c_void,
    kind: CString,
    ctx: Box<Context>,
    ready: Receiver<()>,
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
    pub unsafe fn load(manifest: &Manifest, kind: &str, rx: Arc<ByteSwap>) -> io::Result<Self> {
        type Libraries = HashMap<PathBuf, (libloading::Library, Entry)>;
        static LIBRARIES: LazyLock<Mutex<Libraries>> = LazyLock::new(Default::default);
        let file = manifest.resolve(kind)?;
        let cached = LIBRARIES
            .lock()
            .unwrap()
            .get(&file)
            .map(|(_, entry)| *entry);
        let entry = if let Some(entry) = cached {
            entry
        } else {
            let lib =
                unsafe { libloading::Library::new(file.as_path()) }.map_err(io::Error::other)?;
            let entry = *unsafe { lib.get::<Entry>(c"zyt_source_v1") }.map_err(io::Error::other)?;
            LIBRARIES
                .lock()
                .unwrap()
                .entry(file)
                .or_insert((lib, entry))
                .1
        };
        unsafe { Self::from_entry(entry, kind, rx) }
    }

    /// Bind an ABI entry, including a test device.
    ///
    /// # Safety
    /// The entry must remain valid and follow the source ABI through stop.
    pub unsafe fn from_entry(entry: Entry, kind: &str, rx: Arc<ByteSwap>) -> io::Result<Self> {
        let (wake, ready) = sync_channel(1);
        Ok(Self {
            entry,
            state: null_mut(),
            kind: CString::new(kind)?,
            ready,
            ctx: Box::new(Context {
                signal: Signal {
                    wake,
                    ring: Default::default(),
                },
                rx,
                frame: RefCell::default(),
            }),
        })
    }

    /// Route wakes directly to a line before the first call.
    pub fn notify_with(&mut self, ring: Arc<dyn Fn() + Send + Sync>) {
        assert!(self.state.is_null());
        assert!(self.ctx.signal.ring.set(ring).is_ok());
    }

    /// Coalesce host and plugin notifications in the same slot.
    pub fn waker(&self) -> SyncSender<()> {
        self.ctx.signal.wake.clone()
    }

    /// Wait for either side to signal work, optionally until a deadline.
    pub fn wait(&self, until: Option<Instant>) -> bool {
        match until {
            None => self.ready.recv().is_ok(),
            Some(end) => self
                .ready
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .is_ok(),
        }
    }

    /// Pass a command or advance I/O. Keep calls to the same instance exclusive.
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
