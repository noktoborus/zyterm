# The terminal

- `?2048`: the terminal tells a program its size in the stream of bytes
  (`CSI ? 2048 h`; `CSI 48 ; rows ; columns ; height ; width t` at once and on
  each change). For a serial line, which has no `SIGWINCH`. `alacritty_terminal`
  does not know it; the screen may answer for it. Not checked.
- DECREQTPARM (`CSI x`) answered with the parameters of the port.
