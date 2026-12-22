# Testing a native source

Only enable trusted libraries in directories you control. A library can
read or change any memory in the process. It may hang or crash the
application. The test runner loads a library in its child process.
The terminal loads it in the window process.

From the project root on Linux, build the example in a fresh directory.

```sh
dir=$(mktemp -d)
cp plugins/echo/plugin.json "$dir/"
rustc --edition=2024 --crate-type=cdylib -O plugins/echo/lib.rs -o "$dir/libecho.so"
cargo run --bin zyt-plugin-test -- inspect "$dir/plugin.json"
cargo run --bin zyt-plugin-test -- run "$dir/plugin.json" plugins/echo/scenario.json
cargo run --release --bin zyt-plugin-test -- bench "$dir/plugin.json"
```

On Windows use a DLL named echo.dll. Inspect reads only the manifest.
Run and bench return failure on a mismatched reply, timeout or crash.
Bench reports time per verified echo and input MiB/s on the calling thread.
It excludes startup and device I/O.

## Opening a fixed source

In settings.yaml, map each enabled type to the absolute path of its
manifest. For the example above, substitute the directory printed by
`echo "$dir"`. Restart ZYTerm and choose Echo in the source menu.

```yaml
plugins:
  echo: /absolute/path/to/plugin.json
```

The window reads only listed manifests at startup. A type without `discover` has one fixed target.
An unreadable manifest leaves the type ID in the list. Selecting it
reports the error. Third-party plugins are off by default. Remove the entry
and restart to disable it. Restart after replacing a library.

Selecting a fixed source starts a worker. It loads the library beside the manifest
and sends open. The old session stays active until the response is ok.
A second open of a busy type fails. The window uses the untrusted OSC
settings for plugin output. The host keeps the module loaded across
connections. Each connection gets fresh plugin state and buffers.

## General settings

Use the plugin ID as the first key in `plugin_settings` in settings.yaml.
A type override takes precedence over a shared value. The manifest
default applies when both are absent. For example, a plugin named
`radios` can set a different scan limit for its `nearby` type.

```yaml
plugin_settings:
  radios:
    general: {limit: 5}
    types:
      nearby: {limit: 2}
```

The General tab edits type overrides. Reset removes the override.
Use the arrows to reorder strings. A map accepts each nonblank key once.
Target sets list IDs from the most recent discovery. Open the source menu
to refresh them. You can remove a saved ID even while the device is offline.
Restart after a file edit. Window edits apply to new workers. An active
session keeps its settings. Unknown keys stay in the file.

The host validates declared values before loading the library. It sends
only the type's declared values in `args.general` on discover or on a
fixed source's open. Empty settings add no argument. A discovered target
uses the same worker for discovery, preparation and open.

## Connection profiles

Declare static fields in the type's `profile` array. Selecting a source
opens the form before the host sends open. The discovery worker stays
with the selected target. Escape or the close button discards the draft
and returns to the source menu. The current line stays connected.

```json
{
  "profile": [
    {"key":"login","type":"string","label":{"en":"Login","ru":"Логин"}},
    {"key":"pin","type":"string","sensitive":true,"label":{"en":"PIN","ru":"ПИН"}}
  ]
}
```

Without preparation, open receives declared answers and defaults in `args.profile`.
A fixed source can also receive `args.general`. A discovered source gets
`args.target` with its original ID. The host keeps profile IDs and names
private.

Select a saved profile to recall the last answers for this plugin, type
and target. Several profiles can refer to one target. Saving is off for
a new form. When enabled, Connect saves the answers as the request starts,
even if the connection later fails. Uncheck the box to use temporary
changes. Renaming a profile keeps its ID.

Use `sensitive: true` only for profile strings without defaults. ZYTerm
masks these fields and omits them from saved profiles. The plugin still
receives the submitted value. Other saved fields are plain text in
settings.yaml.

## Preparation and live choices

Add `prepare` to the type's capabilities. Use it alone for a fixed source
or with `discover` for a list. A profile choice uses `"type":"choice"`
and `"choices_from":"prepare"`. See `tests/data/prepare.json`.

1. The host sends prepare with profile values and the selected target ID.
   Fixed sources receive general values here. Keep the instance alive.
2. Emit form on the prepare ID to ask for declared fields. Include the
   original target ID for a discovered target. Each choice needs a unique
   nonempty ID and a display label. A saved ID is valid only if still listed.
3. Answer has its own command ID. Its args refer to the prepare ID and
   contain only the fields requested. Acknowledge answer on its own ID.
   On the prepare ID, ask another question or finish with ok or error.
4. Return a nonempty string handle in prepared. After the user confirms,
   the same instance receives open with that handle. Keep it private to the
   instance. The host never saves it.
5. On cancellation, release the pending request or unused handle. The
   host ignores late results. The old terminal stays connected until
   the new source accepts open.

Example for prepare request 3 on a fixed source.

```json
{
  "form": {"fields":[{"key":"service","choices":[{"id":"b","label":"Beta"}]}]},
  "answer": {"request":3,"values":{"service":"b"}},
  "ok": {"prepared":"p-7"},
  "open": {"prepared":"p-7"},
  "cancel": {"request":3}
}
```

The worker waits for a wake while preparation is pending. The timeout
applies to plugin work only. It stops while a user considers a form or
confirms the connection.

## Local console

The console plugin in `plugins/console` runs the local shell and SSH
profiles. The application supplies the expanded command, arguments,
ordered environment pairs, columns, rows and cell size in pixels.
Profiles stay in the [console files](sources.md#consoles).

All builds load sources from `zyterm-plugins/<name>/plugin.json` beside
the executable. Each library sits beside its manifest. Protect this tree
like the executable. A missing library disables its sources.

Build and test the three shipped libraries on Linux.

```sh
make plugins
cargo build --bin zyt-plugin-test
for p in console containers serial; do
    target/debug/zyt-plugin-test run "target/debug/zyterm-plugins/$p/plugin.json" "plugins/$p/scenario.json"
done
```

The console scenario shows the arguments for open and resize. The plugin reports
rx_end with the open ID and a code after sending the final bytes.
The code is null when the process status is unknown. A close stops the
child and joins the PTY workers. Stop also releases an open session.

## Containers and serial ports

The containers library serves Docker and Podman in separate instances.
Discovery takes the local socket or pipe path. Open uses the selected
container ID, command array and grid size on the same instance. Each
instance owns one session. A lost start reply ends the attempt.

The serial library lists ports and accessible targets. Open takes a port
ID, line parameters, RTS, DTR and the sampling interval. The host serializes
calls from the screen and controls. The plugin owns the port worker,
reconnects, line samples and transmit queue. Only control values use JSON.
Terminal bytes pass through the shared buffers.

The container scenario checks an unavailable endpoint. The serial scenario
scans ports and rejects an incomplete request. Window tests use
`egui_kittest`, local engine replies and Linux PTYs.

## Finding targets

Set the type's capabilities to `["discover"]`. Opening the source menu loads enabled discovery libraries. Each
type has its own worker. It receives one discover request at a time.
Reply with ok and the request ID. For example, return this object.

```json
{"targets":[{"id":"a:1","name":"Alpha"},{"id":"b","name":"Beta"}]}
```

IDs must be stable and unique within the type. Both strings must contain
visible text. The menu keeps the selection by ID across refreshes.
Selection sends open with `{"target":"a:1"}` to the same worker.
The worker can still receive discover while the session is active.

Closing the list cancels a pending scan. For request 3 the worker gets
cancel with `{"request":3}`. The host ignores late replies and stops
unused workers. After a discovery error, reopen the list to retry.

## Terminal data

The screen and a script share the same line. Its active owner takes
the RX buffer. The worker keeps the unsent TX suffix across steps.
HOLD sets the next RX allowance to zero. A write, newly available RX
space, a change to HOLD or a plugin wake signals the same worker.
On rx_end the host waits until the line takes the last bytes.

## Manifest

See `plugins/echo/plugin.json`. Use ASCII letters, digits, underscores
and hyphens for identifiers and the library stem. Give each type a unique
ID, English and Russian names and a list of capabilities. Optional
`general` and `profile` arrays describe fields. Each field has a key,
a translated label and a type. The inspector checks bool, integer with
optional min and max, string, strings, target_set, map of strings and
choice with choices_from set to prepare. Static fields may have defaults.

## ABI

Write every plugin in Rust. Share `plugins/abi.rs` with the host.
Build a cdylib. Export zyt_source_v1 using Rust's extern "C" calling
convention. Keep Rust objects private to their owner. Each
instance gets serial calls on one worker. Keep the instance in state.
All other pointers expire on return except the host and wake pair.
Never unwind through this interface. The host keeps the module loaded.

A command supplies op, id and optional UTF-8 JSON args. Reply through
event with that ID, a name and a JSON value. Use ok on success and
error on failure. For deferred work, wake the host from a worker
and publish the result during the next call. The host copies event data.
On stop, finish workers, end callbacks and free state before returning.
Stop has no reply.

With no op, accept a prefix of tx and set tx_used. The host retries the
suffix. Submit at most one nonempty block to rx within rx_room. It is
copied before rx returns. Zero room suspends reads. Keep control active.
See `plugins/echo/lib.rs` for the whole fixed source.

## Scenarios

Each file selects a source and lists steps. See `plugins/echo/scenario.json`.
A command supplies an operation, optional JSON args and an expectation.
A string expects one event with the command ID. Use a nonempty array
to check ordered events across one or more calls. Each event can specify
an absolute request ID and an exact JSON body. The ID defaults to the
current command. Omit body to accept any value. A null body matches only
null. Command IDs start at one.

```json
{"command":{"op":"answer","args":{"request":1,"values":{"service":"b"}},
 "expect":[{"event":"ok"},{"event":"ok","id":1,"body":{"prepared":"p-7"}}]}}
```

See the full preparation scenario in `tests/plugins.rs`.
A transfer checks exact byte arrays
over one or more calls. Limit changes RX capacity in bytes, with zero
for unlimited. Hold changes read permission. The runner stops the instance
on exit. Each run uses fresh state and reads no saved profiles.
