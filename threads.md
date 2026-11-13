# Threads

Moved out of the order of work on 2026-10-22, by the user's word.

- The disk and the dialogs of files in the background: saving the settings
  and the dialogs of files still run on the thread of the window.
- The guard: one thread watches the others by their counts of beats and says
  when one stands for 2 s; it mends nothing. The window counts in `logic` and
  `ui`, the port each turn of its worker, the screen each turn. No count for
  a script while its calls do not turn, nor for a pty.
- The async API of scripts: an executor in the thread of a script and every
  call of `zyt` async. Not needed while `zyt.wait` and Force do the work.
- Slices and a pool for the screen. Measured on 2026-10-22, release build,
  100 000 lines of 200 columns: a search that finds nothing 457 ms, a resize
  60 to 74 ms, a sixel of 1600 × 1200 16 ms. They wait for a case.
- A hung port: the session leaves a worker stuck in the driver and opens the
  port in a new one (`PortSupervisor::spawn_shared`); it needs the guard.
- To check: `close()` after `tcflush(TCOFLUSH)` on a USB adapter; `kill` of
  the group of a ConPTY program and the job object of a script on Windows;
  the cost of a snapshot of a large window.
