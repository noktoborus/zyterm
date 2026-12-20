# Profile settings

ZYTerm owns form answers and their storage. A plugin can only request
input through a [form](plugins.md#form-requests). Apply this rule to
Docker and Podman commands too.

## Proposed behavior

Use the [settings scopes](plugins.md#settings) for each source.
ZYTerm owns profile names, stable IDs, remembered answers and history.
Keep the target ID separate so two profiles can use one target.

- For Docker and Podman, use the engine type, endpoint and container ID.
  Never match by container name alone. Ask again for a replacement target.
- Offer to remember a confirmed command per profile. Keep the program and
  ordered arguments together. Show them for editing before execution.
  Do not repeat an uncertain start. Keep sensitive commands temporary.
- Update last use after a successful open. Sort recent profiles by that
  value. Scans, probes, failed opens and cancelled forms leave it unchanged.
- If Bluetooth is added, store the transport, device and service identity. Keep
  permission for automatic probes separate from connection history.
- Keep answer keys local to the type, profile, target and field. A change
  of target must not fill a form with answers from the previous target.

Check these rules in the [plugin runner](plugins.md#standalone-plugin-tests)
and in the window. Decide how the user opts in to remembering a command.
