# Selection gestures

Implemented in `6762613`. The user guide is `docs/guide/selection.md` on main.

- Shift extends the nearest end. Ties use the last active end.
- Ctrl starts a rectangle. Ctrl+Shift bypasses capture and starts a
  rectangle or switches shape once while extending an existing selection.
- Click count chooses cells, words or OSC 8 labels, logical lines, then
  paragraphs. Lines and paragraphs always use a linear range.
- Rectangles choose each axis separately. A side drag keeps the other
  dimension fixed. Handles move by cells and can cross on either axis.
- Captured touch acts as a pointer. Active selection suspends capture.

Handles replaced the optional corner marks in `1417f9b`. See also
[edge scrolling](selection-drag-scrolling.md) and
[panel placement](selection-panel-position.md).
