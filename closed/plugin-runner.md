# Rust source runner

- e954680 adds the Rust ABI module, manifest inspector, library loader,
  echo source, byte scenarios and echo timings. See docs/plugins.md on main.
- 746915a checks that a worker wake during open survives until the host waits.
- d2111d6 checks discard, close, reopen and stop with a pending write during HOLD.

The Linux suite passed. The Windows echo DLL cross-built and exported
zyt_source_v1. Running it on Windows remains open.

[Remaining work](../plugins.md)

## Fixed sources in the window

- 7343640 adds X11 input and capture tools for the window check.
- baef719 lists enabled types from manifests. The terminal switches to
  the new Wire after open succeeds. The test covers a missing library,
  HOLD, partial reads, script handover, counters and reopen.
  An X11 run also checked keyboard input and repaint on Linux.

## Discovery in the window

- 2c0272d runs discovery on the source worker. The menu keeps the selected
  ID when targets change order. Closing the menu cancels pending scans.
  The Linux test checks a late reply during a new scan with a live session.
  An X11 run checked selection and terminal input with the Rust test source.
