# Source plugins

Move every terminal source to a plugin, including serial ports and local
consoles. Use the same protocol for all future sources. Keep the terminal,
session controls, scripts, byte counters and journal in ZYTerm.

A plugin can provide several source types. Keep each type separate in
the source menu.

## Decision

Write all source plugins in Rust. Load them as native cdylib libraries in the ZYTerm process. Use shared
application memory for terminal bytes. Use direct calls for control.
Linux loads a .so file. Windows loads a .dll file.

The user accepts the risk on 2026-12-19. A plugin can read or corrupt
application memory, hang the window or crash all sessions in the process.
Load only trusted code. Settings and form rules describe expected
behavior. They cannot isolate a plugin from the host.

## Where to resume

All existing sources use [Rust plugins](closed/plugin-runner.md).
Check real engines, serial hardware and installed builds on both platforms.
Use egui_kittest for terminal UI tests.
Use the [early timing study](plugins/echo.md) as a baseline only.
See [profiles](profiles.md).

## Plugin packages and versions

- [ ] Give each plugin its own `plugins/<name>/Cargo.toml`. Build its
  Rust library as a `cdylib` in the same workspace. Move its dependencies
  and tests with it. Replace the root package's plugin example targets.
- [ ] Set the version in each plugin's own `[package]` section. Plugins
  can release independently of Zyterm and each other. Keep the ABI
  version separate. A host version bump must leave plugin versions alone.
- [ ] A `*-driver` used only by its plugin may become an internal Rust
  module without a separate `Cargo.toml` or version. Check other users
  first, including the host, transfer tests and `tmux-cc`. Keep a driver
  crate where callers still need it.
- [ ] Update build, install and release commands. Check each plugin can
  build and run its tests by package name. Verify library discovery on
  Linux and Windows and test independent host and plugin version bumps.

## Plugin interface update

Start with optional discrete signals. The plugin owns the meaning of
each signal, reads the device and records transitions. The host displays
the controls, stores history and draws the graph. A plugin with no
signals needs no extra work. Keep its idle cost unchanged.

### 1. Describe signals

- [ ] Define a manifest entry for each signal with a stable ID, display
  label, read or write access and supported modes. Map declaration order
  to bit positions for the session. Save IDs, never bit positions.
  Reject duplicate IDs, invalid modes and more than 64 signals.
- [ ] Have Serial declare DTR and RTS as controls where supported.
  Expose CTS, DSR, DCD and RI as inputs. Let the plugin decide when
  flow control or device limits prevent a manual change.

### 2. Transfer state and commands

- [ ] Use shared memory for frequent updates. Start with four u64 masks
  in a 32-byte Rust `#[repr(C)]` snapshot. Use `values` for actual levels,
  `valid` for known readings, `writable` for current permissions and
  `changed` for transitions since the last consumed update. Keep JSON
  out of this path. Define when the host can read a consistent snapshot
  and when the plugin can clear changes. Check ABI compatibility.
- [ ] Use `set_signal(id, mode)` with Low, High or Auto where allowed.
  Track requested mode, command acknowledgement and measured level
  separately. A failed command must leave the last confirmed mode intact.
  An unknown reading must stay distinct from Low.
- [ ] Choose how to report short pulses. A changed bit alone cannot
  preserve the order or timing of several edges between reads. Test a
  rise and fall within one frame. Preserve the existing history detail
  and make any loss visible. Measure memory and update cost before
  settling the final layout.

### 3. Migrate Serial and check compatibility

- [ ] Replace fixed signal controls and graph rows with the manifest
  entries. Move signal rules and named device commands into Serial.
  Remove the host's direct import of driver signal types. Preserve saved
  RTS and DTR modes, existing script commands and RFC 2217 behaviour.
- [ ] Exercise the standalone runner with a Rust plugin that uses other
  signal names. Test absent signals, reordered IDs, bit 63, read-only
  inputs, automatic mode, failed writes, disconnect and reconnect.
- [ ] Use egui_kittest to check labels, focus, disabled controls, requested
  and actual levels, and graph updates. Check real modem lines on hardware.

### Later interface work

Reuse the existing settings forms for connection parameters. Add
optional actions for operations such as BREAK or clearing queues, and
optional metrics for numeric readings such as queue depth or RSSI.
Introduce each only when a source needs it.

## Sources and capabilities

Keep the following operations available for each source.

| Source | Operations |
| --- | --- |
| Serial | List ports, reopen the same path on loss, set line parameters, RTS, DTR and BREAK, report modem signals and driver queues. |
| Local console | Start a program with its arguments and environment, resize the PTY, report exit status and stop the process on close. |
| Docker and Podman | Discover each engine independently, start exec once, resize and report exit status. Closing the stream leaves the process with the engine. |

Keep existing source IDs so saved profiles, history and script settings
still work. Test HOLD, pending writes, final output and shutdown on
Linux and Windows. Check that the session can still hand the line to
a script and take it back.

## Registration and startup

Read a static `plugin.json` without executing the plugin. Include a stable
plugin ID, source type IDs, display names, ABI version and library name.
Resolve the library in the installed plugin directory. Reject conflicting
type IDs and show which manifests conflict. Keep saved profiles when a
plugin is missing. Load a third-party library only after the user enables it.

Each ZYTerm instance owns at most one active plugin instance per source
type. Docker and Podman can share a library with separate instances.
Enable types independently.

- Preserve startup order of `--console`, then the default source, then
  the list. A direct open starts only the requested type. If disabled
  or unavailable, explain why and offer the list. Never silently choose
  another target.
- Keep a selected target while its form or preparation is active.
  Stop idle instances when they have no list, pending work or session.
- After a reported startup error, retry on explicit request or the next
  list open. Handle serial device loss inside the live instance.
  See [port retries](port-that-cannot-be-opened.md).

Disabling a type stops discovery and new opens. Keep an active session
until the user disconnects.

## Proposed interface

Publish the shared Rust ABI module and a short guide. Keep Rust types and locks private.
Match the manifest ABI to the exported symbol before calling it.
Keep libraries loaded until process exit in the prototype. Each side
frees its own allocations. Exceptions and panics must stay on their side.

Use `plugins/abi.rs` for the step layout and `zyt_source_v1` signature.
Use `#[repr(C)]` and `extern "C"` in Rust for the binary interface.
Keep Rust containers and trait objects inside their owner.

Call one step at a time per instance on a worker. The plugin owns
`state`, initially NULL. Only its state and the host and wake pair may
survive the call. Copy event and RX data before returning to the plugin.
Use UTF-8 JSON for control details. Terminal bytes stay binary.

A command has an operation name, a unique request ID and optional args.
The open ID names the session. A NULL operation lets the plugin advance
pending work, including scans before open. Start a step on readiness,
a command, a limit change or a wake from any thread. Keep wake pending
until the next step starts. Never call back into the plugin from wake.
After progress, check commands before another batch. Sleep on no progress.

- Report capabilities per type and confirm them on open. A fixed source
  needs no scan, preparation or settings form.
- Keep blocking work off the UI thread. Give each request one final
  result. Cancel by request ID. Ignore stale events by session or scan ID.
- Keep prepared handles local to the instance. Save stable target IDs.
  Never repeat a command when its start result is unknown.
- Return stable error codes and details. Translate known errors in ZYTerm.
  Show fallback text for unknown codes. Pass only the plugin's settings.
  Keep secrets out of logs.
- Stop callbacks and join workers before freeing their context. A timeout
  cannot make a live pointer safe to free. Check [child cleanup](process-shutdown.md).

## Data and control

Keep the existing host line, counters and journal. The plugin supplies RX
bytes and consumes TX bytes. Keep control available when either buffer
fills. HOLD pauses RX. Keep TX and resize active. Report known gaps when
a device cannot pause. Serialize TX writers.

Take TX from ByteSwap. Offer the remaining bytes and advance by
`tx_used` only. Check it against `tx_len`. Allow one RX call per step
within `rx_room`. Copy into ByteSwap. Zero room stops further reads.
Accept a portion already granted when the limit falls. Asynchronous
operations keep their own bounded storage until completion. Never retain
a step pointer. On stop, detach wake, wait for active calls and join
workers. Keep a stuck instance alive and prevent another start.

On normal end, publish the last RX bytes before marking RX complete.
Wait for both the exit status where applicable and the last bytes to
reach the screen or script. Allow cancellation during HOLD. Report a
failed transfer separately from a clean end.

## Decisions that need a prototype

- Compare RX copying with a host block returned at step end on a real PTY. Test partial operations, cancellation and close with a borrowed
  span. Never move or reuse memory while a plugin holds a pointer.
- Preserve live limit changes and unlimited reads. Check a smaller limit
  during a read and memory growth during HOLD.
- Define TX discard while a driver write is pending. Stop producers,
  stop issuing TX and drop the old tail. Cancel pending writes and wait
  for completion. Clear the driver queue. Resume only on acknowledgement.
  A late completion must never advance new TX. Report a failed discard.
  Test a stalled driver and later writes. Bytes sent cannot be recalled.
- Decide how to handle a worker that fails to stop. Test late callbacks,
  repeated opens and closing one of two windows.

## Migration and checks

1. Measure current sources on Linux and Windows. Compare throughput,
   latency, CPU and peak memory at equal buffer budgets. Include discovery,
   transfer and HOLD. Prefer the simplest API that meets the measured needs.
2. Extend the [test runner](#standalone-plugin-tests). Test full
   buffers, cancellation and reopen. Check both orders of final data and
   status. Use one host `Wire` for plugin sessions.
3. Run the [container checks](container-exec.md).
   Check a second menu open and two independent windows on real engines.
4. Check physical modem signals, discard, reconnect,
   script handover and saved profiles. Test installed builds on
   Linux and Windows.

## Settings

ZYTerm renders and saves settings. Read static fields from `plugin.json`
without loading code. A simple source needs no fields. Keep driver
options separate from terminal preferences and runtime state.

| Scope | Owner and lifetime |
| --- | --- |
| Application | ZYTerm owns type enablement, source order and history, default source, terminal, scripts, journal and buffer limits. |
| General | Reuse saved plugin values and type overrides across profiles. |
| Profile | Use the saved profile and target IDs during preparation. |
| Request | Hold live choices, form answers and preparation handles until completion or cancellation. |
| Session | Report capabilities, current state, counters and errors. Never restore handles or transient state from disk. |

### Candidate fields by type

Preserve existing behavior first. Review new fields before adding controls.
An empty general section needs no settings page.

| Source | General settings | Profile fields | Live choices and actions |
| --- | --- | --- | --- |
| Serial | Baud rate list, default line settings, modem polling interval | Port path, speed, data bits, parity, stop bits, flow control, RTS and DTR modes, clear queues on open, HUP where supported | Change line settings, toggle manual lines, BREAK, discard TX, show signal and queue changes |
| Console | Use platform shell when program is empty | Existing console ID, program, ordered arguments, working directory, environment overrides and variable definitions | Ask for missing variables, start, resize, report exit |
| Docker and Podman | Use existing local engine discovery per type | Engine identity, container ID, command and ordered arguments | List running targets, confirm command, resize and report exit |

Keep profile names, last successful use and terminal trust policy in
ZYTerm. Do not send history to plugins. Do not infer consent from a
previous connection. Never store pairing keys, PINs or live device handles.
Do not add tuning controls for packet size, queue depth or scan timing
without an observed need.

### Field description

Use stable keys, a type, localized English and Russian labels, optional
help, required flag, default and constraints. Use choice IDs independent
of display text. Filter fields by platform and capabilities.
Use the same field descriptions for forms. Always give controls accessible
names. Keep UI layout and widgets in the host.

### Applying settings

1. Show invalid manifest keys and collection errors with the plugin and field name.
2. Apply general changes on the next relevant operation. Revoking probe
   permission cancels pending automatic probes. Use explicit supported
   commands for live changes. Keep the last confirmed state on failure.
   Apply other profile edits on the next open. Never restart silently.
3. Save confirmed edits through the existing configuration store only
   when changed. Treat sensitive answers as temporary. Exclude answers,
   environment values and raw arguments from diagnostics.


## Standalone plugin tests

Measure CPU, peak memory, HOLD and slow readers. Use temporary profiles
and explicit targets for device tests. Run the suite on Windows.

### Acceptance checks

- Test no polling at idle, stale completions, full buffers, discard and
  stop during I/O. Check final output, cancellation and independent instances.
- Round-trip two profiles with identical field keys. Check absent plugins,
  failed opens, unchanged history on cancel and no secret in test logs.
  Check Docker and Podman independently with the same container name.
- Use window tests for translated labels, accessible names, validation,
  focus, cancel and selection. Keep [real engine](container-exec.md) checks separate from the fixtures.
