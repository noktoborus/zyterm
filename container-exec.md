# Container sources: first release

## Decisions

- Offer interactive exec in running Docker and Podman containers only.
  Use the engine API directly. Leave container management and attach out.
- Keep HOLD local to the session. Stop reading the stream and apply the
  existing buffer limits. Resume reading on release. Never pause or resume
  the container.

## Source menu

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

## Checks

- [ ] Use a test server and a window test. Return mixed states, then stop
  one container and start another. Check the visible entries and selection.
- [ ] Stop a container between listing and exec. Check that the client
  sends no container lifecycle requests.
- [ ] Hold one session and keep a second session active. Check that the
  second still works, the first resumes in order and the client sends
  no pause or unpause requests.
- [ ] Run the engine checks in `tokio.md` by hand on Linux and Windows.
