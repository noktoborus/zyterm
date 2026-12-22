# Selecting text

A single click sets the anchor for a drag. Double-click or double-tap to select
a word or OSC 8 link. Three presses select the
wrapped logical line, and four select the paragraph between blank lines. Shell
marks do not split paragraphs. Line and paragraph selection are always linear.

Drag the top or bottom handle to adjust either end. Hold the pointer or finger
near the top or bottom to scroll while dragging. The handles bend at the
screen edges. A click or tap inside keeps the selection. Press outside or
use Escape to clear it. Hold a finger still to open the context menu.

![Selection handles and the action panel](../screenshots/selection.png)

The panel appears on the side farther from the handles. For a rectangle, it sits
beside the edge with more room and stops at the terminal edge. It hides while
you drag a handle. From top to bottom,
its buttons paste the selection directly, copy it to the clipboard and
toggle rectangular selection. Paste clears the selection. Copy keeps it.
Use *Selection actions* in settings to hide the panel.

A selection pauses reading from the source and suspends mouse capture. Sending
input or using a tmux control clears it. Scroll with the wheel or swipe to
review other rows. While capture is active, touch acts as pointer input.

### The pointer

Hold `Ctrl+Shift` to start selecting while a program captures the mouse.
Once the selection appears you can release the keys.

| the left button, with | what a press does |
| --- | --- |
| nothing held | Begins a selection on the character the button went down on and grows it while the button is down. |
| `shift` | Extends the nearest end of the selection. If both ends are equally near, extends the last active end. |
| `ctrl` | Starts a new rectangle. A single click on a link opens it. |
| `ctrl+shift` | Bypasses mouse capture for the gesture. Starts a block, or toggles an existing shape and extends it once. |

| | what it does |
| --- | --- |
| the right button, held and moved | scrolls the page |
| the right button, released in place | opens the menu |
| the middle button | pastes the platform selection |
| swipe with one finger | scrolls like the mouse wheel, including while text is selected |

A selection takes the whole of the character at each end: the one the button
went down on and the one the pointer stands on. It begins where the button went
down and not where the drag was noticed a few points later, and it keeps the
first character whichever way it is dragged — the same two cells give the same
text left to right and right to left.

Hold `Shift` and click once to move the nearest end to a cell. Click twice
for a word or link, three times for a logical line, or four for a paragraph.
Dragging keeps that unit. On a tie, the last active end moves.

In a rectangle, click beside a side to move only that side. A click inside
or diagonally outside moves the nearest corner. Each axis is independent.
Handles can cross and always move by cells.
