# Should PTY and serial I/O move to Tokio?

Decide separately for PTY and serial ports on Linux and Windows.
Keep ByteSwap. The [shared runtime](tokio.md) already drives script I/O.
The scope, priority and choice of API remain open for each path.

## PTY

- [ ] What do the reader and writer threads cost for one console and
  for many consoles? Where does key-to-echo latency rise under load?
  See the [Linux console baseline](tokio/baseline.md).
- [ ] Can the Unix PTY master work with AsyncFd while portable-pty
  still handles resize, process lifetime and terminal settings?
- [ ] Which ConPTY operations can run asynchronously? Which need a
  dedicated thread, including child exit and console close?
- [ ] How should a session handle child exit, EOF and final output
  arriving in different orders? What must happen on forced close?

## Serial ports

- [ ] How much does the 20 ms read timeout delay writes and control
  commands on a quiet port? How much delay comes from the driver,
  USB adapter or wire?
- [ ] Can Linux use AsyncFd for reads and writes? Which driver calls
  can block when flow control stops output or the device disappears?
- [ ] Can Windows use overlapped I/O with the current port handle?
  How would cancellation and unplug affect pending operations?
- [ ] Which events can replace timed checks for modem signals and
  output drain? Who owns parameter changes, reconnect and port state?

## Shared decisions

- [ ] How would each driver access the runtime without coupling the
  device crates to the script crate? Would a device still need a worker?
- [ ] How can a full ByteSwap pause reads while writes, resize, commands
  and cancellation continue? Who retains a partial write?
- [ ] How can one busy or stalled device avoid delaying other devices,
  script sockets and timers on the shared worker?
- [ ] What improvement in latency, idle CPU, wakeups, thread count or
  code size would justify a move? What limits must hold for throughput,
  memory, byte integrity, shutdown time and open handles?
- [ ] What evidence is missing for each platform? Which answers need
  a physical port or native Windows? Which path, if any, should move first?

Record each decision with its reasons. Keep separate studies in
`tokio-pty-serial/` and link them here.
