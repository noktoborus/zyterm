# tmux control mode

- When tmux disconnects, ZYTerm keeps writing control commands to standard
  input. The shell receives them. Stop sending commands on disconnect.
  Check that queued commands cannot reach the shell either.
- Some versions of tmux exit as soon as they start. Identify the affected
  versions and find out why they exit.
- File send and receive scripts fail while `tmux -CC` is active. Make both
  directions work in control mode.

See [window size on user input](closed/tmux-window-size.md).
