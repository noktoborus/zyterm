# Gamepad Access

Use the D-pad to reach explicit mouse targets in the terminal, including
the alternate screen. Share those targets with AccessKit. The first
release covers only OSC 8 links and OSC 22 pointer shapes.

## Scope for all releases

Use only targets declared by a protocol, a bound application or zyterm.
Use geometry to choose among known targets. Never infer a target from
screen contents or the timing of a cell update or pointer shape change.
Mouse motion alone gives no information about what can be clicked.

## First release

- [ ] Use the visible OSC 8 link cells in the terminal snapshot. Keep
  each link's text and visible spans. Skip hidden text and empty spans.
- [ ] Let the D-pad move focus to the nearest visible link in the chosen
  direction. Keep focus when there is no next link. Confirm uses the
  existing link action and its safety checks. Leaving Gamepad Access
  restores terminal input. Moving focus alone never opens a link.
- [ ] Expose the same links as AccessKit Link nodes under the terminal.
  Give each a stable ID, an accessible name and bounds in window space.
  Handle focus and activation through the same actions as the gamepad.
  Keep navigation available when AccessKit is off.
- [ ] Handle basic OSC 22 shape names and reset in the terminal. Apply
  the requested shape over the terminal in egui. Keep each session's
  shape separate. Define which shape wins over a hovered OSC 8 link.
  Ignore unknown names. Leave shape queries and the stack for later.

OSC 22 sets the pointer shape. It gives no position, size, role or
action. It creates no AccessKit node or D-pad target. A shape change
can arrive without any cell changing. Never wait for OSC 22 after a move.

## Checks

- [ ] Feed split OSC sequences with BEL and ST endings. Check OSC 8
  open and close, repeated URLs, wrapped links and wide characters.
  Check OSC 22 pointer, default, empty reset and unknown names.
- [ ] In egui_kittest, send D-pad actions on both screens. Check all
  four directions, no targets, one target, confirm and exit. Check that
  handled input does not reach the shell. Run without an X11 server.
- [ ] Inspect AccessKit names, bounds, focus and actions. Verify one
  activation per request. Keep IDs stable across unchanged frames.
  After scroll, resize, redraw or screen switch, remove stale targets.
  A stale action must never open a different link.
- [ ] Check the egui cursor after a shape change without a redraw of
  terminal cells. Test link hover, pointer exit, terminal reset and
  session switches. Replay an unrelated cell update and a delayed shape
  change after a move. Neither may add a target, move focus or click.

## Later questions

- Can a TUI supply its own roles, bounds and actions through AccessKit
  or a library such as Molerat? Check how to bind a tree to a session
  and what works over SSH or serial. Compare local AT-SPI with explicit
  updates over the terminal stream. Use only declared actions. Check
  that a tree from another session cannot control the active one.

## Candidates after the first release

Try these two first. Both can work without new TUI protocols.

- Virtual mouse. Move one cell per D-pad press. Try faster repeats on
  hold and free movement with the stick. Highlight the current cell.
  Use the existing mouse input path for three buttons, drag and scroll.
  Check that leaving the mode or losing the gamepad releases held buttons.
- Window controls. Test spatial navigation with the bounds and actions
  exposed to AccessKit. Cover source selection, settings, tabs, panes,
  history search, scripts and an on-screen keyboard. Check focus return
  and make sure window commands never reach the terminal.

### Other options without screen heuristics

- Navigate tmux panes and windows using control mode. In the main screen,
  try OSC 133 command and output boundaries and OSC 7 for the current
  directory. Treat these as navigation aids, not mouse buttons.
- Try optional vibration for target changes, screen edges, OSC 22 shape
  changes, BEL and disconnects. Check that repeated events stay tolerable.
- Let users bind buttons to Escape, Enter, Tab, Ctrl+C, Ctrl+D, F1 through
  F12, custom sequences or scripts. Check for conflicts with navigation.
- Record which TUI programs emit OSC 8 links, request OSC 22 shapes or
  react to motion under DECSET 1003. Check what survives tmux and SSH.
