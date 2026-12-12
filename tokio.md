# Tokio for asynchronous I/O

Proposal. Add Tokio with the first source that needs it. Keep the public
interface of the screen and the line synchronous. The first source is
container exec. See `container-exec.md` for its scope and menu checks.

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

### 2. Check the first async client

- [ ] In the development container, build the client and run automated
  tests with a local test server. Keep the suite independent of engine
  sockets and running containers.

- [ ] Use the client probe in `container-exec.md` before connecting the
  source to the window. Keep the four host checks separate from the
  automated suite. Record any untested platform as pending.

### 3. Let async tasks wait on ByteSwap

- [ ] First fix `wait_for_room` in a separate change. After a wake, check
  the current limit. Test increasing the limit and removing it while a
  producer waits on a full buffer.
- [ ] Add an optional `tokio` feature to `zyt-bytes`. Keep the existing
  mutex, vector swap, condition variables and blocking API. Check the
  crate with the feature both off and on.
- [ ] Add async waits for outgoing data and incoming space. Use separate
  `Notify` values. Register before checking the condition and check it
  again on wake. Never hold the buffer lock across an await.
- [ ] Wake the right side on push, take, clear, resize and shutdown. Test
  a wake before a wait, repeated wakes, cancellation and both directions
  across the sync and async boundary. Avoid duplicate wakeups on idle paths.
- [ ] Limit reads to free space. If the limit shrinks during a read, keep
  the bytes already read. Account for any unread part of a client chunk.
  A full receive buffer must still allow writes and cancellation.

### 4. Start the runtime and connect one source

- [ ] Let the binary own one lazy runtime per process. Start with one
  worker running a current-thread runtime. Drive it for its full lifetime.
  Start it on the first container request, including discovery.
- [ ] Test two simultaneous requests at first use. Check that they share
  one runtime. Stall one connection and verify that the other can still
  read, write and stop. Keep blocking calls off the runtime thread.
- [ ] Put transport code behind `Wire`. Use the source notification to
  wake the current line owner. Keep errors typed and user text in both
  locales. Keep the runtime out of the window event loop.
- [ ] Give each connection its own cancellation signal. Cancel a pending
  connection or read on disconnect. Keep the offset of a partial write
  across resize and other events. Never replay a prefix or send pending
  bytes to a replacement source.
- [ ] On normal exit, drain the last output and report status once. On
  disconnect, stop local tasks and release the stream. Check what happens
  to the remote exec separately. Closing a stream does not guarantee
  the remote process has exited. Never stop the whole container.
- [ ] Test rapid source changes, stale replies, pending writes, script
  handover and window close. Check that tasks and handles return to the
  idle count. Keep the existing process cleanup in `process-shutdown.md`.
- [ ] Integrate the menu after the connection works through `Wire`.
  Run the window checks in `container-exec.md`. Update the thread table
  in `ARCHITECTURE.md` and the data path in `docs/data-path.md` with the code.

### 5. Decide how far to migrate

- [ ] Repeat step 1 on Linux and Windows. Compare the same workloads on
  the same host. Record build time and binary size as well. Keep the
  synchronous path if async adds cost without a measured benefit.
- [ ] Consider Bluetooth and network I/O separately. Keep the Lua protocol
  decisions in `telnet-client.md` and `telnet-server.md`. A Tokio source
  does not require the async Lua API deferred in `threads.md`.
- [ ] Move an existing worker only after its replacement passes the same
  byte, latency, cancellation and shutdown tests. Remove the old path in
  that change. If the first client is dropped, remove unused runtime code.
