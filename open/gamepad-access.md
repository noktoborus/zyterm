# Gamepad Access

Use the D-pad to reach explicit mouse targets in the terminal, including
the alternate screen. Share those targets with AccessKit. The first
release covers only OSC 8 links and OSC 22 pointer shapes.

## First release

- [ ] Use the visible OSC 8 link cells in the terminal snapshot. Keep
  each link's text and visible spans. Skip hidden text and empty spans.
  Do not guess links or buttons from text, colour or borders.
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
  session switches. A shape alone must never trigger activation.

## Later questions

- Can a TUI supply its own roles, bounds and actions through AccessKit
  or a library such as Molerat? Check how to bind a tree to a session
  and what works over SSH or serial. Keep panel navigation separate.
- Explore scanning one cell at a time when mouse motion without a
  pressed button is enabled (DECSET 1003). Try stopping on a change
  in the cell under the pointer or a requested shape change. Measure
  missed targets and false stops with delayed and unrelated updates.
  There is no event ID tying an update to a move. Never click to probe.
