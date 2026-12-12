# Child processes on window close

## Decision

Keep cleanup per console and per script. The reasons and limits are in
`ARCHITECTURE.md`, “The way out”. No new process monitor is needed.

## Checks

- On Linux, close a window with a shell and a child in its process group.
  Check that both stop. Repeat with a child in a new session. Record whether
  it survives and stop it after the test.
- On Windows, check the console cases in `windows-console.md`. Start a
  detached child from a script. Check that closing the window ends the
  processes in the script's job.
- On both systems, keep a second, independently started window open.
  Check that its programs keep running.
