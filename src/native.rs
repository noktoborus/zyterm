//! One worker owns the library state. Only wake may run on another thread.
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

#[repr(C)]
struct Context {
    wake: SyncSender<()>,
    rx: Arc<ByteSwap>,
    frame: RefCell<Frame>,
}

/// The first field is shared. The rest belongs to the calling thread.
unsafe extern "C" fn wake(host: *mut c_void) {
    let signal = unsafe { &*host.cast::<SyncSender<()>>() };
    let _ = signal.try_send(());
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
        Self::bind(entry, kind, rx)
    }

    /// The packaged application loads the console shipped beside its executable.
    ///
    /// # Safety
    /// The install directory and its console plugin must be trusted.
    pub unsafe fn console(rx: Arc<ByteSwap>) -> io::Result<Self> {
        #[cfg(feature = "external-console")]
        {
            let path = std::env::current_exe()?
                .with_file_name("zyterm-plugins")
                .join("console/plugin.json");
            let manifest = Manifest::read(&path)?;
            unsafe { Self::load(&manifest, "console", rx) }
        }
        #[cfg(not(feature = "external-console"))]
        Self::bind(crate::console::step, "console", rx)
    }

    fn bind(entry: Entry, kind: &str, rx: Arc<ByteSwap>) -> io::Result<Self> {
        let (wake, ready) = sync_channel(1);
        Ok(Self {
            entry,
            state: null_mut(),
            kind: CString::new(kind).unwrap(),
            ready,
            ctx: Box::new(Context {
                wake,
                rx,
                frame: RefCell::default(),
            }),
        })
    }

    /// Coalesce host and plugin notifications in the same slot.
    pub fn waker(&self) -> SyncSender<()> {
        self.ctx.wake.clone()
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
