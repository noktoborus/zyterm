# Tokio for asynchronous I/O

**Deferred.** The implementation is complete. All open checks have low priority.

The GUI and CLI start one Tokio worker on demand. Lua, the screen and
the device drivers keep their threads. See [script I/O](tokio/script-io.md)
for the cost of the worker and the effect on idle scripts.

## Boundaries

| Owner | Work |
| --- | --- |
| Window | Start and stop a source. Read status without waiting. |
| Screen | Keep the terminal, tmux and the current wake mechanism. |
| Line | Keep the single owner, counters, journal and script handover. |
| Tokio | Drive script sockets, pipes, process exit, timers and cancellation. |
| Existing workers | Keep serial drivers, blocking PTY calls, Lua and blocking host calls on their threads. |

Use the existing `Wire` in `src/screen/wire.rs` and `Line` in `src/line.rs`.
Keep two `ByteSwap` buffers per source. Only control events go through channels.

## Order of work

### 1. Measure the current paths

[Linux session baseline](tokio/baseline.md) · [Replay](tokio/replay.md)

The probe covers the session through the screen snapshot and window
cleanup. Direct idle wake counts remain open. Linux here exposes only
a proxy through voluntary switches.

- [x] Record thread count, CPU time, peak memory, throughput and
  key-to-echo latency, including the median and the 99th percentile.
- [ ] **Low priority.** Measure idle wakeups directly on Linux.
- [x] Run an idle console, a flood, a slow line and a script that takes
  the line. Record the build, buffer sizes and workload for repeat runs.
- [x] Time disconnect and window close with a full input buffer and a
  stalled writer. Keep the window exit bound in `src/exit.rs`.

### 2. Check async I/O

- [x] Run a client against a local test server in the development
  container. See [the loopback test](tokio/loopback.md).

### 3. Let async tasks wait on ByteSwap

- [x] Recheck the size after a blocking wake. Test a larger limit and
  removal of the limit while the buffer is full (`5a34819`).
- [x] Add optional Tokio waits for data and space. Keep the blocking API.
  Test with and without the feature (`63b60f2`).
- [x] Test wake order, cancellation, both kinds of take, clear, resize,
  shutdown and a full receive buffer with output pending (`63b60f2`).
- [x] Check a chunk split across reads and a smaller limit during a read
  at the buffer boundary (`63b60f2`).
- [x] Limit socket reads to free space. Leave the tail in the socket.
  Keep writes and cancellation live while the input buffer is full.
- [x] Compare [ByteSwap and Tokio streams](tokio/buffers.md).

### 4. Exercise a shared runtime

- [x] Test a lazy current-thread runtime at `9b2a2a1`.
  Race two first requests. Keep the runtime off the window thread.
- [x] Use `Wire` and `Line`. Stall one peer while another exchanges bytes.
  Test a script lease, EOF, pending writes, source replacement, cancellation,
  session shutdown and task counts. See [scope and limits](tokio/loopback.md).
- [x] Document the test boundary in the architecture and data path.

### 5. Decide how far to migrate

- [x] Repeat the [Linux measurements](tokio/loopback.md) on the same host.
  Keep blocking host and device calls off the shared thread.
- [ ] **Low priority.** Measure build time, binary size, throughput, CPU time,
  memory, wakeups, key latency and shutdown under pressure on native Windows.
- [x] Count Linux descriptors after each of 20 runtime shutdowns.
- [x] Measure [Windows handles under Wine](tokio/wine-handles.md) for
  runtime shutdown, sessions, script sockets and child processes.
- [ ] **Low priority.** Repeat the handle check on native Windows.

### 6. Share the worker in production

The shared worker landed in `f60aad5`. The console transfer fix in
`4115b57` sends EOF so the receiver can drain its input.

- [x] Use the same lazy runtime for the session test, script sockets,
  child pipes, exit status, background jobs and timers. Keep ByteSwap.
- [x] Remove socket registration per wait, periodic CLI checks and
  timed reads of the line. Wake on input, close or cancellation.
- [x] Test exit with unread output, blocked input, repeated listener
  readiness, cancellation and transfer through a real PTY.
- [x] Compare [script I/O on Linux](tokio/script-io.md) after the cursor fix (`52a7805`).

The production worker lasts for the process lifetime. Each script closes
its own sockets and stops its child groups. The loopback transport remains
a session test. The next device migration needs a measured benefit and
the same byte, latency, cancellation and shutdown checks.

### Other plans

See [PTY and serial I/O](tokio-pty-serial.md) for open migration questions.

Keep the client probe, host checks, remote process lifetime and menu in
`container-exec.md`. A future client needs tests for actual connect
cancellation, partial writes across resize, late replies and disconnect.
Drain final output and report status once. Use typed errors and both
locales. Keep the exit bound and the cleanup in `process-shutdown.md`.
Keep Lua protocol decisions in `telnet-client.md` and `telnet-server.md`.
