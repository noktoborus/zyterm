//! State machine tests driven by a fake device.

use serial_driver::{
    ControlLines, LineHold, LineParams, PortBackend, PortError, PortEvent, PortHandle, PortId,
    PortState, PortSupervisor, Result, STOP_LIMIT, Signal, SupervisorConfig,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Device {
    present: bool,
    path: String,
    /// Another program holds the node: an open is refused as busy.
    busy: bool,
    /// How many times the port was opened.
    opens: u32,
    /// The line the driver keeps.
    line: LineParams,
    /// The one speed this driver can make: any other is rounded to it.
    only_speed: Option<u32>,
    /// The driver refuses every line it is given.
    refuses: bool,
    incoming: Vec<u8>,
    written: Vec<u8>,
    fail_next_read: bool,
    rts: bool,
    held_break: bool,
    /// Changes of Ring Indicator the driver would have counted.
    rings: u32,
    pending_write: usize,
    /// Most the driver takes in one write, as a slow line would.
    write_chunk: usize,
    /// How long one read sits in the driver, as a stuck adapter would.
    read_stall: Duration,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            present: false,
            path: String::new(),
            busy: false,
            opens: 0,
            line: LineParams::default(),
            only_speed: None,
            refuses: false,
            incoming: Vec::new(),
            written: Vec::new(),
            fail_next_read: false,
            rts: false,
            held_break: false,
            rings: 0,
            pending_write: 0,
            write_chunk: usize::MAX,
            read_stall: Duration::ZERO,
        }
    }
}

#[derive(Clone)]
struct FakeBackend {
    device: Arc<Mutex<Device>>,
}

impl PortBackend for FakeBackend {
    fn open(&self, path: &str) -> Result<Box<dyn PortHandle>> {
        let mut device = self.device.lock().unwrap();
        if !device.present || device.path != path {
            return Err(PortError::NotFound {
                path: path.to_string(),
            });
        }
        if device.busy {
            return Err(PortError::Busy {
                path: path.to_string(),
            });
        }
        device.rts = true;
        device.opens += 1;
        Ok(Box::new(FakeHandle {
            device: self.device.clone(),
        }))
    }
}

struct FakeHandle {
    device: Arc<Mutex<Device>>,
}

impl PortHandle for FakeHandle {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let stall = self.device.lock().unwrap().read_stall;
        std::thread::sleep(Duration::from_millis(5).max(stall));
        let mut device = self.device.lock().unwrap();
        if device.fail_next_read || !device.present {
            device.fail_next_read = false;
            return Err(PortError::Disconnected);
        }
        if device.incoming.is_empty() {
            return Ok(0);
        }
        let count = device.incoming.len().min(buf.len());
        buf[..count].copy_from_slice(&device.incoming[..count]);
        device.incoming.drain(..count);
        Ok(count)
    }

    fn write_some(&mut self, data: &[u8]) -> Result<usize> {
        let mut device = self.device.lock().unwrap();
        if !device.present {
            return Err(PortError::Disconnected);
        }
        let taken = data.len().min(device.write_chunk);
        device.written.extend_from_slice(&data[..taken]);
        Ok(taken)
    }

    fn lines(&mut self) -> Result<ControlLines> {
        let device = self.device.lock().unwrap();
        Ok(ControlLines {
            rts_asked: device.rts,
            rts: Some(device.rts),
            cts: device.present,
            ..ControlLines::default()
        })
    }

    fn set_rts(&mut self, level: bool) -> Result<()> {
        self.device.lock().unwrap().rts = level;
        Ok(())
    }

    fn set_dtr(&mut self, _level: bool) -> Result<()> {
        Ok(())
    }

    fn discard_output(&mut self) -> Result<()> {
        self.device.lock().unwrap().pending_write = 0;
        Ok(())
    }

    fn line_changes(&mut self) -> Option<serial_driver::LineEdges> {
        Some(serial_driver::LineEdges {
            ring: self.device.lock().unwrap().rings,
            ..serial_driver::LineEdges::default()
        })
    }

    fn set_break(&mut self, held: bool) -> Result<()> {
        self.device.lock().unwrap().held_break = held;
        Ok(())
    }

    fn pending_read(&mut self) -> Result<usize> {
        Ok(self.device.lock().unwrap().incoming.len())
    }

    fn set_params(&mut self, params: &LineParams) -> Result<()> {
        let mut device = self.device.lock().unwrap();
        if device.refuses {
            return Err(PortError::UnsupportedParams);
        }
        device.line = LineParams {
            baud_rate: device.only_speed.unwrap_or(params.baud_rate),
            ..*params
        };
        Ok(())
    }

    fn line(&mut self) -> Result<LineParams> {
        Ok(self.device.lock().unwrap().line)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }

    fn pending_write(&mut self) -> Result<usize> {
        Ok(self.device.lock().unwrap().pending_write)
    }
}

fn target() -> PortId {
    PortId::Path("/dev/ttyUSB0".to_string())
}

fn config() -> SupervisorConfig {
    let mut config = SupervisorConfig::new(target());
    config.scan_interval = Duration::from_millis(20);
    config.lines_interval = Duration::from_millis(20);
    config
}

fn wait_for(mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// The port is opened at its path, and after a loss at that path again: a
/// device that comes back at another number is not followed.
#[test]
fn opens_when_device_appears_and_reopens_after_loss_at_the_same_path() {
    let device = Arc::new(Mutex::new(Device {
        present: false,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert_eq!(supervisor.status().state, PortState::Disconnected);

    device.lock().unwrap().present = true;
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    device.lock().unwrap().incoming.extend_from_slice(b"hello");
    let mut buffer = Vec::new();
    assert!(wait_for(|| {
        supervisor.read_into(&mut buffer);
        buffer == b"hello"
    }));

    {
        let mut guard = device.lock().unwrap();
        guard.present = false;
        guard.fail_next_read = true;
    }
    assert!(wait_for(
        || supervisor.status().state == PortState::Disconnected
    ));

    {
        let mut guard = device.lock().unwrap();
        guard.present = true;
        guard.path = "/dev/ttyUSB1".to_string();
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_ne!(supervisor.status().state, PortState::Connected);

    device.lock().unwrap().path = "/dev/ttyUSB0".to_string();
    assert!(wait_for(|| {
        supervisor.status().path.as_deref() == Some("/dev/ttyUSB0")
            && supervisor.status().state == PortState::Connected
    }));
}

/// A path with nothing at it is waited out in silence; a refusal is said once,
/// however many tries meet it.
#[test]
fn a_refused_open_is_said_once_and_a_missing_port_not_at_all() {
    let device = Arc::new(Mutex::new(Device {
        present: false,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    std::thread::sleep(Duration::from_millis(100));
    assert!(
        supervisor.try_event().is_none(),
        "a missing port says nothing"
    );

    {
        let mut guard = device.lock().unwrap();
        guard.present = true;
        guard.busy = true;
    }
    assert!(wait_for(|| matches!(
        supervisor.try_event(),
        Some(PortEvent::Failed {
            error: PortError::Busy { .. }
        })
    )));
    std::thread::sleep(Duration::from_millis(100));
    assert!(supervisor.try_event().is_none(), "the refusal is said once");

    device.lock().unwrap().busy = false;
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
}

/// A line held from here is held again on the next open.
///
/// The driver of this fake raises `RTS` when the port opens, the way a real one
/// does. A hold that lasted as long as the connection would leave the line
/// standing up after a device was unplugged and came back, which is the moment
/// somebody holding a board in reset would notice it least.
#[test]
fn a_forced_hold_is_put_back_on_the_line_after_a_reconnect() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    assert!(device.lock().unwrap().rts, "opening raises the line");

    supervisor
        .set_rts(LineHold::Down)
        .expect("command accepted");
    assert!(wait_for(|| !device.lock().unwrap().rts));

    {
        let mut guard = device.lock().unwrap();
        guard.present = false;
        guard.fail_next_read = true;
    }
    assert!(wait_for(
        || supervisor.status().state == PortState::Disconnected
    ));
    device.lock().unwrap().present = true;
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    assert!(
        wait_for(|| !device.lock().unwrap().rts),
        "the hold outlives the connection it was asked for"
    );
}

#[test]
fn the_status_carries_what_is_still_waiting_for_the_line() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        pending_write: 4096,
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(|| supervisor.status().pending_output == 4096));

    device.lock().unwrap().pending_write = 0;
    assert!(wait_for(|| supervisor.status().pending_output == 0));
}

/// A buffer made smaller while a read is under way loses nothing: what the
/// read brought and the buffer no longer holds waits in the worker, and goes
/// in as the window takes what is there.
#[test]
fn a_buffer_made_smaller_during_a_read_loses_nothing() {
    let payload: Vec<u8> = (0..=255_u8).cycle().take(64).collect();
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        incoming: payload.clone(),
        read_stall: Duration::from_millis(300),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");
    assert!(wait_for(|| device.lock().unwrap().opens == 1), "opened");
    std::thread::sleep(Duration::from_millis(100));
    supervisor.set_read_buffer(16);

    let mut came = Vec::new();
    let mut spare = Vec::new();
    wait_for(|| {
        supervisor.read_into(&mut spare);
        came.extend_from_slice(&spare);
        came.len() >= payload.len()
    });
    assert_eq!(came, payload, "every byte, in order");
}

#[test]
fn a_driver_that_takes_a_little_at_a_time_loses_nothing() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        write_chunk: 8,
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    let payload: Vec<u8> = (0..=255_u8).cycle().take(1024).collect();
    supervisor.write(&payload);

    assert!(
        wait_for(|| device.lock().unwrap().written.len() == payload.len()),
        "every byte arrives, eight at a time"
    );
    assert_eq!(
        device.lock().unwrap().written,
        payload,
        "and in the order they were written"
    );
}

#[test]
fn writes_reach_the_device_and_events_are_reported() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    supervisor.write(b"at\r");
    assert!(wait_for(|| device.lock().unwrap().written == b"at\r"));

    supervisor
        .set_rts(LineHold::Down)
        .expect("command accepted");
    assert!(wait_for(|| !device.lock().unwrap().rts));
    assert!(wait_for(|| supervisor.status().lines.cts));

    let mut opened = false;
    while let Some(event) = supervisor.try_event() {
        if matches!(event, PortEvent::Opened { .. }) {
            opened = true;
        }
    }
    assert!(opened);
}

/// A break asked for is put back on a port the worker opened again, the way a
/// hold on a modem line is: the break was asked of the device and not of the
/// handle that happened to be open.
#[test]
fn a_held_break_is_put_back_on_the_line_after_a_reconnect() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    assert!(
        !device.lock().unwrap().held_break,
        "a port opens with the line free"
    );

    supervisor.set_break(true).expect("command accepted");
    assert!(wait_for(|| device.lock().unwrap().held_break));
    assert!(supervisor.status().held_break);

    {
        let mut guard = device.lock().unwrap();
        guard.present = false;
        guard.fail_next_read = true;
        guard.held_break = false;
    }
    assert!(wait_for(
        || supervisor.status().state == PortState::Disconnected
    ));
    device.lock().unwrap().present = true;
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    assert!(
        wait_for(|| device.lock().unwrap().held_break),
        "the break outlives the connection it was asked for"
    );
}

/// The queue of the driver is reported apart from what is waiting for the line.
///
/// The two are not one answer: what waits for the line is everything on this
/// side of it, the buffer of this program and the queue of the driver together,
/// which says whether a transfer is over; the queue itself says where the bytes
/// are standing.
#[test]
fn the_status_carries_the_queue_of_the_driver_on_its_own() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        pending_write: 7,
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    assert!(wait_for(|| supervisor.status().output_queue == 7));
    assert_eq!(
        supervisor.status().input_queue,
        0,
        "nothing was said by the device"
    );

    // A port that is gone carries no queue: the numbers are of an open handle.
    {
        let mut guard = device.lock().unwrap();
        guard.present = false;
        guard.fail_next_read = true;
    }
    assert!(wait_for(
        || supervisor.status().state == PortState::Disconnected
    ));
    assert_eq!(supervisor.status().output_queue, 0);
}

/// One poll of the lines is one sample, whether the lines moved or not.
///
/// The picture drawn from the history is a track over time, and a track
/// carrying a sample only where something changed has no time on its axis at
/// all: a line that stood still for a minute would take the same width as one
/// that stood still for a second.
#[test]
fn a_poll_that_changed_nothing_still_leaves_a_sample() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    // The fake device raises CTS once, when it is opened, and never moves a
    // line again — so it emits one `PortEvent::Lines` and no more. Several
    // samples carrying that level is the whole claim: they were taken by the
    // clock and not by a change.
    let mut standing = 0;
    let mut samples = Vec::new();
    assert!(wait_for(|| {
        supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
        standing = samples
            .iter()
            .filter(|sample| sample.has(Signal::Cts))
            .count();
        standing >= 3
    }));

    assert!(
        standing >= 3,
        "a poll that moved nothing still left a sample"
    );
}

/// A sample says that a byte crossed since the poll before it, and says it
/// once.
///
/// The flag is cleared when the sample is taken, so one byte marks the sample
/// it crossed in and leaves every later one alone — otherwise a line that said
/// one word would read as a line that never stopped talking.
#[test]
fn a_byte_that_crossed_marks_the_sample_it_crossed_in_and_no_later_one() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    supervisor.write(b"a word");

    let mut samples = Vec::new();
    assert!(
        wait_for(|| {
            supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
            samples.iter().any(|sample| sample.has(Signal::Sent))
        }),
        "the byte that went out marks a sample"
    );

    let marked = samples
        .iter()
        .filter(|sample| sample.has(Signal::Sent))
        .count();
    assert_eq!(marked, 1, "and only the one it crossed in");

    assert!(wait_for(|| {
        supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
        matches!(samples.last(), Some(last) if !last.has(Signal::Sent))
    }));
}

/// A device that went away is samples of nothing and not a gap in the track.
///
/// The history outlives the connection on purpose: the stretch just before a
/// device stopped answering is the one somebody opens this history to look at,
/// and a history cleared on the next open would wipe it. The time the device
/// was away has to be visible as itself, so the samples of it are taken too and
/// every signal in them is down.
#[test]
fn a_device_that_went_away_is_sampled_as_nothing() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    let mut samples = Vec::new();
    assert!(wait_for(|| {
        supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
        samples.iter().any(|sample| sample.has(Signal::Cts))
    }));
    let before = samples.len();

    {
        let mut guard = device.lock().unwrap();
        guard.present = false;
        guard.fail_next_read = true;
    }
    assert!(wait_for(
        || supervisor.status().state == PortState::Disconnected
    ));

    assert!(
        wait_for(|| {
            supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
            matches!(samples.last(), Some(last) if !last.has(Signal::Cts))
        }),
        "a port that is gone is sampled as every signal down"
    );

    supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
    assert!(
        samples.len() > before && samples.iter().any(|sample| sample.has(Signal::Cts)),
        "and what the lines did before it went is still there"
    );
}

/// A held port is not read, and what the device said waits in it until the hold
/// is let go.
///
/// This is the whole of what the switch does. Nothing here throws a byte away:
/// the bytes gather on the far side of the driver, which is what makes a line
/// with flow control tell the device to wait — and a line without one lose what
/// the driver cannot hold.
#[test]
fn a_held_port_is_not_read_until_the_hold_is_let_go() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));

    supervisor.set_read_hold(true).expect("command accepted");
    let mut samples = Vec::new();
    assert!(
        wait_for(|| {
            supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
            matches!(samples.last(), Some(last) if last.has(Signal::Held))
        }),
        "the hold reaches the worker and its samples say so"
    );

    device
        .lock()
        .unwrap()
        .incoming
        .extend_from_slice(b"said while nobody listened");

    let mut spare = Vec::new();
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(20));
        supervisor.read_into(&mut spare);
        assert!(spare.is_empty(), "a held port hands nothing over");
    }
    assert_eq!(
        device.lock().unwrap().incoming.len(),
        b"said while nobody listened".len(),
        "and what was said is still where it was said"
    );

    supervisor.set_read_hold(false).expect("command accepted");
    assert!(
        wait_for(|| {
            supervisor.read_into(&mut spare);
            !spare.is_empty()
        }),
        "letting go reads what had gathered"
    );
    assert_eq!(&spare, b"said while nobody listened");
}

/// A ring that came and went between two polls is still in the history.
///
/// The level is read at one end of the step and says nothing about the middle of
/// it, so a pulse there would fall between two samples. The counters of the
/// driver are what catch it: the count moved, therefore the line stood, and the
/// sample of that step says so.
#[test]
fn a_ring_between_two_polls_is_not_lost() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    let mut samples = Vec::new();
    assert!(wait_for(|| {
        supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
        samples.len() >= 2
    }));
    assert!(
        !samples.iter().any(|sample| sample.has(Signal::Ring)),
        "the fake device never raises the line itself"
    );

    // Two changes and back to rest: the line went up and came down again, which
    // is what a ring looks like and what no level read at a poll can see.
    device.lock().unwrap().rings += 2;

    assert!(
        wait_for(|| {
            supervisor.history(serial_driver::LINE_HISTORY_SAMPLES, &mut samples);
            samples.iter().any(|sample| sample.has(Signal::Ring))
        }),
        "the counters put the pulse in the sample of the step it happened in"
    );

    let marked = samples
        .iter()
        .filter(|sample| sample.has(Signal::Ring))
        .count();
    assert_eq!(marked, 1, "and in that one step only");
}

/// Giving up on what is going out empties all three places it can be.
///
/// The buffer this side pushes into, the one the worker holds what the driver
/// would not take, and the queue of the driver itself. A caller that cleared only
/// its own would watch the rest of it go out anyway, which is the whole of what
/// this is for: a paste nobody meant to make, on a line too slow to carry it.
#[test]
fn giving_up_on_the_writing_leaves_nothing_of_it() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        // A driver that takes a byte at a time, so the worker keeps the rest and
        // all three places hold something at once.
        write_chunk: 1,
        pending_write: 64,
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    supervisor.write(&[b'x'; 4096]);
    assert!(
        wait_for(|| supervisor.status().pending_output > 0),
        "something is on its way"
    );

    supervisor.discard_output().expect("command accepted");

    assert!(
        wait_for(|| supervisor.status().pending_output == 0),
        "and after giving up, nothing is"
    );
    let written = device.lock().unwrap().written.len();
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(
        device.lock().unwrap().written.len(),
        written,
        "nothing more reaches the device after the queue was cleared"
    );
}

/// A port being written to is closed with nothing left in the driver, so the
/// close does not wait for a slow line to drain it.
#[test]
fn a_dropped_supervisor_throws_away_what_the_driver_holds() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        write_chunk: 1,
        pending_write: 64,
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    supervisor.write(&[b'x'; 4096]);
    assert!(wait_for(|| supervisor.status().pending_output > 0));

    let started = Instant::now();
    drop(supervisor);

    assert!(started.elapsed() < STOP_LIMIT, "the drop waits for nothing");
    assert_eq!(
        device.lock().unwrap().pending_write,
        0,
        "the driver was emptied before the close"
    );
}

/// A worker stuck in the driver is left behind: the drop returns at its limit.
#[test]
fn a_dropped_supervisor_does_not_wait_for_a_stuck_worker() {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    device.lock().unwrap().read_stall = Duration::from_secs(5);
    std::thread::sleep(Duration::from_millis(50));

    let started = Instant::now();
    drop(supervisor);

    assert!(started.elapsed() < STOP_LIMIT + Duration::from_millis(100));
}

/// A device that is there, on the default path, with a worker on it.
fn running(device: Device) -> (PortSupervisor, Arc<Mutex<Device>>) {
    let device = Arc::new(Mutex::new(Device {
        present: true,
        path: "/dev/ttyUSB0".to_string(),
        ..device
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    (supervisor, device)
}

fn at(baud_rate: u32) -> LineParams {
    LineParams {
        baud_rate,
        ..LineParams::default()
    }
}

/// What a caller is answered is the line read back from the driver, and the
/// status has it at once: a speed the driver rounds comes back rounded.
#[test]
fn an_applied_line_is_answered_as_the_driver_has_it() {
    let (supervisor, _device) = running(Device {
        only_speed: Some(230_400),
        ..Device::default()
    });

    let line = supervisor
        .apply_params(at(250_000))
        .expect("the driver takes it");
    assert_eq!(line.baud_rate, 230_400);
    assert_eq!(supervisor.status().params.baud_rate, 230_400);
}

/// Each answer starts from the one before it: lines applied one after
/// another end on the last one, never on the line they began from.
#[test]
fn lines_applied_in_a_row_end_on_the_last() {
    let (supervisor, device) = running(Device::default());

    for baud_rate in [9600, 19_200, 57_600] {
        assert_eq!(
            supervisor
                .apply_params(at(baud_rate))
                .expect("taken")
                .baud_rate,
            baud_rate
        );
        assert_eq!(supervisor.status().params.baud_rate, baud_rate);
    }
    assert_eq!(device.lock().unwrap().line.baud_rate, 57_600);
}

/// A port that is not open answers that it is not, and the line asked for is
/// not kept: the port opens with the line it had.
#[test]
fn a_closed_port_refuses_an_applied_line_and_keeps_nothing() {
    let device = Arc::new(Mutex::new(Device {
        path: "/dev/ttyUSB0".to_string(),
        ..Device::default()
    }));
    let supervisor = PortSupervisor::spawn(
        config(),
        Box::new(FakeBackend {
            device: device.clone(),
        }),
        None,
    )
    .expect("worker starts");

    assert!(matches!(
        supervisor.apply_params(at(9600)),
        Err(PortError::Disconnected)
    ));
    device.lock().unwrap().present = true;
    assert!(wait_for(
        || supervisor.status().state == PortState::Connected
    ));
    assert_eq!(supervisor.status().params.baud_rate, 115_200);
    assert_eq!(device.lock().unwrap().line.baud_rate, 115_200);
}

/// A line the driver refuses is an error to the caller and one event, not
/// one an attempt; the port stays open and is not opened again.
#[test]
fn a_refused_line_leaves_the_port_open_and_is_said_once() {
    let (supervisor, device) = running(Device::default());
    while supervisor.try_event().is_some() {}
    device.lock().unwrap().refuses = true;

    for _ in 0..3 {
        assert!(matches!(
            supervisor.apply_params(at(9600)),
            Err(PortError::UnsupportedParams)
        ));
    }
    let said = std::iter::from_fn(|| supervisor.try_event())
        .filter(|event| matches!(event, PortEvent::Failed { .. }))
        .count();
    assert_eq!(said, 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(supervisor.status().state, PortState::Connected);
    assert_eq!(device.lock().unwrap().opens, 1);
    assert_eq!(supervisor.status().params.baud_rate, 115_200);
}

/// A line another program set is seen with the modem lines, taken into the
/// status and said.
#[test]
fn a_line_changed_from_outside_is_seen() {
    let (supervisor, device) = running(Device::default());
    device.lock().unwrap().line.baud_rate = 4800;

    assert!(wait_for(|| matches!(
        supervisor.try_event(),
        Some(PortEvent::LineChanged { params }) if params.baud_rate == 4800
    )));
    assert_eq!(supervisor.status().params.baud_rate, 4800);
}

/// A line driven and waited for is in the status when the call returns.
#[test]
fn a_driven_line_is_in_the_status_when_the_call_returns() {
    let (supervisor, _device) = running(Device::default());

    let lines = supervisor
        .apply_rts(LineHold::Down)
        .expect("the line is driven");
    assert_eq!(lines.rts, Some(false));
    assert_eq!(supervisor.status().lines.rts, Some(false));
    let lines = supervisor.apply_rts(LineHold::Up).expect("driven again");
    assert_eq!(supervisor.status().lines.rts, Some(true));
    assert_eq!(lines.rts, Some(true));
}

/// A forced line handed back to the driver goes back to the level the driver
/// gave it on open, and `Auto` on a line nobody forced writes nothing.
#[test]
fn a_line_handed_back_gets_the_level_of_the_open() {
    let (supervisor, device) = running(Device::default());
    assert!(device.lock().unwrap().rts, "the driver raised the line");

    supervisor.apply_rts(LineHold::Down).expect("held down");
    assert!(!device.lock().unwrap().rts);

    let lines = supervisor.apply_rts(LineHold::Auto).expect("handed back");
    assert_eq!(lines.rts, Some(true), "up again, as the open left it");

    device.lock().unwrap().rts = false;
    supervisor.apply_rts(LineHold::Auto).expect("asked again");
    assert!(
        !device.lock().unwrap().rts,
        "the driver's line is not touched"
    );
}
