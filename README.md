# ZYTerm

GUI terminal for serial ports, local shells and running containers. Linux and Windows.

## Goals

- A terminal that stays quick and answers at once on a small Linux machine. A
  Raspberry Pi 4 is what it is measured against, not a desktop.
- Take the awkwardness out of working in a TUI program, which is what a device
  at the end of a serial line usually puts in front of a person.
- A better interactive session than a plain terminal gives, on this machine and
  on the one at the far end.
- An accessible terminal: one a screen reader can read. The widgets and the
  menus are named for one now; what the terminal shows is not given to it yet.

Version 1.0.0, the first release.

## Keys

| key | what it does |
| --- | --- |
| `ctrl+shift+o` | show the menu of the sources; nothing is disconnected until one is chosen |
| `ctrl+shift+n` | another window on the same console, as a new process |
| `ctrl+shift+tab` | hand the keyboard between the terminal and the status bar |
| `ctrl+shift+f` | search the screen and the scrollback; `Enter` steps up, `ctrl+f` down |
| `ctrl+shift+r` | the commands the shell marked, and the ones added by hand |
| `ctrl+shift+enter` | a plate for a command of several lines; `ctrl+enter` or its button sends it, `esc` drops it. The switch beside that button sends `^C`, `^[` and the rest of the caret notation as the codes they stand for |
| `ctrl+shift+c` / `v` | copy, paste |
| `ctrl+shift+arrows` | pick out a block from where the cursor stands; let the keys go and it stays. Held against the left or the right edge it goes on widening from the other side |
| `ctrl+shift+home` / `end` | take the block to the start or the end of the row its edge stands on |
| `esc` | leave the selection; that press alone does not reach the device |
| `Copy`, `Cut`, `Paste` | a keyboard that has keys of its own for them copies and pastes with them; nothing is sent to the device |
| `ctrl+shift` held | take the mouse from a program reading it, or hand it back |
| `shift` + wheel | scroll a screen at a time |
| `ctrl` + wheel | the font of the terminal a size larger or smaller; kept in the settings |

`ctrl+f` stays free, so `^F` still reaches the device, and `ctrl+c` is `^C` as
it has to be — copying is the one with `shift`. Bindings, contexts and sequences
are YAML in the config directory, and every command is in the palette.

## Sources

Serial ports and local consoles are one list: a menu of plates showing the path
or the program, the name of the device, and when it was last opened. Typing
searches it by either. It is ordered by last use, read again once a second while
it stands, and ports the process cannot open are counted but not listed.

A port is its path: one that is lost is opened again at the same path, and two
ports of one USB device are two entries, each named by its interface when the
device names it. Unplugging releases the handle at once, so the kernel can give
a device that comes back its old number.
The loss and the return of a device are each a desktop notification.

### A native plugin

Enable a trusted Rust source in settings.yaml and choose it in the
source menu. A plugin runs inside ZYTerm with the same access to files
and memory. See [opening a fixed source](docs/plugins.md#opening-a-fixed-source)
and [finding targets](docs/plugins.md#finding-targets).

### A container

Open the source menu and choose a running Docker or Podman container.
The engine appears beside the name. The same form as for SSH asks for
`command` each time. Enter a program and its arguments, such as
`/bin/sh` or `python -i`. Quotes group arguments. The command runs directly
inside the container with a TTY. The window reports its exit code.

See [local endpoints](docs/sources.md#container-discovery).

### A console

| | |
| --- | --- |
| the command line | split the way a shell splits it and run without one, so `ssh -p 2222 host` is a program and three words |
| where it is kept | a file under `consoles/`, named by an id renaming does not touch |
| the directory | it may name the one it starts in |
| starting again | it may be told to, when its program ends with code 0 |
| a value it has no answer for | asked before it opens — `ssh {remote_host}` — and kept per source, so the same board is `Enter` and another one is the difference typed over it |
| any other end, or a source that cannot be opened at all | connect again, choose another, or close; the output stays on the screen while it asks |

### The controls of a line

| | the left button | the right button |
| --- | --- | --- |
| `BRK` | holds the line in the break condition | — |
| `HOLD` | stops the source being read | — |
| `RTS`, `DTR` | flips the level and sets the line by hand | who drives the line, the driver or the hand: one list per line, opened on the mode that line is on |
| the plate of the signals | the pointer resting on it raises the plate at the foot; a press pins it at the foot, the next at the head, the third takes it down | the same |

The letters stand pressed while the line is driven from here, and their colour
is what the line is doing. The palette carries each as a command — *toggle
BREAK*, *toggle HOLD*, *toggle the plate of the signals* — because a line
watched while both hands are typing cannot be a line watched by holding a
pointer still.

A break is a state and not a key: it lasts until it is let go, which is what a
device reading a break as a request for attention waits for. It leads the row
because a held break is a line carrying no byte at all, and that is what
explains every reading beside it going quiet.

Which level holds a board in reset is a fact about that board, so the direction
is said once and written down for the device, and a press is then a press; a
line already held is held the other way as soon as the other direction is
picked. A forced level and a held break are put back on the line every time the
port opens, so a board held in reset stays in reset across a replug, across a
disconnect and across a restart of this program. Left to the driver, nothing is
written to the line at all.

`HOLD` asks for the state the read buffer reaches by itself when a window cannot
keep up. A selection standing on the page asks for the same thing without being
asked: a page that moves under a selection cannot be picked out, so what arrives
waits until the selection goes and then reaches the page in the order it came.
Where the bytes wait depends on the source.

| source | where they gather | what the device is told |
| --- | --- | --- |
| a port with flow control | the driver | to wait: `RTS` on the plate falls for exactly as long |
| a port without it | what the driver cannot hold is lost | nothing |
| a container | the stream of this command | nothing. Other sessions keep running |
| a console | the pipe of its pseudo terminal | nothing; its program waits at its next write |

Consoles and containers have no modem lines. Their `HOLD` button sits beside
the statistics button.

### The plate of the signals

One button at the head of the line controls raises it over the terminal. It is a
button of its own because every letter beside it is worked, and a plate that
rose from them would rise every time one was pressed.

| row | what it shows |
| --- | --- |
| one per line | filled where the signal stood and empty where it did not, what this side drives above what the device does |
| one per direction of the data | the same, so a line that went quiet is read against the handshake beside it |
| the two queues of the driver | as tall a share of their row as the queue is of the fullest it has been seen, which is the only way to know how much fits, since nothing asks the driver that |

It answers the one question a serial line always raises — did it go quiet by
itself, or did a signal stop it — which a row of letters saying what is true
*now* never could. Which edge it stands against is chosen with the button: the
foot, then the head. One bar is
one reading of the lines, so how far back the plate reaches follows how often
they are read, and the span is written under it.

It stands for a console as well, and a console shows what a console has: how
much it said and when, how much was typed into it, and the hold that stands
while what it said has not been taken.

Which letters a device shows is its own setting, and the plate draws the same
set: the row and the tracks are the same signals read two ways. Six of the eight
stand to begin with — a `DCD` tied high by an adapter and an `RI` wired to
nothing are noise in a row read at a glance and flat tracks in a picture read
for the one that is not flat, so a device that uses them says so. `RTS` and
`DTR` say their level, who drives them, and what their two buttons do.

### What one port is asked

| setting | what it answers |
| --- | --- |
| empty the driver buffers as the port opens | a session does not begin in the middle of a sentence nobody asked for |
| `HUP` | whether the driver drops `DTR` and `RTS` as the port closes, which is how a device is told the session ended: a modem hangs up, a board wired to reset restarts. A `termios` flag, offered only where the platform has one; on Windows the lines on close are the driver's business and the setting is not drawn at all |
| how often the modem lines are read | every reading is a call into the driver on the thread that reads the port: a line watched closely is a line read less |

### Giving up on what is going out

`TX <n>` on the right of the bar is how many bytes have not left yet, and it is
a button: pressing it gives up on them. That is the way out of a paste nobody
meant to make on a line too slow to carry it, and the palette carries it as
*clear the queue of what is going to the line*. What reached the line is gone;
everything still in a buffer is emptied —

- what was pushed for the port,
- what the driver would not take,
- the queue of the driver,
- the answers the terminal owes a program,
- and a running transfer, which is stopped because otherwise it would fill the
  queue again on the next frame.

## Terminal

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
| `DCS-1000p` | tmux control mode starts | The panes of tmux are shown as terminals of the window while *tmux control mode* is honoured, for a device as for a console (`docs/tmux.md`). |

`assets/osc` holds a script per sequence, played once from a console, so what a
switch does can be seen.

### The pointer

A program that asks for the mouse gets every button of it, and what is on the
screen under one — a table, a column of numbers, a log with a prefix — is still
text somebody needs, so there are two ways past it.

| the left button, with | what a press does |
| --- | --- |
| nothing held | Begins a selection on the character the button went down on and grows it while the button is down. One press selects cell by cell, two a whole word, three a whole line. |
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
| hold one finger still | selects the word under it |
| tap with a selection | moves the nearer end to the tapped character |

One wide, translucent button appears at a visible edge when more text is
available. An arrow adds the row above or below. When the shell marks a
command and its output with OSC 133, the bracketed prompt selects the whole
command and the bracketed lines select its output. The button for a marked
region takes priority when its boundary is visible.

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

Picking out a selection is a mode: while it stands the pointer is the
selection's whatever a program asked for, the
counts stand on their plate, and the status bar carries a red mark beside the
sign of trust. It is left by `esc`, by anything sent to the device — a key, a
paste, the middle button — by a press on that mark, by a press on the plate, or
by a press in the terminal that selects nothing. A modifier pressed on its own
sends nothing, so it leaves the selection standing.

Both ends of a selection are marked in the grid while it is being picked out: a
corner laid into the cell it began in and another into the cell it is growing
into, pointing away from each other so the pair brackets what is taken. Which
corner each takes follows the block and not the order the ends were made in.
Outside the mode they are a setting, *Show the ends of a selection*.

The plate of the selection stands in the corner the growing end of the selection
is furthest from — the pointer of a drag, the caret of the keys — so it never
covers what is being taken, and it is laid on the cell grid of the terminal. It
moves only when the selection does. The counts are of the text the selection
would copy, so they agree with what the program at the other end of the
clipboard counts.

### The rest of the terminal

| | |
| --- | --- |
| a command of several lines | a window with a field that grows and the button that sends: a loop, a here-document or a configuration stands whole before any of it is typed into the device. A switch beside that button reads the caret notation of control codes, so a block may end in an interrupt or in the end of input. With it on, the block is closed by what is written in it and by nothing else: the `^M` that runs the last line is written there or it is not sent. Which way that switch stands is remembered for the port or console it was turned on. The whole of it goes into the history of that source, marked there as having been sent that way, and typed back the same way |
| search | over the screen and the scrollback: four ways of reading the query, case and highlight switches, the current match as the selection |
| scrollback | a memory budget rather than a line count, because a row costs the full width of the window; a change takes hold without a restart |
| palettes | the Alacritty colour format, read from `themes/` of the configuration, one for the dark mode and one for the light; `assets/themes` holds two examples |
| fonts | system fonts for the terminal and interface, with a small font for interface icons |
| tmux control mode | `tmux -CC` on a console or a line shows the panes of tmux one at a time, each a terminal with a scrollback of its own, takes the keys and follows the size of the window; the session stays on its server after `detach`. The button right of the source names the window or pane shown and opens the menu of tmux: sessions, windows and their panes to switch to, renaming a window, a new window, closing one, detaching; the keys of tmux after `ctrl+b` do the same and more, with a plate of what can be pressed next; a window not shown that rang a bell or asked for a notification is marked there and counted on the button. History above the screen is loaded from tmux on demand, and on a slow line a pane that falls behind may be paused, `RX` saying how far behind and a gap where output was skipped. The tmux on the other end has to be 3.0 or later. On Windows the package carries the ConPTY that lets a console run it (`docs/tmux.md`) |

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

## Files

| the menu of | what it offers |
| --- | --- |
| a link to a file of this machine, while *Local links* is on | open, open with, rename, move here, copy the address, the text or the contents, to the trash, delete |
| files dropped onto the window | hand them to a script that takes dropped files, insert the path of the first, insert what it holds, or pick another such script first |
| the context menu | pick a file from the dialog and type in what it holds, or pick a file or a directory and type its path in, quoted the way a shell reads it |
| a selection | save it into a file, *save and open as …*, *Add to the command history*; a selection that reads as a link has the menu of that link |

Every operation runs on a thread of its own and can be stopped, and the settings
decide which entries exist and which ask first. X11, Windows and macOS deliver
drops; Wayland does not.

A menu opened on a selection offers only what is about that selection: the
entries that write into the terminal are gone, and so are the entries of a
transfer, which is about a file of a machine and not about what is on the
screen.

Saving a selection:

```
entry chosen ──► the text is taken ──► dialog ──► a write task ──► the path
                 at once, so a program               │             ──► the clipboard
                 writing meanwhile cannot            │             ──► open with …
                 change what is saved         can be stopped
```

*save and open as …* hands the file to the program the desktop asks you to pick
— a page of a log is read in whatever reads a log best. Whether the path goes
into the clipboard is a setting. Nothing is said in the terminal about a save: a
plate over the output would cover the very thing that was worth saving, and the
path is what somebody does the next thing with — paste it into a command, into a
message, into the dialog of another program.

What an act came to is said on the desktop and not in the terminal: a file
written, copied, moved or removed, a picture copied, a program a transfer
started that ended. Each of them is one notification naming what it was about —
the path, how much went — because the act is over by then and the answer is read
beside whatever you are doing, while the terminal is where the output of the
device belongs.

*Add to the command history* puts the selection among the commands that list
offers. It is one file for every console and every port, because a line worth
keeping was worth keeping wherever it was read and is often to be typed into
another source. Every entry of the list carries *Remove* one step in, which
takes it out of the file it is kept in — the one of this source, or the shared
one.

## File transfer

A transfer is a script in Lua. It is handed the line of the session, a way to
ask you something and a way to start programs of its own; what it does with
them is its own.

| | |
| --- | --- |
| shipped | the shell transfer, the three modems, `cat`, a listing of the device, and `scp` both ways through the directory the device stands in |
| what one asks you | a window of its own: text, a switch, one of several, one picked from a list, any number of a list, a path picked from the file dialog — described by the script and drawn by the program |
| on the line | holds the keyboard, stands on a plate in the middle of the terminal saying where it is — the file, which of how many, the bytes — with the button that stops it, and counts as finished only once the last byte left the port |
| what it may start | programs with pipes it reads and writes itself, or handed straight to the line; all of them stop when it does |
| the panel | what runs and the file operations in one list, with the time each has been running and the button that stops it |

```
script ─┬──► it types what the device has to run     ─┐
        └──► it starts a program here, or carries    ─┤
             the bytes itself                         ▼
                            the line ──► the queue drains ──► done
                                          TX <n>, still cancellable
```

A script is a directory with a `Manifest.yaml` in it: the name you read, what
it needs picked, what it asks the connection for. Starting the program reads
those and nothing else, so a list of what can be done runs none of it.

A script may stand in four places, and the nearest to you wins: `scripts/` of
the configuration directory, which is where one of your own belongs, then your
own data directory, then the directories of the system, then beside the
program, which is what an unpacked archive runs. So a copy of yours stands in
for one shipped with the program. The settings name each, say where it came
from and open its directory.

What a script asks you is kept for that connection, that script and that form,
so the second file is one press. The switch in the window is what stops a form
from coming up, and *Reset form saving* in the settings puts every one of them
back to asking. A form about what the device holds right now — which file to
take off it — is never kept.

`shell-transfer` carries files to a device with nothing installed on it: a
plain shell on the far end and FISH on the wire, base64 or raw with `stty`,
chunks that each say where they belong, and the sums compared on both sides.
It asks the line where the device stands and works there, so nothing of it is
a path you type: what goes over lands in that directory, and what comes back
is picked out of what it holds.
`scripts/PROTOCOL.md` is the wire format and `scripts/README.md` is what each
shipped script needs on the device.

`zyt-script` runs one with no window anywhere — against a shell over pipes,
against a pseudo terminal, or against the standard channels — which is how a
script is written and checked:

```sh
zyt-script list
zyt-script run shell-transfer --direction send --pick ./image.itb \
    --line pty --command sh --answer digest=auto
```

## Release packages

The [releases](https://github.com/noktoborus/zyterm/releases) cover AMD64
(`x86_64`) and ARM64 (`aarch64`). On Windows, unpack the ZIP and keep the
ConPTY files beside `zyterm.exe`. On Linux, unpack the tar.gz or install
the DEB or RPM. Keep the `zyterm-plugins` directory beside the executable.

Run the `release` workflow by hand to get build artifacts. Pushing a
`v*` tag publishes all eight files. The DEB and RPM use the workspace
version from Cargo.toml.

## Build and run

```sh
make plugins
cargo run
```

Run `make plugins` before `cargo test --workspace` and after editing a plugin.

On Linux the build links `libudev` and `fontconfig`, so their development
packages are needed: `libudev-dev libfontconfig-dev` on Debian,
`systemd-devel fontconfig-devel` on Fedora.

The window is drawn through Vulkan, then OpenGL when Vulkan finds no graphics
chip (on Windows Direct3D 12 stands between them). The order is the key
`graphics` of `settings.yaml`, which the settings page does not show:
`[vulkan, opengl]`, `[opengl, vulkan]`, `[opengl]` or `[vulkan]`, and `dx12` on
Windows. An interface left out is never started. `WGPU_BACKEND` in the
environment stands in for the key.

| command | what it does |
| --- | --- |
| `make build` | release binaries and the [source plugins](docs/plugins.md#local-console) |
| `make build-pgo` | the same, profile guided, through `cargo-pgo` |
| `make install` | the binaries and source plugins from `make build`, the shipped scripts, desktop entry, file manager entries, icons and `osc133-bash.sh` under `/usr/local` |
| `make install-pgo` | install the output of `make build-pgo` |
| `make uninstall` | takes them back out |
| `make version VERSION=<x.y.z>` | sets the version of the workspace and refreshes `Cargo.lock` |

`PREFIX` and `DESTDIR` set the destination. Run the matching build before
installing. Keep the whole `zyterm-plugins` directory beside the executable when
moving a packaged installation.

The version is declared once, under `[workspace.package]`, and every path
dependency that names a crate of this workspace repeats it — ten lines, nine of
them a copy. `tools/version.sh` behind `make version` sets all ten and refreshes
`Cargo.lock` for the members alone. It commits nothing and tags nothing, and it
lists what still names the old version in a sentence rather than rewriting the
sentence.

The desktop entry and the icons are installed under the application identity,
`ru.styxheim.zyterm`, which is also the `app_id` the window carries. The two
have to agree or the desktop cannot tell that the window is this program. The
scripts go to `share/zyterm/scripts`, which is the directory of the machine;
yours go to the configuration directory and are found first.

Installing also puts *Open with ZYTerm* in the context menu of a file manager,
for a folder: an entry under `share/kio/servicemenus` for KDE, an extension
under `share/nautilus-python/extensions` for GNOME Files, and the folder mime
type on the desktop entry, which is what puts the program in the *Open With*
list of either. The window opens a shell in the folder. The GNOME extension
needs the `nautilus-python` package and does nothing without it; the rest works
on its own. `docs/desktop.md` is the chapter.

`zyterm <path>` is the same thing from a shell: the window starts in that
directory, or in the one the named file stands in.

```
make build-pgo: instrumented build ──► cargo test, the workload ──► llvm-profdata
                                  (allowed to fail)             │
                                  a red test still measured     ▼
                                  something              the binaries again
```

`llvm-profdata` comes from `rustup component add llvm-tools-preview`. To profile
the program itself rather than the tests:

| command | what it does |
| --- | --- |
| `cargo pgo run -- --bin zyterm` | runs the instrumented window |
| `cargo pgo optimize build -- --bin zyterm` | builds with what it left |
| `cargo pgo clean` | throws the profiles away |

`osc133-bash.sh` is installed because it is the only script meant to be kept:
sourcing it makes bash mark its commands, which is what fills the history. The
rest of `assets/osc` is played once from a console and run out of the source
tree.

## Configuration

Platform configuration directory, named by the application identity —
`~/.config/zyterm` on Linux, `styxheim\zyterm` under Known Folders on Windows:

| path | holds |
| --- | --- |
| `settings.yaml` | the interface, the performance settings, what a program may ask for |
| `consoles/` | one file per console, named by its identity |
| `lines/` | one file per port: line parameters, what it remembers |
| `history/` | commands a shell marked, one file per source, and `added.yaml` for the ones added by hand |
| `answers/` | values typed before a console was opened, one file per source |
| `scripts/` | transfer scripts of your own, a directory each, which stand in for the shipped ones |
| `forms/` | what a script was answered, one file per connection, script and form |
| `keymap.yaml` | key bindings, written on first start |
| `themes/` | terminal palettes in the Alacritty colour format |
| `file-dialog.yaml` | what the file dialog remembers |

A file this version cannot read is kept aside and the defaults are started from.
A key a file does not carry reads as the default of that setting, which is how a
setting added later reaches a file written without it.

## Workspace

| Crate | Purpose |
|---|---|
| `plugins/serial/serial-driver` | ports, line parameters, hot plug supervision |
| `plugins/console/ptry-driver` | local console |
| `crates/zyt-bytes` | the buffer of payload bytes between two threads |
| `crates/zyt-term` | terminal emulation over a byte stream |
| `crates/zyt-term-egui` | egui widget for the terminal |
| `crates/zyt-keymux` | key bindings, contexts, command registry |
| `crates/zyt-script` | transfer scripts in Lua: the engine, the host calls, the runner |
| `crates/zyt-files` | file operations on their own threads |
| `crates/zyt-config` | configuration directories and YAML files |

`experiments/*` are tools, not parts of the program:

| tool | the question it answers |
| --- | --- |
| `experiments/glyphs` | glyphs in the icon font |
| `experiments/keys` | what a terminal sends for a key |
| `experiments/flood` | what a terminal does as the bytes come faster |
| `experiments/pty-throttle` | what a terminal and a program do behind a slow serial line |

Each crate has its own README. `ARCHITECTURE.md` is the crates, the threads and
the data flow, and the index of `docs/`, a chapter per subject; `AGENTS.md` is
the rules the code follows.

## License

MIT, the whole workspace. `LICENSE` carries the text; every crate declares it
with `license.workspace = true`.
