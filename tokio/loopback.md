# A shared Tokio worker on Linux

[Plan](../tokio.md) · [Buffer comparison](buffers.md) · [Console baseline](baseline.md)

## Decision at `9b2a2a1`

Keep the serial, PTY and script workers. Their calls can block. Running
one of those calls on the shared thread would stop the other connections.
This version used Tokio only in tests. [Script I/O](script-io.md) later
introduced a production worker and replaced the test runtime.

## Test

Run `cargo test --locked --bin zyterm tokio_tests` in the dev shell.
The test binds only to an ephemeral IPv4 loopback port. It needs no
external service. It passed 20 consecutive runs on Linux.

- Two threads request the worker at a barrier. Both tasks return the ID
  of the same runtime thread. The owner stops it and joins the thread.
- Each connection has its own task, abort handle, completion result and
  pair of buffers. The reader caps each read at the room available. TCP
  keeps the rest. The writer holds one write future across incoming data.
- Replace a pending open, then stall both directions of a connected peer.
  Check that a key still gets through with a full receive buffer. Leave a
  large write in progress and queue more output.
- Run a second connection through the session. Give the first four bytes
  to a script lease, echo them, then release the lease. Verify the last
  character on the screen after peer EOF and count all eight input bytes.
- Replace the old connection. Check that the replacement has no stale
  bytes. Send 4 MiB while receiving a reply and check the whole payload.
  Abort on detach. Drop a live session, check that the task count returns
  to the idle value and stop the worker within the window exit limit.

The pending open uses a future that never resolves. The script lease uses
the real Line API without a Lua interpreter. The test checks task results
and cancellation. It does not exercise a desktop menu. A successful write means the local socket accepted bytes.

## Descriptor check

In a temporary test, run the loopback test once to warm up. Count the
entries in `/proc/self/fd` with `std::fs::read_dir`. Run the same test
20 more times in the same process, checking the count after each return.
Filter the harness to that one test so other tests cannot open files
during the check. All 20 counts matched the warm count of six. This
includes the directory used for counting. Native Windows remains open.

## Console replay

Use [the same workloads and sampling rules](replay.md) at `63b60f2`.
The stock release binary measured 26,532,512 bytes. The release build
took 4 min 23 s with cached dependencies and a wrapper that also built
the probe. The build times have different cache states and include
different work. Do not compare them as a speedup.

Compare the same headless probe with the optional feature off and with a
live idle runtime. The second probe enables Tokio 1.54.2 with rt, net,
io-util and sync, and enables the tokio feature of zyt-bytes. At the start
of main, create a current-thread runtime with I/O enabled. Start one thread
that runs block_on on a oneshot receiver. In the close case, signal and
join it immediately after dropping the session. In both probes the PTY
still carries all traffic. The worker has no connected sockets.

The stripped probe grew from 4,405,264 to 4,479,680 bytes. The second
release probe took 76 seconds to build with cached dependencies.
Each cell gives median / p99. For ten processes, p99 is the maximum.
Echo times use 2,000 keys per case. Shutdown uses 100 runs per case.

| Probe | Work | Threads | CPU ms | Peak RSS MiB | Wall ms |
| --- | --- | ---: | --- | --- | --- |
| Off | Idle | 4 | 0.481 / 0.642 | 5.96 / 6.13 | 1000 / 1000 |
| On | Idle | 5 | 0.459 / 0.709 | 6.32 / 6.39 | 1000 / 1000 |
| Off | Echo | 4 | 26.99 / 38.46 | 6.04 / 6.17 | 42.40 / 60.22 |
| On | Echo | 5 | 26.30 / 27.04 | 6.28 / 6.38 | 40.70 / 41.58 |
| Off | Flood | 4 | 232.6 / 527.4 | 6.13 / 6.27 | 139.2 / 324.8 |
| On | Flood | 5 | 249.6 / 283.2 | 6.51 / 6.63 | 150.4 / 169.1 |
| Off | Slow | 4 | 94.83 / 107.9 | 6.01 / 6.18 | 1166 / 1168 |
| On | Slow | 5 | 93.19 / 96.75 | 6.31 / 6.45 | 1167 / 1170 |
| Off | Script | 5 | 23.20 / 26.98 | 6.98 / 7.04 | 48.34 / 55.13 |
| On | Script | 6 | 22.40 / 24.59 | 7.30 / 7.41 | 47.57 / 48.97 |

| Work | Off, bytes/s | On, bytes/s | Off, echo ms | On, echo ms |
| --- | --- | --- | --- | --- |
| Idle | 0 / 0 | 0 / 0 | — | — |
| Echo | 18870 / 19570 | 19660 / 20270 | 0.203 / 0.464 | 0.188 / 0.442 |
| Flood | 113.3M / 115.8M | 114.7M / 116.5M | 0.677 / 2.147 | 0.695 / 1.555 |
| Slow | 686 / 689 | 685 / 688 | 5.814 / 6.149 | 5.819 / 6.166 |
| Script | 21.70M / 22.62M | 22.04M / 22.56M | — | — |

| Pressure case | Off, ms | On, ms |
| --- | --- | --- |
| Disconnect | 0.209 / 0.306 | 0.205 / 0.324 |
| Window cleanup | 0.211 / 0.303 | 0.227 / 0.510 |

M means one million. The idle worker added one thread and about 0.36 MiB
of median peak RSS. Idle voluntary switches stayed at 13 / 13 per second.
Direct wake counts remain unavailable on this kernel. The two series ran
in sequence. Small timing differences do not establish a speedup.

## Windows

The test binary passed a cross check with MinGW. The shell sets CC to
the native compiler, so select the target tools for the Lua build.

```sh
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo check --locked --tests --bin zyterm --target x86_64-pc-windows-gnu
```

This checks types. Native measurements and a handle count remain open.
