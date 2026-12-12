# Container sources: first release

## Decisions

- Offer interactive exec in running Docker and Podman containers only.
  Use the engine API directly. Leave container management and attach out.
- Keep HOLD local to the session. Stop reading the stream and apply the
  existing buffer limits. Resume reading on release. Never pause or resume
  the container.

## 1. Probe the client

- [ ] Use `bollard` and the Docker-compatible API for both engines. Check
  the API version each engine accepts. Keep the same client path for both.
- [ ] Use a local test server to check the request order and stream upgrade.
  Test a split reply, a refused connection and a dropped stream.
- [ ] Verify the byte stream and read limits in the manual checks below.

## 2. Connect an exec session

- [ ] Create the exec by container ID. Enable stdin, stdout, stderr and
  TTY. Start it attached to the new command. Keep the exec ID for resize
  and status. Bypass the host shell, CLI and ConPTY.
- [ ] Connect the input and output to the line as described in `tokio.md`.
  Pass control bytes unchanged. Send the initial grid size and subsequent
  changes to the exec. Test a resize while the first reply is pending.
- [ ] Read the exit code with `inspect_exec`. Distinguish a command that
  failed from a lost connection. Keep the last output in both cases.
  Do not retry a start automatically if the reply was lost.

## 3. Add containers to the source menu

- [ ] Keep local consoles and serial ports. List containers while the
  source menu is open. Use the existing refresh cycle in `src/app.rs`.
  Run engine requests off the UI thread.
- [ ] Request `status=running` and check for the exact state `running`
  in the reply. Hide paused, restarting and stopped containers. Omit
  unknown states. Do not infer the state from the display text.
- [ ] Use the engine and container ID for selection. A name can be reused.
  Remove stale entries on refresh. Ignore late replies from older requests.
- [ ] On selection, create and start a new exec with a TTY. If the
  container has stopped, report the failure and refresh the menu.
  Never start the container or switch to another one with the same name.

## 4. Check the source in the window

- [ ] Use a test server and a window test. Return mixed states, then stop
  one container and start another. Check the visible entries and selection.
- [ ] Stop a container between listing and exec. Check that the client
  sends no container lifecycle requests.
- [ ] Hold one session and keep a second session active. Check that the
  second still works, the first resumes in order and the client sends
  no pause or unpause requests.
- [ ] Keep the menu usable if one engine is slow or missing. Check two
  containers with the same name on different engines. Select each by
  keyboard and verify which engine received the exec request.

## Open choices

- How does the user choose the command to run? A container may have no shell.
- Which local endpoints should discovery try when both engines are present?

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
