# Bluetooth console

Possible implementation only. Both transports are deferred.
If work resumes, consider LE before Classic.

Leave pairing, PIN entry, confirmation and key storage to the OS.
If access requires pairing, tell the user to pair in the OS and retry.
Allow unpaired devices when the service permits access.

## Sources

Give Bluetooth LE and Bluetooth Classic separate entries in the source
menu. Include the transport in the source ID. A device that offers both
can appear under both. Never switch transports on reconnect.

After the user selects a device, offer a choice if several services
match. Reuse the saved service on reconnect. If missing, ask again.
An automatic probe only updates the list. It never opens a terminal.

## 1. Bluetooth LE

Use `btleplug` on Windows and Linux. Pin the Git revision of
[PR #498](https://github.com/deviceplug/btleplug/pull/498) to
`8cf1b50e22f81fbf1325cee0f0349ab488b2efff`.

### Settings and preparation

See [plugin settings](plugins.md#settings) and the [form example](plugins.md#bluetooth-le-example).

- General settings let the user choose which devices ZYTerm may connect
  to automatically to check for UART services. Scanning alone gives no
  permission to connect. Allow manual selection of other devices.
- A connection profile stores the device and UART service. For a custom
  service, save the write and notify characteristics with the profile.

Start with an empty list of devices approved for automatic probes.
Probe other devices only on explicit selection. Never match by display
name alone. Skip the active device and avoid repeating a probe on every
menu refresh. Release unused probe connections when the list closes.

During preparation, connect to the device and discover GATT services.
Reuse the connection when subscribing to the selected UART service.

### UART data

Match all four UART profiles below.
Check the characteristic properties before use. For an unknown service,
let the user pick the write and notify characteristics. Never send test
bytes to identify a service.

Handle each result from `Peripheral::notifications()`. Report
`Error::Lagged(n)` as a gap of `n` notifications. The byte count is
unknown. Report the gap through the event callback. Keep missed notifications
out of the byte counters. The patch
keeps the Windows queue at 16 entries. It cannot detect every loss in
the Bluetooth stack.

Test a gap followed by more data. On both systems, check long writes,
bursts of notifications, disconnects and cancellation during discovery.

### BLE UART profiles

Write sends bytes from ZYTerm. Notify receives bytes from the device.
Both can use the same characteristic. Match UUIDs within one service.

| Profile | Service | Write | Notify |
| --- | --- | --- | --- |
| [Nordic UART](https://learn.adafruit.com/introducing-the-adafruit-bluefruit-le-uart-friend/faq) | `6e400001-b5a3-f393-e0a9-e50e24dcca9e` | `6e400002-b5a3-f393-e0a9-e50e24dcca9e` | `6e400003-b5a3-f393-e0a9-e50e24dcca9e` |
| [HM-10](https://www.martyncurrey.com/hm-10-bluetooth-4ble-modules/) | `0000ffe0-0000-1000-8000-00805f9b34fb` | `0000ffe1-0000-1000-8000-00805f9b34fb` | `0000ffe1-0000-1000-8000-00805f9b34fb` |
| [Microchip Transparent UART](https://onlinedocs.microchip.com/oxy/GUID-59ABF0DA-2B1A-4E22-B7E7-A99CDF34CC6C-en-US-3/GUID-4346AC32-EFE5-4C3D-9D47-59BDC6EF7B7C.html) | `49535343-fe7d-4ae5-8fa9-9fafd205e455` | `49535343-8841-43f4-a8d4-ecbe34729bb3` | `49535343-1e4d-4bd9-ba61-23c647249616` |
| [Silicon Labs SPP over BLE](https://docs.silabs.com/bluetooth/2.13/bluetooth-code-examples-applications/) | `4880c12c-fdcb-4077-8920-a450d7f9b907` | `fec26ec4-6d71-4442-9f81-55bc21d658d6` | `fec26ec4-6d71-4442-9f81-55bc21d658d6` |

## 2. Bluetooth Classic

Use `windows` on Windows and `bluer` on Linux. Find Serial Port Profile
(SPP) services with SDP. Open the selected RFCOMM stream.

## I/O model

Choose how to wait for each Bluetooth API separately from network I/O.
Check whether the platform offers async reads, writes and cancellation.
Keep blocking calls on their own workers. Compare latency, CPU time and
shutdown under pressure before moving a worker to Tokio.

## Possible manifest and preparation flow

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


### Bluetooth LE example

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


- Use a fake BLE source for an empty allowlist, revoked permission, two
  devices with the same name, missing services, custom characteristics,
  a cancelled form, late discovery, pairing errors and a notification gap.
