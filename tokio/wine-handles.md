# Windows handles under Wine

[Tokio plan](../tokio.md) · [Linux loopback](loopback.md) · [Script I/O](script-io.md)

## Scope

ZYTerm at `52a7805`, Rust 1.100.1, debug build for
`x86_64-pc-windows-gnu`, Wine 11.0 on x86-64 Linux. The probe ran in
temporary copies of the test binaries. It counted handles in the test
process. It did not count handles in other processes, Linux file
descriptors, heap allocations or GPU resources.

## Results

No case showed a continuing increase in process handles. Counts below
are taken after 150 ms except for the initial and final columns.
[Raw samples](wine-handles.csv) include the immediate counts and mark
the warmup as cycle 0.

| Case | Cycles | Initial | Warm | Range | Last | After 12 s idle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| runtime | 100 | 23 | 24 | 24 | 24 | 24 |
| scripts | 100 | 23 | 27 | 27 | 27 | 27 |
| child | 100 | 23 | 30 | 30–31 | 31 | 28 |
| session | 20 | 30 | 35 | 35 | 35 | 35 |
| shutdown | 20 | 30 | 31 | 31 | 31 | 31 |

The child case rose from 30 to 31 at cycle 18 and stayed at 31 through
cycle 100. It fell to 28 after idle. A separate 20-cycle run also ended
at 28 after idle. The counts alone do not identify the extra handles.
The initial and final counts differ even for a fresh runtime per cycle.
A fixed cost on first use or a one-time leak cannot be ruled out.
The native Windows check remains open.

## Counter check

Wine returned success and zero from `GetProcessHandleCount` before,
during and after opening 16 events. A separate count of entries for the
current PID from `NtQuerySystemInformation(SystemHandleInformation)`
gave 12, 28 and 12. Use the latter counter for this Wine build.

Each test also opens 16 handles to NUL, checks for a rise of exactly 16
and checks that closing them restores the count. The probe reads the
64-bit Wine layout of information class 16. The count is in the first
32 bits. Entries start at offset 8 with a stride of 24 bytes. Match
the first 16 bits of each entry to the process ID. Reject a PID above
65535 or a failed query. Do not assume this layout on another system.

## Method

Build the Windows tests with the [MinGW settings](loopback.md#windows).
Run each case in a fresh process with one test thread. Within a case
keep that process alive. Run one warmup, sample after each cycle and
again 150 ms later, then wait 12 s after the last sample and count again.
The first sample can include cleanup still running on another thread.
Compare the settled counts within each case.

- Runtime creates a one-worker Tokio runtime with I/O and timers enabled,
  exchanges four bytes over loopback, joins the peer and drops the runtime.
- Script reuses the process runtime. Each run of the script wait test
  binds a TCP listener, waits for a timer, line input, a connection and
  write readiness, then cancels a long wait and checks the outcome.
- Child uses ScriptRun and the same runtime across calls. Each run starts
  `cmd /C` through `zyt.proc.run`, writes hello to stdout and world to
  stderr, and checks both streams and a zero exit status.
- Session runs the session loopback test on the shared runtime. It covers
  a stalled peer, a script lease, source replacement, a 4 MiB transfer,
  cancellation and session close.
- Shutdown runs the same transport work with a new one-worker runtime
  each cycle. Drop it before counting. Only the shared case includes
  the two concurrent requests for the global runtime.

The original session test failed before sampling on Wine. The blocking
peer read returned WSAEWOULDBLOCK (10035). In the scratch copy, call
`peer.set_nonblocking(false)` after accepting the peer from the
nonblocking listener. Leave the Tokio endpoint unchanged.
