# Test Tokio for serial ports on Linux

Decide whether the [shared Tokio worker](tokio.md) can reduce the time
from queuing a write to its first byte on a quiet port. The current worker
can be inside a read with a 20 ms timeout. Measure the actual delay.
Keep ByteSwap and the public port API. Leave Windows and PTY unchanged.

## Measure the current worker

- [ ] Use a repeatable PTY pair first, then a physical serial loopback.
  Record the adapter, driver, baud rate, flow control and buffer limits.
- [ ] Test idle, single keys at random intervals, sustained traffic in both
  directions, a stalled peer and several ports. Time command handling,
  first write, peer receipt, echo, disconnect and shutdown separately.
- [ ] Record median and p99 latency, throughput, CPU time, wakeups,
  thread count, memory and code size. Label any wakeup proxy.

## Test a replacement

- [ ] Pass a runtime handle from the application. Use AsyncFd with the
  nonblocking Linux descriptor. Keep blocking driver calls off the worker.
- [ ] Use select! for input, queued output, writable readiness, commands,
  modem line timers and cancellation. Wait for writes only with data pending.
- [ ] Limit reads to free ByteSwap space. Preserve partial writes. Keep
  commands, output and shutdown live when the input buffer is full.
- [ ] Check byte order and loss, hold and resume, flow control, modem
  signals, parameter changes, unplug, reconnect and descriptor cleanup.
  Stall one port while another port and a script socket exchange data.

## Decide

- [ ] Repeat the same release workloads on the same host and hardware.
  Save the baseline and comparison as separate studies in `tokio-serial/`.
- [ ] Replace the Linux worker only if latency or idle cost improves
  beyond run-to-run variation without regressions in throughput, data
  integrity, shutdown or other users of the runtime. Compare code size.
  Remove the old Linux path in that change. Otherwise discard the prototype.
- [ ] Revisit PTY separately only if many concurrent consoles show a
  measurable cost. Use the [console baseline](tokio/baseline.md).
