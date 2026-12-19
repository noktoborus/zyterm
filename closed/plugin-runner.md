# Rust source runner

- e954680 adds the Rust ABI module, manifest inspector, library loader,
  echo source, byte scenarios and echo timings. See docs/plugins.md on main.
- 746915a checks that a worker wake during open survives until the host waits.
- d2111d6 checks discard, close, reopen and stop with a pending write during HOLD.

The Linux suite passed. The Windows echo DLL cross-built and exported
zyt_source_v1. Running it on Windows remains open.

[Remaining work](../plugins.md)
