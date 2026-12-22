# tmux window size on user input

Implemented in `64069f2`. See `docs/guide/tmux.md` on main.

A background resize stays local. Focus alone does not claim the size.
User input and window or pane selection restore the local grid. The first
left click or touch on a mismatched grid consumes the whole gesture.
Keyboard input waits for the server replies. Scripts and automatic
terminal replies do not start a resize.

A live check with two clients of different sizes remains pending.
