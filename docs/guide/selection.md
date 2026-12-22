# Selecting text

Double-click or double-tap to select a word. On an OSC 8 hyperlink this
selects the whole linked label. A third press selects the line. A fourth
selects the paragraph between blank lines. Shell marks do not split paragraphs.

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

A selection pauses reading from the source. Sending input or using a tmux
control clears it. Scroll with the wheel or swipe to review other rows.

### The pointer

A program that asks for the mouse gets every button of it, and what is on the
screen under one — a table, a column of numbers, a log with a prefix — is still
text somebody needs, so there are two ways past it.

| the left button, with | what a press does |
| --- | --- |
| nothing held | Begins a selection on the character the button went down on and grows it while the button is down. One press selects cell by cell, two a word or link, three a line, four a paragraph. |
| `shift` | Grows the selection that stands to the character pressed on. The half of the selection the press lands in is the end that moves, so it adds on either side and cuts back when the press is inside. |
| `ctrl` | Selects a rectangle rather than a run of text. Only a single press asks for one: a rectangle of words is not a thing to select. A single press on a link opens it, a press being no rectangle. |
| `ctrl+shift` | Turns the mouse grab the other way for as long as it is held, so a press selects a run of text in a program that is reading the mouse — and reports to that program while it is not. |
| `ctrl+shift+alt` | Selects a rectangle in a program that is reading the mouse. The press is not reported at all, whichever way the grab stands. |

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

`Shift` and a press work on the selection that stands rather than turning it
over: the mark of where it begins jumps to the end further from the press, and
the selection runs from there to the press. So a press to the left of a
selection made rightwards grows it leftwards and keeps everything it had, and a
press inside it cuts that side back. Which end is further is asked again on
every press, and it adds characters whatever the selection was picked out by.
