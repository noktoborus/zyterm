# tmux panes

Open a local shell and run `tmux -CC new -s work`. Enable tmux control
mode in Terminal Features for a trusted shell. Each pane has its own
scrollback. Click a pane to focus it. Use the tmux button in the status
bar to choose a window or pane.

![Editor and sensor readings in two tmux panes](../screenshots/tmux.png)

To return to a detached session, run `tmux -CC attach -t work`.
See [tmux control mode](../architecture/tmux.md) for details.
