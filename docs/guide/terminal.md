# Terminal

The operating system commands the terminal answers. The *Terminal Features* settings
decide which of them are honoured; a sequence they refuse is dropped without an
answer, so a program asking for more than it may have is left waiting for
nothing.

| sequence | what it says | how it is answered |
| --- | --- | --- |
| `OSC-0`, `OSC-2` | the window title | The window wears it while *Window title* is honoured. A program that resets it gives the window the name of the application back. |
| `OSC-4`, `OSC-10`, `OSC-11`, `OSC-12` | the colours a program paints itself in | `4` paints over one entry of the 256 colour table, `10` and `11` move the default pair, `12` names the cursor. All four behind *Palette*, and `104`, `110`, `111` and `112` give a colour back. A colour is read as `rgb:rr/gg/bb` or `#rrggbb`, never as a name. |
| `OSC-7` | the working directory | It becomes the directory of the process, which is where the file dialog and a transfer start, while *Working directory* is honoured. It starts honoured for trusted output and refused for the rest, because it moves this window on the word of the far side. |
| `OSC-8` | a hyperlink | Drawn as a link while *Links* is honoured. `ctrl` and the left button open it; the button alone is a press on the text it is drawn over, because what the far side printed must not open anything on one click. The right button opens its menu whatever is held. A link to a file of this machine opens the menu of that file instead of the browser while *Local links* is on. |
| `OSC-9` | a notification with a text | Handed to the desktop while *Notification* is honoured. The heading is the name of the application, since the sequence carries none. |
| `OSC-9;4` | how far along a program is | A bar left of the status bar while *Progress* is honoured, and the taskbar on Windows. All five states are read; a share above a hundred is brought back to it. |
| `OSC-52` | the clipboard | Four settings rather than a switch, from refusing everything to copy and paste. Reading the clipboard is answered from what the program stored itself at the setting between them. |
| `OSC-133` | the marks around a prompt and a command | `A`, `B`, `C` and `D` with the exit code. What stands between `B` and `C` is the command, which is what fills the history. Honoured behind *Shell marks*. |
| `OSC-777` | a notification with a heading | Handed to the desktop while *Notification with a heading* is honoured. Only the `notify` form is read. |
| `CSI-?2031h` | the program wants to hear when the theme turns dark or light | `CSI ? 997 ; 1 n` for dark and `CSI ? 997 ; 2 n` for light, sent when the theme of the window changes, until `CSI ? 2031 l` or a reset. `CSI ? 996 n` asks for the theme as it stands. No setting holds it back: the colours of the page are answered to every program too. Claude Code with the theme `auto` follows the window by it. |
| `DCS-1000p` | tmux control mode starts | The panes of tmux are shown as terminals of the window while *tmux control mode* is honoured, for a device as for a console (`docs/architecture/tmux.md`). |

`assets/osc` holds a script per sequence, played once from a console, so what a
switch does can be seen.

See [selection and pointer controls](selection.md).

### The plates

| plate | raised by | what it shows |
| --- | --- | --- |
| the times | the pointer on the connection | when the input stopped, when the answer began and ended, and how much it carried |
| the selection | a selection standing | how many columns, lines and characters it covers |
| the signals | the button at the head of the line controls | a track per line and per direction of the data |
| what the session may ask for | the pointer on the sign of trust | one row per operating system command this session is allowed, named as the settings name it |

The size on the plate of the times is of that answer and not of the session,
because the question it settles is whether the device said as much as it was
supposed to.

The plate of the sign of trust lists what is honoured and leaves out what is
refused: the question a sign of trust raises is what a guest may do. The right
button leaves it standing, since the left one is the switch of trust itself.

### The rest of the terminal

| | |
| --- | --- |
| a command of several lines | a window with a field that grows and the button that sends: a loop, a here-document or a configuration stands whole before any of it is typed into the device. A switch beside that button reads the caret notation of control codes, so a block may end in an interrupt or in the end of input. With it on, the block is closed by what is written in it and by nothing else: the `^M` that runs the last line is written there or it is not sent. Which way that switch stands is remembered for the port or console it was turned on. The whole of it goes into the history of that source, marked there as having been sent that way, and typed back the same way |
| search | over the screen and the scrollback: four ways of reading the query, case and highlight switches, the current match as the selection |
| scrollback | a memory budget rather than a line count, because a row costs the full width of the window; a change takes hold without a restart |
| palettes | the Alacritty colour format, read from `themes/` of the configuration, one for the dark mode and one for the light; `assets/themes` holds two examples |
| fonts | system fonts for the terminal and interface, with a small font for interface icons |
| tmux control mode | `tmux -CC` on a console or a line shows the panes of the current window side by side, each a terminal with a scrollback of its own, takes the keys and follows the size of the window; the session stays on its server after `detach`. The button right of the source names the window or pane shown and opens the menu of tmux: sessions, windows and their panes to switch to, renaming a window, a new window, closing one, detaching; the keys of tmux after `ctrl+b` do the same and more, with a plate of what can be pressed next; a window not shown that rang a bell or asked for a notification is marked there and counted on the button. History above the screen is loaded from tmux on demand, and on a slow line a pane that falls behind may be paused, `RX` saying how far behind and a gap where output was skipped. The tmux on the other end has to be 3.0 or later. On Windows the package carries the ConPTY that lets a console run it (`docs/architecture/tmux.md`) |

A run of NUL bytes is drawn as a block — a red frame, the colours of the cell
exchanged, a mark, and `×` with the count where the run was longer than one
byte. A standard terminal drops the byte, so a device that went quiet in the
middle of a word leaves nothing behind anywhere else, and that nothing is what
somebody watching a line came to see. The mark is drawn by the window rather
than taken from a font, the way Firefox draws the character no font carries, so
it is the same on every machine; the count is text, because digits have to read
as part of the line. `assets/terminal/nul.sh` puts every case of it on the
screen, and `assets/terminal/random.sh` fills the page with characters instead —
which is where a box says nothing in the chain of fonts carries one.
