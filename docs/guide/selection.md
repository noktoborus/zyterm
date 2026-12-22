# Selecting text

## Start a selection

Drag with the left mouse button to select text. A single click without a
drag sets an anchor for a later Shift-click. On a touch screen, start with
a double-tap. Swipe with one finger to scroll.

| Clicks or taps | What is selected | Shape |
| --- | --- | --- |
| One mouse drag | Cells, including both ends | Linear or rectangular |
| Two | A word or the whole label of an OSC 8 link | Linear or rectangular |
| Three | A logical line, including all its soft wraps | Linear |
| Four | A paragraph between blank lines | Linear |

Shell marks do not split paragraphs. Drag after a mouse press to keep
selecting by the same unit. For example, double-click and drag to select
whole words. Drag a handle for finer control.

## Mouse modifiers

| Left button | With no selection | With a selection |
| --- | --- | --- |
| Drag | Start a linear selection | Start a new linear selection |
| Ctrl + drag | Start a rectangle | Start a new rectangle |
| Shift + click or drag | Select from the last anchor, if any | Move the nearest end and keep the shape |
| Ctrl + Shift + click or drag | Start a rectangle | Switch shape once and move the nearest end |

A single Ctrl-click on a link opens it. With Shift held, the click count
chooses the same units as above. Three or four clicks always give a linear
selection, even when extending a rectangle.

If a program captures the mouse, it also receives touch as pointer input.
Shift alone leaves capture in place. Hold Ctrl+Shift to start a selection.
Once it appears, release the keys. Capture stays suspended until you clear
the selection.

## Choose a boundary

Shift-click before or after a linear selection to extend it. Click inside
with Shift to shorten it. Distance follows the text across rows. On a tie,
the end you moved last moves again.

For example, start each time with `12[345678]90`. Brackets mark the selection.

| Shift-click | Result |
| --- | --- |
| `1` | `[12345678]90` |
| `5` | `1234[5678]90` |
| `7` | `12[34567]890` |
| `0` | `12[34567890]` |

For a rectangle, Shift-click directly to the left or right to change only
the width. Click directly above or below with Shift to change only the
height. Inside the rectangle or diagonally outside it, each axis chooses
the nearest edge. The opposite corner stays fixed throughout the drag.

## Handles and actions

Drag either handle with a finger or mouse to move by cells. Handles can
cross, including on just one axis of a rectangle. Hold near the top or
bottom to scroll. The handles bend inward at the screen edges.

![Selection handles and the action panel](../screenshots/selection.png)

The panel appears on the side farther from the handles. For a rectangle, it sits
beside the edge with more room and stops at the terminal edge. It hides while
you drag to select text or move either handle. It returns on release if
text is still selected. From top to bottom,
its buttons paste the selection directly, copy it to the clipboard, select a zone,
toggle rectangular selection, and cancel the selection. The toggle appears
only when the selection spans several rows. Paste clears the selection.
Copy keeps it.

The zone button uses the cell where you started the selection. With OSC 133
shell marks, it selects the whole command (prompt arrow) or its output
(text lines). Elsewhere it selects the whole terminal, including scrollback
(window icon). Each action switches to linear selection.
Use *Selection actions* in settings to hide the panel.

Right-click or hold a finger still to open the context menu. Drag with
the right button to scroll. Middle-click to paste the primary selection.

A selection pauses reading from the source. Scroll with the wheel or swipe
to review other rows. A plain click or tap inside keeps the selection.
Click or tap outside, press Escape, send input or use a tmux control to
clear it and resume reading.
