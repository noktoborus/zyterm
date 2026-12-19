# In-process echo experiment

[Source plugins](../plugins.md)

The C echo library exports one function. A Rust host links it on Linux
and uses the two real ByteSwap buffers from ee0d583 without Tokio.
The Windows x64 DLL built and exported the symbol. It was not run.

## Checks

The Linux harness passed all byte values, partial TX, HOLD, full RX,
a smaller limit during a call, unlimited RX, a command with full RX,
close and reopen. It did not load a manifest or test worker races.

## Timing

Median nanoseconds per round trip on one Linux thread. Alternate order
for nine series after warmup. Push TX, swap it out, echo, push RX and
swap it out. The first pair compares Rust with a linked C library.
The second pair simulates a device read with memcpy. It compares copying
the result into RX with swapping a filled block into an empty RX.
Only the experiment added this last operation to ByteSwap.

| Bytes | Rust | C library | Read and copy | Read and swap |
| --- | ---: | ---: | ---: | ---: |
| 1 | 557 | 560 | 556 | 556 |
| 64 | 561 | 555 | 553 | 563 |
| 4096 | 611 | 626 | 656 | 628 |
| 65536 | 3233 | 3195 | 4815 | 3392 |

The call cost was small in this test. The swap saved about 30% of
the cycle for a 64 KiB read with empty RX. Repeat with a real PTY
and a partly full RX before extending the interface. Measure worker
wakeups, memory and device I/O separately. No application throughput
or Windows timing follows from these numbers.
