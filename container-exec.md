# Container exec host checks

The local test server covers API negotiation, mixed states, keyboard
selection, an HTTP upgrade, HOLD, resize and exit status. It also checks
a refused connection, a lost start reply and a stopped container.

## Manual checks on hosts with Docker or Podman

The direct API probe passed on Linux with both engines at API v1.44.
It did not use `bollard`. Run the following checks by hand with `bollard`
for each pair below. Record the engine version and result for each run.

- [ ] Linux, Docker Engine over a Unix socket.
- [ ] Linux, Podman over its Docker-compatible Unix socket.
- [ ] Windows, Docker Desktop over a named pipe.
- [ ] Windows, Podman Machine over a named pipe.

### Steps for each manual run

- [ ] Use a local Unix socket or Windows named pipe. Check the selected
  engine before starting a command. Do not silently switch engines.
- [ ] List containers, start an interactive exec with a TTY, resize it,
  send Ctrl+Z then Q in raw mode, drain the last output and read the exit
  code. Expect bytes `1a 51` in order. Set the grid to 103 columns and
  37 rows and verify both values inside the container. Exit with code 42
  and check that the client reports it.
- [ ] Repeat with a missing socket, denied access and a container that
  stops during the run.
- [ ] Check that the client can stop reading when the buffer fills.
  Measure read-ahead and memory. If the client buffers without a bound,
  resolve that before connecting it to the window.
