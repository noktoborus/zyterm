# Tokio for asynchronous I/O

The session tests at `9b2a2a1` use a local TCP peer. Keep the application synchronous
until it has an async source. Keep the public interface of the screen
and the line synchronous. The production client and its menu are deferred
to `container-exec.md`.

## Boundaries

| Owner | Work |
| --- | --- |
| Window | Start and stop a source. Read status without waiting. |
| Screen | Keep the terminal, tmux and the current wake mechanism. |
| Line | Keep the single owner, counters, journal and script handover. |
| Tokio | Wait for network I/O, output to send, buffer space and cancellation. |
| Existing workers | Keep serial drivers, blocking PTY calls, process waits and Lua on their threads. |

Use the existing `Wire` in `src/screen/wire.rs` and `Line` in `src/line.rs`.
Keep two `ByteSwap` buffers per source. Only control events go through channels.

## Order of work

### 1. Measure the current paths

[Linux session baseline](tokio/baseline.md) · [Replay](tokio/replay.md)

The probe covers the session through the screen snapshot and window
cleanup. Direct idle wake counts remain open. Linux here exposes only
a proxy through voluntary switches.

- [ ] Record thread count, idle wakeups, CPU time, peak memory, throughput
  and key-to-echo latency. Include the median and the 99th percentile.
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

- [x] Start a single current-thread runtime lazily in the test binary.
  Race two first requests. Keep the runtime off the window thread.
- [x] Use `Wire` and `Line`. Stall one peer while another exchanges bytes.
  Test a script lease, EOF, pending writes, source replacement, cancellation,
  session shutdown and task counts. See [scope and limits](tokio/loopback.md).
- [x] Document the test boundary in the architecture and data path.

### 5. Decide how far to migrate

- [x] Repeat the [Linux measurements](tokio/loopback.md) on the same host.
  Keep the existing workers. No measurement supports moving a blocking
  call onto the shared thread.
- [ ] Repeat on native Windows. Record build time, binary size, throughput,
  CPU time, memory, wakeups, key latency and shutdown under pressure.
- [x] Count Linux descriptors after each of 20 runtime shutdowns.
- [ ] Repeat the handle check on native Windows.

### Deferred production work

Follow `container-exec.md` for the client probe, four host checks, remote
process lifetime and menu tests. Keep them separate from the loopback test.
When the first production source lands, start the worker on first use,
including discovery. Test actual connect cancellation, partial writes
across resize, late replies and disconnect. Drain final output and report
status once. Use typed errors and both locales. Keep the exit bound and
the cleanup in `process-shutdown.md`. Remove any unused runtime.

Keep Lua protocol decisions in `telnet-client.md` and `telnet-server.md`.
Move an existing worker only after its replacement passes the same byte,
latency, cancellation and shutdown tests. Remove the old path in that change.
