# Linux console before Tokio

[Plan](../tokio.md) · [Probe and replay](replay.md)

ZYTerm 1.9.5 at `f5648634488977ba6bbf9e52f2365ea1c2d64021`.
Linux 6.18.58.1-microsoft-standard-WSL2, x86-64, Intel i5-11400,
12 logical CPUs. Rust 1.100.1, locked release dependencies, opt-level 3,
fat LTO and one codegen unit. The raw PTY peer used Python 3.14.10.

The stock release build of zyterm and pty-throttle took 5 min 38 s.
The stripped zyterm binary was 26,532,640 bytes. Build cache state was
uncontrolled. Do not use this time for a cold build comparison.

The probe replaces the entry point in a scratch copy. It runs the real
Session, screen, Line and PTY workers. It skips the desktop, input events,
GPU, journals and background jobs. Compare with the same probe on the same
host. The process totals exclude the peer and the throttle.

## Results

Each pair gives the median and p99 (nearest rank for p99). Each workload
ran ten times, so p99 for a process metric is the largest sample. Each
key pair covers 2,000 keys across the ten runs. The two shutdown cases
each ran 100 times. The recorded series ran after builds and tests ended.

| Case | Threads | Wall ms | CPU ms | Peak RSS MiB |
| --- | --- | --- | --- | --- |
| Idle | 4 / 4 | 1000 / 1000 | 0.487 / 0.573 | 6.023 / 6.152 |
| Echo | 4 / 4 | 40.75 / 42.58 | 26.82 / 27.40 | 5.992 / 6.145 |
| Flood | 4 / 4 | 135.4 / 290.0 | 227.2 / 478.4 | 6.240 / 6.383 |
| Slow | 4 / 4 | 1168 / 1178 | 94.01 / 116.8 | 5.984 / 6.176 |
| Script | 5 / 5 | 47.49 / 55.97 | 22.63 / 29.10 | 7.020 / 7.141 |

| Case | Incoming bytes/s | Key to echo ms |
| --- | --- | --- |
| Idle | 0 / 0 | — |
| Echo | 19,630 / 20,070 | 0.189 / 0.425 |
| Flood | 114,700,000 / 117,100,000 | 0.639 / 1.816 |
| Slow | 685 / 688 | 5.826 / 6.149 |
| Script | 22,080,000 / 22,570,000 | — |

Idle voluntary switches per second were 13 / 13. Flood raised median
echo time by 3.4 times. Flood ends after 200 echoes, so a longer run
also processes more bytes. Compare rates as well as CPU time.

| Pressure case | Median ms | p99 ms | Maximum ms |
| --- | ---: | ---: | ---: |
| Disconnect | 0.222 | 0.517 | 0.669 |
| Window cleanup | 0.209 | 0.412 | 0.435 |

## Workloads

Use an 80 × 24 terminal. Set the PTY receive limit to 64 KiB. The reader
uses a 64 KiB block. The send queue has no limit. The writer starts with
8 KiB. Wait for the peer to print R. Allow 20 ms before sampling.

| Case | Work in one process |
| --- | --- |
| Idle | Wait one second with no traffic. |
| Echo | Send 200 single bytes, alternating X and Y. Wait for each reply. |
| Flood | Run echo while the peer writes 4,000-byte blocks. Each block overwrites row two 50 times. |
| Slow | Run echo through `pty-throttle --quiet -b 9600` with 8N1. |
| Script | Give the line to the Lua fixture `mirrors`. The peer sends 256 blocks of 4 KiB and checks each reply before sending more. |

Key latency runs from `Session::write` to the new character in cell (0, 0)
after `pump`. The peer sends cursor home and the character (four bytes).
The screen wakes the probe. No frame timer drives it. Idle has no keys.
The script owns the line, so the keyboard cannot send keys during its run.

## Sampling

Each run starts a fresh process. CPU time is the sum of changes in Linux
task runtime from `schedstat`. Peak RSS is process VmHWM since launch.
Throughput counts bytes received by Line over elapsed time. It includes
control bytes and excludes the initial R. Flood starts on the first key.
The script rate counts one direction. The peer also checks the same number
of bytes in the other direction.

The kernel exposes voluntary context switches per task but no wakeup
counter here. Use their sum over the idle second as an estimate of sleep
and wake cycles. It includes the probe sleep. It cannot identify the cause
of a wake or count hardware wakeups.

## Shutdown under pressure

The peer writes continuously and never reads. The Lua fixture `silent`
takes the line and reads once. Queue 1 MiB directly on the PTY, wait for
the receive buffer to report full, then queue another 1 MiB after 20 ms.
Check after 20 ms that over 500,000 bytes remain queued. The first block
can already be in the writer, outside the queue.

Time `Session::disconnect` to return. In a separate process, time
`Session::leave`, `exit::let_go`, dropping the session and `exit::settle`
together. Require settle to succeed under the existing 300 ms limit.
This measures session cleanup after the window closes. It does not time
the desktop closing the window or prove that every worker has exited.
