# Source plugins

Move every terminal source to a plugin, including serial ports and local
consoles. Use the same protocol for all future sources. Keep the terminal,
session controls, scripts, byte counters and journal in ZYTerm.

A plugin can provide several source types. Keep each type separate in
the source menu.

## Decision

Load plugins as native libraries in the ZYTerm process. Use shared
application memory for terminal bytes. Use direct calls for control.
Linux loads a .so file. Windows loads a .dll file.

The user accepts the risk on 2026-12-19. A plugin can read or corrupt
application memory, hang the window or crash all sessions in the process.
Load only trusted code. Settings and form rules describe expected
behavior. They cannot isolate a plugin from the host.

## Where to resume

No source has moved. A [small echo experiment](plugins/echo.md) passed
on Linux. Build the shared host and the test runner next. Check the
proposed ABI with an asynchronous source before freezing it.
Start with the existing measurements and
`src/screen/wire.rs`, `src/line.rs` and `src/containers.rs`.
See [Bluetooth](bluetooth.md) and [profiles](profiles.md).

## Layout

Keep each source plugin in its own subproject under `plugins/<name>/`.
Keep its library, source-specific code and tests there. A plugin
written in another language can use its own build tools.

Use `plugins/serial`, `plugins/console`, `plugins/containers`
and `plugins/bluetooth`. Add the Rust packages to the Cargo workspace.
Update the project layout rules, build, install and release checks when
the first source moves.

## Sources and capabilities

Each source reports the operations it supports. Preserve these behaviors
when moving the current sources out of the application.

| Source | Operations |
| --- | --- |
| Serial | List ports, reopen the same path on loss, set line parameters, RTS, DTR and BREAK, report modem signals and driver queues. |
| Local console | Start a program with its arguments and environment, resize the PTY, report exit status and stop the process on close. |
| Docker and Podman | Discover each engine independently, start exec once, resize and report exit status. Closing the stream leaves the process with the engine. |
| [Bluetooth LE and Classic](bluetooth.md) | Discover devices and services. Implement LE first. |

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
The same applies to Bluetooth LE and Classic. Enable types independently.

- On list open, start all enabled types in parallel. Show results as
  they arrive. Reuse existing instances on refresh.
- Preserve startup order of `--console`, then the default source, then
  the list. A direct open starts only the requested type. If disabled
  or unavailable, explain why and offer the list. Never silently choose
  another target.
- Keep one scan per type in flight. Refresh may update the list during
  a session. Keep selection by stable ID. A late reply from a cancelled
  scan cannot change a new list.
- On list close, cancel scans. Keep a selected target while its form
  or preparation is active. Stop idle instances when they have no list,
  pending work or session. Wait for their workers to stop before replacement.
- After a reported startup error, retry on explicit request or the next
  list open. Handle serial device loss inside the live instance.
  See [port retries](port-that-cannot-be-opened.md).

Disabling a type stops discovery and new opens. Keep an active session
until the user disconnects.

## Proposed interface

Publish a C header and a short guide. Keep Rust types and locks private.
Match the manifest ABI to the exported symbol before calling it.
Keep libraries loaded until process exit in the prototype. Each side
frees its own allocations. Exceptions and panics must stay on their side.

```c
typedef struct zyt_step {
    void *state;
    void *host;
    void (*wake)(void *host);
    void (*event)(void *host, uint64_t id, const char *name, const char *json);
    const char *type;
    const char *op;
    uint64_t id;
    const char *args;
    const uint8_t *tx;
    size_t tx_len;
    size_t tx_used;
    size_t rx_room;
    void (*rx)(void *host, const uint8_t *data, size_t n);
} zyt_step;

void zyt_source_v1(zyt_step *s);
```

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
2. Build the [test runner](#standalone-plugin-tests). Check the guide with an echo library. Test all byte values, full
   buffers, cancellation and reopen. Check both orders of final data and
   status. Use one host `Wire` for plugin sessions.
3. Move Docker and Podman first. Run the [container checks](container-exec.md).
   Test a lost start reply, a second menu open and two independent windows.
4. Move local consoles and serial ports. Check resize, child cleanup,
   modem signals, discard, reconnect, script handover and saved profiles.
   Keep the PTY library usable by `tmux-cc`. Test installed builds on
   Linux and Windows. Implement Bluetooth LE before Classic.
5. Remove driver types from settings and UI before dropping host dependencies.

## Settings

ZYTerm renders and saves settings. Read static fields from `plugin.json`
without loading code. A simple source needs no fields. Keep driver
options separate from terminal preferences and runtime state.

| Scope | Owner and lifetime |
| --- | --- |
| Application | ZYTerm owns type enablement, source order and history, default source, terminal, scripts, journal and buffer limits. |
| General | Save shared plugin values by plugin ID. Scope type overrides by type ID. Use them across profiles. |
| Profile | Key by plugin, type and stable profile ID. Store a stable target ID separately. Allow two profiles for one target. |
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
| Bluetooth LE | Devices approved for automatic UART probes, initially empty | Device ID, UART service UUID, write and notify UUIDs for custom services | Scan, prepare, choose service and characteristics, report loss |
| Bluetooth Classic | No extra fields initially | Device ID and selected SPP service identity | Discover SDP services and resolve the RFCOMM channel on connect |

Keep profile names, last successful use and terminal trust policy in
ZYTerm. Do not send history to plugins. Do not infer consent from a
previous connection. Never store pairing keys, PINs or live device handles.
Do not add tuning controls for packet size, queue depth or scan timing
without an observed need.

### Field description

Use stable keys, a type, localized English and Russian labels, optional
help, required flag, default and constraints. Use choice IDs independent
of display text. Start with booleans, integers with bounds, strings,
a single choice, ordered string lists, key/value pairs and target ID sets.
Use a target picker for probe permissions. Allow a missing saved target
to be removed even when offline. Filter fields by platform and capabilities.
Use the same field descriptions for forms. Always give controls accessible
names. Keep UI layout and widgets in the host.

Example fragment of a Bluetooth type in the manifest.

```json
{
  "id": "ble",
  "general": [
    {"key":"probe_devices","type":"target_set","default":[],
     "label":{"en":"Allow automatic UART checks","ru":"Разрешить автоматическую проверку UART"}}
  ],
  "profile": [
    {"key":"service","type":"choice","choices_from":"prepare",
     "label":{"en":"UART service","ru":"Сервис UART"}}
  ]
}
```

### Applying settings

1. Reject duplicate keys, invalid defaults and unsupported field types
   before loading a library. Show which plugin and field failed.
2. Resolve defaults and saved values for the active type. Validate on
   edit and before open. Show a field error when a value no longer fits.
   Preserve data for absent plugins and unknown fields on unrelated saves.
3. Pass only needed values in command args. Send general settings with
   the first operation that needs them, including discovery. Send profile
   values to prepare or open. Keep the host store private.
4. Apply general changes on the next relevant operation. Revoking probe
   permission cancels pending automatic probes. Use explicit supported
   commands for live changes. Keep the last confirmed state on failure.
   Apply other profile edits on the next open. Never restart silently.
5. Save confirmed edits through the existing configuration store only
   when changed. Treat sensitive answers as temporary. Exclude answers,
   environment values and raw arguments from diagnostics.


## Form requests

A plugin can ask ZYTerm for input through a form. It describes the fields
and receives the submitted values or a cancellation for that request.
ZYTerm displays the form. Only ZYTerm decides what to remember, saves
answers and fills them in on later requests. A plugin cannot read or
change the answer history, request persistence or save a copy of the
answers. Use submitted values only for the requested operation.

Tie the form to the request and target. On cancellation, send no values
and leave saved answers unchanged. Discard pending forms when the instance
stops. Test two profiles with the same field names and a cancelled form.

## Preparing a connection

Discovery lists candidates. An optional preparation step can connect to
a candidate to find services or choices for the profile. Reuse that
connection when opening the session. Cancel pending work and release
unused connections when the user goes back.

Keep the current terminal session while the user chooses a service.
Switch only after confirmation. If preparation needs a busy exclusive
device, report the conflict before disconnecting. A cancelled operation
must release its resources even if it completes late.

### Bluetooth LE example

Follow [Bluetooth](bluetooth.md) for service matching and device tests.
Use the same flow for a graphical host and a scripted test.

1. `discover` lists stable device IDs and labels. A scan alone grants no
   connection permission. An approved automatic probe can update the list
   only. Skip the active device and release unused probe connections.
2. On selection, `prepare` connects and discovers GATT services. Report
   a pairing requirement to ZYTerm. Leave pairing to the OS.
3. Reuse a valid saved service. If several match or a saved choice vanished,
   emit a `form` event tied to the preparation ID. For a custom service,
   offer only valid write and notify characteristics within that service.
   Allow one characteristic to serve both roles. Never probe by writing.
4. Send `answer` with the original request reference and selected IDs.
   Validate the reply against the live choices. A form is an intermediate
   event. Finish preparation once with a local handle or an error.
5. On confirmation, `open` reuses that handle and subscribes. Save stable
   identifiers only. On cancel, drop the connection and any late result.
   Keep the old session during selection. Never switch to Classic on failure.
6. Report a notification gap as an event with a notification count.
   Leave the byte count unknown. Keep receiving subsequent data.

Example control values for a service choice. The operation and request
ID are step fields. The objects below are the JSON payloads only.

```json
{
  "prepare": {"target":"dev-7"},
  "form": {"target":"dev-7","fields":[{"key":"service","choices":[
    {"id":"6e400001-b5a3-f393-e0a9-e50e24dcca9e","label":"Nordic UART"},
    {"id":"0000ffe0-0000-1000-8000-00805f9b34fb","label":"HM-10"}
  ]}]},
  "answer": {"request":17,"values":{"service":"0000ffe0-0000-1000-8000-00805f9b34fb"}},
  "open": {"prepared":"p-7"}
}
```

## Standalone plugin tests

Plan a separate executable named `zyt-plugin-test`. It loads a trusted
library inside its own process. Production ZYTerm loads plugins directly.
Share manifest parsing, validation, ABI loading, scheduling, buffer handling
and session teardown between both hosts. Keep the runner independent of
egui. Update the binary layout rules and build checks when adding it.

Proposed commands, with a manifest path and optional test inputs.

```text
zyt-plugin-test inspect plugin.json
zyt-plugin-test run plugin.json scenario.json
zyt-plugin-test bench plugin.json
```

- `inspect` validates the manifest and lists types, capabilities and fields
  without loading code. Check installed paths and ABI exports on run.
- `run` drives commands, answers forms and checks ordered events, errors
  and exact bytes. Give waits a deadline. Use temporary profiles. Return
  a failing exit status and the failed step. Never read personal settings.
- `bench` uses an echo fixture by default. Compare block sizes, partial
  writes, latency, throughput, CPU and peak memory with the same budgets.
  Exercise HOLD and a slow consumer. Keep results separate from device I/O.
- Run each risky case in a fresh runner process under a parent timeout.
  Report a hang or crash as a failed test. Use explicit targets for
  hardware or engine tests. Never probe devices in the default suite.

### Acceptance checks

- Build the C echo library from the public header and guide alone.
  Exercise the real loader on Linux and Windows. Reject a missing symbol,
  mismatched ABI, duplicate type ID and invalid field constraints.
- Test wake during a step and before sleep, no polling at idle, partial
  writes, stale completions, HOLD, live limits, discard and stop during I/O.
  Check final output, cancellation, reopen and independent instances.
- Use a fake BLE source for an empty allowlist, revoked permission, two
  devices with the same name, missing services, custom characteristics,
  a cancelled form, late discovery, pairing errors and a notification gap.
- Round-trip two profiles with identical field keys. Check absent plugins,
  failed opens, unchanged history on cancel and no secret in test logs.
  Check Docker and Podman independently with the same container name.
- Use window tests for translated labels, accessible names, validation,
  focus, cancel and selection. Keep [real engine](container-exec.md) and
  [Bluetooth](bluetooth.md) checks separate from the fixtures.
