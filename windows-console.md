# Windows console

## Process exit

ZYTerm can still show a program as running after it exits. Check whether
ConPTY keeps the output pipe open after the child exits.

## Ctrl+Z stops input

Reported on Windows. The program and the need for Enter are unknown.

| Path | What the code does |
|---|---|
| Local console | For an unbound Ctrl+Z, `App::encode_terminal_key` calls `zyt_term::encode_key`. `encode_char` produces `0x1a`. |
| [WezTerm](https://github.com/wezterm/wezterm/blob/main/wezterm-input-types/src/lib.rs#L2250-L2280) | The classic Ctrl mapping also sends `0x1a`. |
| [Windows Terminal](https://github.com/microsoft/terminal/blob/main/src/terminal/input/terminalInput.cpp#L231) | In Win32 input mode it can send a key event. The [host](https://github.com/microsoft/terminal/blob/main/src/terminal/parser/InputStateMachineEngine.cpp#L138-L225) also maps plain `0x1a` back to Ctrl+Z. |

Keep Ctrl+Z available. [PSReadLine](https://learn.microsoft.com/en-us/powershell/module/psreadline/about/about_psreadline_functions#undo)
uses it for Undo in Windows mode. A program that uses
[CRT text input](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/read)
can read it as EOF. This alone does not close the PTY.

Check two paths in `crates/zyt-pty/src/lib.rs` on Windows:

- The reader calls `reap` only after it leaves the read loop. A blocked
  read can hide a child exit. Check child status while the read is pending.
- The writer exits silently on a write or flush error. A live child can
  then lose all further input. Record the first error and the child status.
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
