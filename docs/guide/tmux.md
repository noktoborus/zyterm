# tmux panes

Open a local shell and run `tmux -CC new -s work`. Enable tmux control
mode in Terminal Features for a trusted shell. Each pane has its own
scrollback. Click a pane to focus it. Use the tmux button in the status
bar to choose a window or pane.

![Editor and sensor readings in two tmux panes](../screenshots/tmux.png)

To return to a detached session, run `tmux -CC attach -t work`.
See [tmux control mode](../architecture/tmux.md) for details.

## Sharing a window between clients

Another client may leave the tmux window smaller or larger than the local
grid. Switching back to Zyterm leaves that size in place. Resizing a
background window only updates its local grid.

When the sizes differ, the first left click or touch anywhere in the
terminal requests the local size. The entire gesture is consumed, including
a drag or release. Click or tap again to interact with the new layout.

Typing, pasting and mouse events sent to a program also request the local
size. Input waits for tmux to answer. Local scrolling, pointer motion that
stays in Zyterm, scripts and automatic replies do not request a resize.
Switching windows or panes, resizing the active window or changing the font
also updates the size. The server's `window-size` policy still applies.
