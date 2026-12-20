# Windows console

## Check on Windows

Run `cargo test -p ptry-driver --test windows_exit` with system ConPTY and
again with the release copies of `conpty.dll` and `OpenConsole.exe` beside
the test executable. Check the last line, exit code and forced shutdown.
Wine 11.0 required a test copy of `portable-pty` with cursor inheritance off.

## Ctrl+Z stops input

Reported with Codex in Docker on Windows. Check whether the client was
Windows `docker.exe` or Linux `docker` inside WSL.

### Docker CLI test

On Wine 11.0, run Windows Docker CLI 29.10.2 with `exec -it dummy codex`.
A local test server accepts the Engine API calls and records the input.
No container or Codex runs in this test. Both a direct ConPTY test and
`ptry-driver` with the cursor workaround above gave the same result.

| Input | Server received | Output still arrived |
| --- | --- | --- |
| A then Q | A then Q | Yes |
| Ctrl+Z then Q | EOF before Q, without Enter | Yes |

[Go console input](https://go.dev/src/internal/poll/fd_windows.go)
treats a leading `0x1a` as EOF. The
[Docker client](https://github.com/docker/cli/blob/v29.10.2/cli/command/container/hijack.go)
closes the write side when input copying ends. The session was still
running with no bytes queued in `ptry-driver`.

Repeat on Windows with the real Engine. Compare the same session through
a Linux Docker client in WSL. If Ctrl+Z reaches Unix Codex, it can suspend
itself with SIGTSTP. Check for a shell prompt and try `fg` in that shell.

### Other input paths

| Path | What the code does |
|---|---|
| Local console | For an unbound Ctrl+Z, `App::encode_terminal_key` calls `zyt_term::encode_key`. `encode_char` produces `0x1a`. |
| [WezTerm](https://github.com/wezterm/wezterm/blob/main/wezterm-input-types/src/lib.rs#L2250-L2280) | The classic Ctrl mapping also sends `0x1a`. |
| [Windows Terminal](https://github.com/microsoft/terminal/blob/main/src/terminal/input/terminalInput.cpp#L231) | In Win32 input mode it can send a key event. The [host](https://github.com/microsoft/terminal/blob/main/src/terminal/parser/InputStateMachineEngine.cpp#L138-L225) also maps plain `0x1a` back to Ctrl+Z. |

Keep Ctrl+Z available. [PSReadLine](https://learn.microsoft.com/en-us/powershell/module/psreadline/about/about_psreadline_functions#undo)
uses it for Undo in Windows mode. A program that uses
[CRT text input](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/read)
can read it as EOF. This alone does not close the PTY.

On Wine 11.0, after Ctrl+Z and Enter, two calls to `_read` returned zero.
`ReadFile` on the same handle then read the next line. Check which API
the affected program uses.

The writer in `plugins/console/ptry-driver/src/lib.rs` exits silently on a write or flush
error. If the child is still alive, record the first error and child status.
Do not log input bytes.

## Reproduce on Windows

1. Run the same program in ZYTerm and Windows Terminal. Try Ctrl+Z alone
   and Ctrl+Z followed by Enter in separate sessions. Check the next line.
2. In PSReadLine Windows mode, type text, undo it and run `echo ok`.
3. Run Python in the shell. At an empty prompt press Ctrl+Z then Enter.
   After Python exits, run `echo ok` in the shell.
4. Start Python as the direct child. Compare Ctrl+Z then Enter with
   `exit()`. Both should end the session after the last output is read.
   If both leave it open, investigate process exit first.
