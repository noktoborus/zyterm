# Script I/O on Linux

[Plan](../tokio.md) · [Host and console baseline](baseline.md) · [Loopback test](loopback.md)

## Scope

Compare the CLI at `9b2a2a1` and `52a7805`. These are release
builds of `zyt-script` on the same x86-64 WSL2 host. The binary grew
from 2,592,064 to 3,001,448 bytes (+15.8%). These results apply to the CLI. Each process starts the worker on first use and keeps it
until exit. Lua stays on the script thread. Attaching a child adds one
thread because the host can block on terminal writes and diagnostics.

## Idle cost

Median of five fresh CLI processes per case. Count only threads of the
CLI, excluding child processes. Read `/proc/PID/task/TID/status` and
`schedstat` at 250 ms and 1000 ms. Sum voluntary context switches and
scheduled CPU time over all threads. Divide each delta by 0.75 seconds.
A zero means no change during that window. Voluntary switches are a
proxy. The kernel did not provide a direct wakeup count.

| Workload | Threads before | After | Switches/s before | After | CPU ms/s before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Eight sleeping children | 26 | 3 | 494.7 | 0 | 9.560 | 0 |
| One attached child | 8 | 4 | 176.0 | 0 | 3.801 | 0 |
| One idle TCP listener | 2 | 3 | 197.3 | 0 | 7.696 | 0 |

The first worker costs a thread even for one listener. More listeners
share it. In an intermediate debug build the eight-child case still had
98.7 voluntary switches/s. The CLI checked for script exit every 10 ms.
Waiting for the outcome or the next deadline removed that periodic check.
The output queue of a serial driver still has no drain event. Only an
explicit `zyt.line.wait_drained` checks that queue at intervals.

## Pipe throughput and completion

Use a fresh CLI process for each transfer. Start a child with
`zyt.proc.spawn{command="head",args={"-c",size,"/dev/zero"}}` where
`size` is the decimal byte count as a string. Call `p:read(65536,5000)`
for each 64 KiB. Check the length and the first and last byte of each
chunk. Require `p:wait(5000) == 0`. Use a 12 s outer limit. Divide the
total MiB by median wall time including startup and exit.

| Size | Before | After | Runs after warmup |
| --- | ---: | ---: | ---: |
| 16 MiB | 249.64 MiB/s | 1319.17 MiB/s | 20 per version, alternating order |
| 256 MiB | Hit the 12 s limit | 2496.82 MiB/s | 10 on the new version |

The larger comparison stopped when a baseline run timed out. The new
version then took 95.5 to 109.4 ms in ten independent trials. These
numbers include process waits and Lua string allocation. They do not
measure the raw capacity of a pipe, a PTY or a serial line.

At `f60aad5` the new reader still shifted the whole unread tail on each
partial read. It also exceeded 12 s on a 256 MiB trial. The final reader
returns a slice, moves a cursor and compacts only on refill. It skips
bytes already scanned for a newline during a read. A preliminary 16 MiB
debug comparison during compilation gave 67.31 and 60.02 MiB/s. Use the
release results above for the decision.

For short output, call `zyt.proc.run{line="printf hello; printf world >&2",
timeout=500}` and check for status 0 and both strings. All five baseline
runs returned nil status after the timeout (median 507.63 ms). All five
new runs passed (5.77 ms). EOF is independent of taking buffered bytes.
The regression test also passes 512 KiB through cat, times out a blocked
write and mixes fixed-size reads with a line read after exit.

## Replay

Build with `cargo build --locked --release -p zyt-script` in the project shell.
Put each case in a directory under the current directory. Use a
`Manifest.yaml` with `name: Probe`, `entry: init.lua` and `send:` on
separate lines. Put the case inside `return {send=function() ... end}`
in `init.lua`. Run each binary with
`--path . --no-default-paths run <directory> --line null`.

- Spawn eight `sleep 2` children with `zyt.proc.spawn` and keep the handles
  in a table. Call `zyt.time.sleep(1200)`.
- Spawn one `sleep 2`, keep its `attach_to_line{stderr="notice"}` handle
  and call the same sleep.
- Bind `zyt.net.listen{host="127.0.0.1",port=0}`. Check that
  `port:accept(1200)` returns nil with no clients.

## Checks

At `52a7805`, the Linux workspace passed 1193 tests. The optional
journal replay needs a user journal and stayed ignored. The Windows
GNU target passed cross checks for the binary and the script crate.
Native Windows timing, pipe behavior and handle counts remain untested.
The Linux thread counts do not predict how many blocking threads Tokio
will need on another platform.
