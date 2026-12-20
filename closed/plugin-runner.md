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

## Local console

- 0f6a2e2 wakes the caller on PTY write space and joins PTY workers on request.
- 3fa983d moves local profiles to the Rust console plugin. The first build linked the
  same source by default. Packaged builds loaded a separate library.
  Linux tests cover a failed spawn, resize during HOLD, partial reads,
  final output, exit code and child cleanup. The separate library passed
  the runner scenario and a window check with Bash, resize and exit.
  The Windows release job has a smoke test. Its result is still open.

## All sources

- e1f413f drops late commands after shell history is disabled.
- a59eb89 carries serial control replies and native errors.
- 3973c95 removes the linked console and direct drivers. Three Rust
  libraries serve console, serial, Docker and Podman. All three passed
  standalone scenarios on Linux. The window tests use egui_kittest with
  a shell, a Linux PTY and local socket replies from test engines.
  They check keyboard input, late discovery, resize during HOLD and
  a lost start reply. Real devices and engines remain open.

## General settings

- 4239839 resolves shared settings, type overrides and defaults. The window
  edits booleans, integers and strings without loading a library. Tests
  check reset, typing, YAML round trips, bounds and discovery arguments.
- 41e2a3b adds ordered lists, map entries and device checkboxes. Saved
  targets remain removable when offline.

## Static profiles

- 23d35b5 opens static forms on fixed and discovered targets. The host
  recalls answers by plugin, type, target and profile. A cancelled draft
  leaves the line and saved answers alone. The window test reads back
  two profiles after editing one. The masked PIN stays out of settings.

## Live forms and host dependencies

- 2015bff checks ordered events, request IDs and reply bodies across wakes.
- 68d5abb prepares a target, shows live choices and opens it on the same
  worker. A window test cancels, retries and confirms the selected service.
- de90c52 keeps serial and PTY drivers out of the host build. Settings and
  controls use the shared line model.
