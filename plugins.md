# Source plugins

Move every terminal source to a plugin, including serial ports and local
consoles. Use the same protocol for all future sources. Keep the terminal,
session controls, scripts, byte counters and journal in ZYTerm.

A plugin can provide several source types. Keep each type separate in
the source menu.

## Where to resume

Planning only. No plugin code has moved. Start with the existing data
path measurements and a small transport experiment on Linux and Windows.
Use the same input and memory budget for `ByteSwap`, pipes and shared
memory. Check the open questions below before fixing the wire format.
Use `src/screen/wire.rs`, `src/line.rs` and `src/containers.rs` on the
main branch as the starting points. See [Bluetooth](bluetooth.md) for
the first BLE implementation and [profiles](profiles.md) for saved data.

## Layout

Keep each source plugin in its own subproject under `plugins/<name>/`.
Keep its executable, source-specific code and tests there. A plugin
written in another language can use its own build tools.

Use `plugins/serial`, `plugins/console`, `plugins/containers`
and `plugins/bluetooth`. Add the Rust packages to the Cargo workspace.
Update the project layout rules, build, install and release checks when
the first executable moves.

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
plugin ID, source type IDs, display names, protocol version and an
argument array for launch. Use the installed plugin directory to resolve
its executable. Launch directly. Reject conflicting type IDs and show
which manifests conflict. Keep saved profiles when a plugin is missing.

Each ZYTerm instance owns at most one process per source type. Select
types independently in settings. Docker and Podman can run the same
executable as two processes. The same applies to Bluetooth LE and
Classic. A process serves one type for its lifetime.

- On list open, start all enabled types in parallel. Show results as
  they arrive. Reuse starting and running processes on refresh.
- Preserve startup order of `--console`, then the default source, then
  the list. A direct open starts only the requested type. If disabled
  or unavailable, explain why and offer the list. Never silently choose
  another target.
- Keep one scan per type in flight. Refresh may update the list during
  a session. Keep selection by stable ID. A late reply from a cancelled
  scan cannot change a new list.
- On list close, cancel scans. Keep a selected target while its form
  or preparation is active. Stop idle processes when they have no list,
  pending work or session. Reap an exiting process before replacing it.
- Do not retry crashed plugins on each refresh. Allow a fresh start on
  explicit retry or the next list open. Serial device loss stays inside
  the running plugin. See [port retries](port-that-cannot-be-opened.md).

When disabling a type, stop discovery and prevent new opens. Leave
an active session running until the user disconnects. Do not start
a newly installed third-party plugin until the user enables it.

## Control protocol

Document a versioned protocol usable without Rust or a ZYTerm SDK.
Use two independent bidirectional channels per process during a session.
Keep control available before and after the data channel exists.

Use UTF-8 JSON, one object per line, on stdin and stdout for control.
Drain stderr separately for diagnostics. Bound message sizes and queues.
Reject malformed messages and unsupported versions for that process only.
Keep control responsive during HOLD and when either data direction stalls.
Return stable error codes and details. ZYTerm translates known errors
and shows a text fallback for unknown codes. Send each plugin only its
own settings. Never log secrets or raw control messages by default.

1. Exchange `hello` before discovery. Check the version and source type.
   The plugin reports supported transports and capabilities.
2. Use a unique request ID per process lifetime. Each request gets one
   final reply or error. Events carry the scan, preparation or session ID
   they belong to. Ignore stale events. Cancel work by request ID.
3. Use `discover` and `prepare` only when advertised. The host can list a
   fixed target from its manifest. Treat prepared handles as local to
   the live process. Save stable target IDs in profiles.
4. Set up the data transport before `open` starts the command. Confirm the
   actual session capabilities on success. Never retry an uncertain
   start, even if the plugin dies before its reply.
5. Use `close` for one session and `shutdown` for the process. On control
   EOF, release resources and exit. On failure, isolate the affected
   type and report an interrupted session. Bound shutdown waits and keep
   the existing [child cleanup order](process-shutdown.md).

### Writing a first plugin

An author must be able to write a working source from the public guide
alone. List required messages separately from optional features. Show
how to run the plugin and trace one complete session in both directions.

A plugin with one fixed source can use only `pipe`. It needs no device
scan, preparation step, settings form or shared memory code. ZYTerm
must not request features the plugin does not offer.

Use only the Python standard library to write an echo
plugin from the guide. On Linux and Windows, list the source, open it,
send bytes including zero, check the reply and close it. Reopen it in
the same process while the list stays open. If a step depends on reading ZYTerm code, fix the
guide or simplify the protocol.

### Design priorities

Compare designs in this order.

1. Sustain high data rates with low CPU use.
2. Keep memory use low on machines with little RAM.
3. Make the interface easy for plugin authors.
4. Follow the idioms of each language.

### Data transports

Support both transports on Linux and Windows. Use one per session.
Keep the control channel independent of the chosen data transport.

- `pipe` carries raw bytes through a pair of pipes, one per direction.
- `shm` uses shared memory with separate receive and transmit buffers.
  Define how each side signals data, free space and end of stream.

ZYTerm selects one advertised transport per session. Prefer `shm`
when available. Release failed setup resources before falling back
to `pipe`. Only fall back when both support it and setup fails before
the source starts. Report an error if no transport works. Never repeat a source
command to switch transports.

### Shared memory ring buffers

Use two bounded single-producer, single-consumer (SPSC) byte rings.
The plugin writes RX and ZYTerm reads it. ZYTerm writes TX and the
plugin reads it. Never overwrite unread bytes.

Allocate the rings only for an open session. Size RX and TX separately.
Publish positions in batches. Let the reader consume available spans
before releasing the space. Avoid a second full-size queue on either
side. Keep control responsive when either ring fills.

### Flow control and close

Give each open a fresh data channel and session ID. Keep payload bytes
out of control messages. Track bytes handed to IPC separately from
bytes the driver has accepted. Keep the existing line counters and
journal at the point where the screen or script owns the line.

HOLD pauses RX. Keep TX, resize and control active. Propagate back
pressure to the source. Report
known gaps when the device cannot pause. Never wait for data space on
the control loop. Serialize all writers before publishing TX.

On normal end, publish the final RX bytes, then close the pipe writer
or publish the final SHM write position. Report the exit status over
control. Either signal can arrive first. Finish after the host consumes
the final bytes and gets the status. Keep explicit cancellation and
window shutdown available even during HOLD. A crash or truncated stream
must not look like clean EOF.

## Migration and checks

1. Measure the current sources before moving them. Update the layout
   and payload rules with the first implementation. The current rules
   require `ByteSwap` and a root binary. The new IPC boundary needs
   pipes or shared memory and plugin executables.
2. Use one host `Wire` for plugin sessions. Cache status locally.
   Check the guide with the Python echo plugin. Test both transports
   with the same binary data, full buffers, cancellation and peer death.
   Force failed SHM setup and both orders of final data and status.
3. Move Docker and Podman first. Run the existing [container checks](container-exec.md).
   Test a lost start reply, a second menu open and two independent windows.
4. Move the local console and serial ports. Check resize, child cleanup,
   modem signals, discard, reconnect, script handover and old profiles.
   Keep the PTY library usable by `tmux-cc`. Test installed builds on
   Linux and Windows. Implement Bluetooth LE before Classic.
5. Remove driver types from settings and UI before dropping host dependencies.
   Compare throughput, latency and CPU at equal buffer budgets. Measure
   peak memory for the process tree during discovery, transfer and HOLD.
   Count shared pages once.

## Decisions that need a prototype

- Test pipe endpoint setup and cancellation from Python on both systems.
  Prefer fresh per-session endpoints over reusing a stream across opens.
- Specify SHM field widths, alignment, memory ordering and wakeups.
  Test wraparound, bad indices and a peer dying during a write.
- Preserve live buffer changes and unlimited reads. Try a bounded ring
  with a host limit and allocate extra space only on demand. Measure
  memory during HOLD before choosing the policy.
- Define a TX discard boundary across both channels. Test a stalled
  driver and writes issued after discard. Try a cumulative TX byte offset.
  Stop producers, discard queued data up to that offset and acknowledge
  before resuming. Bytes already sent to a device cannot be recalled.

## Settings

Let a plugin add fields to general settings and to each connection
profile. General settings apply across profiles. Profile fields belong
to one saved connection. See [profile settings](profiles.md).

The manifest gives each field a key, type, label,
default and valid values. ZYTerm draws the controls and saves the values.
Keep settings for absent plugins when saving other changes. Keep
runtime choices from preparation separate from the static field list.
Validate saved values again before opening a source.

## Form requests

A plugin can ask ZYTerm for input through a form. It describes the fields
and receives the submitted values or a cancellation for that request.
ZYTerm displays the form. Only ZYTerm decides what to remember, saves
answers and fills them in on later requests. A plugin cannot read or
change the answer history, request persistence or save a copy of the
answers. Use submitted values only for the requested operation.

Tie the form to the request and target. On cancellation, send no values
and leave saved answers unchanged. Discard pending forms if the plugin
exits. Test two profiles with the same field names and a cancelled form.

## Preparing a connection

Discovery lists candidates. An optional preparation step can connect to
a candidate to find services or choices for the profile. Reuse that
connection when opening the session. Cancel pending work and release
unused connections when the user goes back.

Keep the current terminal session while the user chooses a service.
Switch only after confirmation. If preparation needs a busy exclusive
device, report the conflict before disconnecting. A cancelled operation
must release its resources even if it completes late.
