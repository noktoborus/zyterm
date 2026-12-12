//! Loopback transport for the session tests. Only the test binary owns a runtime.

use super::{ScreenCommand, Session};
use crate::line::Line;
use crate::screen::Wire;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Barrier, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::runtime::{Builder, Handle};
use tokio::sync::oneshot;
use tokio::task::{AbortHandle, JoinHandle};
use zyt_bytes::ByteSwap;
use zyt_script::Line as _;

const LIMIT: Duration = Duration::from_secs(5);

struct Worker {
    handle: Handle,
    stop: oneshot::Sender<()>,
    thread: thread::JoinHandle<()>,
}

impl Worker {
    fn start() -> Self {
        let runtime = Builder::new_current_thread().enable_io().build().unwrap();
        let handle = runtime.handle().clone();
        let (stop, stopped) = oneshot::channel();
        let thread = thread::spawn(move || {
            let _ = runtime.block_on(stopped);
        });
        Self {
            handle,
            stop,
            thread,
        }
    }
}

struct Socket {
    rx: Arc<ByteSwap>,
    tx: Arc<ByteSwap>,
    cancel: AbortHandle,
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.cancel.abort();
    }
}

impl Wire for Socket {
    fn read_into(&self, spare: &mut Vec<u8>) {
        self.rx.take_into(spare);
    }

    fn write(&self, bytes: &[u8]) {
        self.tx.push(bytes);
    }

    fn pending_output(&self) -> usize {
        self.tx.len()
    }

    fn waiting(&self) -> usize {
        self.rx.len()
    }
}

/// Keep each direction alive when the other stalls. A partial write stays
/// inside write_all until the stream closes or this connection is dropped.
async fn pump(
    mut socket: tokio::net::TcpStream,
    rx: Arc<ByteSwap>,
    tx: Arc<ByteSwap>,
    notify: Arc<dyn Fn() + Send + Sync>,
) -> io::Result<()> {
    let (mut reader, mut writer) = socket.split();
    let input = async {
        let mut bytes = [0; 4096];
        loop {
            let room = rx.wait_for_space().await.min(bytes.len());
            if room == 0 {
                continue;
            }
            let count = reader.read(&mut bytes[..room]).await?;
            if count == 0 {
                return Ok(());
            }
            rx.push(&bytes[..count]);
            notify();
        }
    };
    let output = async {
        let mut bytes = Vec::new();
        loop {
            if tx.wait_for_data().await {
                tx.take_into(&mut bytes);
                writer.write_all(&bytes).await?;
            }
        }
    };
    tokio::select! {
        result = input => result,
        result = output => result,
    }
}

fn until(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < LIMIT);
        thread::park_timeout(Duration::from_millis(1));
    }
}

fn attach(
    handle: &Handle,
    line: &Arc<Line>,
    open: impl Future<Output = io::Result<tokio::net::TcpStream>> + Send + 'static,
) -> JoinHandle<io::Result<()>> {
    let rx = ByteSwap::with_size(4);
    let tx = ByteSwap::with_size(0);
    let notify = line.notify();
    let task = handle.spawn({
        let rx = rx.clone();
        let tx = tx.clone();
        async move {
            let stream = open.await?;
            pump(stream, rx, tx, notify).await
        }
    });
    line.attach(Some(Arc::new(Socket {
        rx,
        tx,
        cancel: task.abort_handle(),
    })));
    task
}

fn connect(handle: &Handle, line: &Arc<Line>) -> (TcpStream, JoinHandle<io::Result<()>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let task = attach(handle, line, tokio::net::TcpStream::connect(address));
    listener.set_nonblocking(true).unwrap();
    let mut peer = None;
    until(|| match listener.accept() {
        Ok((socket, _)) => {
            peer = Some(socket);
            true
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
        Err(error) => panic!("{error}"),
    });
    let peer = peer.unwrap();
    peer.set_read_timeout(Some(LIMIT)).unwrap();
    peer.set_write_timeout(Some(LIMIT)).unwrap();
    (peer, task)
}

#[test]
fn one_worker_drives_independent_connections_and_stops() {
    let runtime = OnceLock::new();
    let barrier = Barrier::new(2);
    let first = || {
        barrier.wait();
        runtime
            .get_or_init(Worker::start)
            .handle
            .spawn(async { thread::current().id() })
    };
    let (one, two) = thread::scope(|scope| {
        let one = scope.spawn(first);
        let two = first();
        (one.join().unwrap(), two)
    });
    let worker = runtime.into_inner().unwrap();
    for task in [one, two] {
        until(|| task.is_finished());
        assert_eq!(
            pollster::block_on(task).unwrap(),
            worker.thread.thread().id()
        );
    }
    let idle = worker.handle.metrics().num_alive_tasks();
    let line = Line::new(Arc::new(|| {}));
    let pending = attach(&worker.handle, &line, std::future::pending());
    let (mut stalled, old) = connect(&worker.handle, &line);
    until(|| pending.is_finished());
    assert!(pollster::block_on(pending).unwrap_err().is_cancelled());
    let screen = line.screen();
    stalled.write_all(b"old data").unwrap();
    until(|| screen.waiting() == 4);
    screen.write(b"key");
    let mut key = [0; 3];
    stalled.read_exact(&mut key).unwrap();
    assert_eq!(&key, b"key");
    screen.write(&vec![1; 8 * 1024 * 1024]);
    until(|| screen.pending_output() == 0);
    screen.write(b"stale");

    let mut session = Session::new(Arc::new(|| {})).unwrap();
    let (mut peer, active) = connect(&worker.handle, &session.link);
    session.send(ScreenCommand::Wire {
        wire: Some(session.link.screen()),
        lossy: false,
    });
    let script = session.link.run(true, Arc::new(|_, _| false), None);
    peer.write_all(b"abcdefgh").unwrap();
    let mut bytes = Vec::new();
    until(|| script.waiting() == 4);
    script.read(&mut bytes, LIMIT);
    assert_eq!(bytes, b"abcd");
    script.write(&bytes);
    let mut reply = [0; 4];
    peer.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"abcd");
    script.close();
    drop(script);
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    until(|| active.is_finished());
    pollster::block_on(active).unwrap().unwrap();
    until(|| {
        assert!(session.pump().is_empty());
        session
            .content()
            .cell(3, 0)
            .is_some_and(|cell| cell.ch == 'h')
    });
    assert_eq!(session.link.counters().bytes_in, 8);
    session.disconnect();

    let (mut next, new) = connect(&worker.handle, &line);
    until(|| old.is_finished());
    assert!(pollster::block_on(old).unwrap_err().is_cancelled());
    screen.read_into(&mut bytes);
    assert!(bytes.is_empty());
    screen.write(b"new");
    next.read_exact(&mut key).unwrap();
    assert_eq!(&key, b"new");
    let body: Vec<_> = (0..=255u8).cycle().take(4 * 1024 * 1024).collect();
    screen.write(&body);
    until(|| screen.pending_output() == 0);
    next.write_all(b"tick").unwrap();
    until(|| screen.waiting() == 4);
    screen.read_into(&mut bytes);
    assert_eq!(bytes, b"tick");
    let mut received = vec![0; body.len()];
    next.read_exact(&mut received).unwrap();
    assert!(received == body);
    line.attach(None);
    until(|| new.is_finished());
    assert!(pollster::block_on(new).unwrap_err().is_cancelled());
    let (_peer, closing) = connect(&worker.handle, &session.link);
    let started = Instant::now();
    drop(session.leave());
    drop(session);
    until(|| closing.is_finished());
    assert!(pollster::block_on(closing).unwrap_err().is_cancelled());
    until(|| worker.handle.metrics().num_alive_tasks() == idle);
    let Worker { stop, thread, .. } = worker;
    stop.send(()).unwrap();
    thread.join().unwrap();
    assert!(started.elapsed() < crate::exit::LIMIT);
}
