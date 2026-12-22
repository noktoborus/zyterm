# Architecture

This file is the map: the crates, the threads, the path the bytes take, and
where each subject is written down. See the [documentation index](../README.md).

| chapter | subject |
| --- | --- |
| [data-path](data-path.md) | read buffer, frames and idle cost |
| [ports](ports.md) | port state machine, what this side drives on a line |
| [terminal](terminal.md) | emulation, rendering, fonts, themes |
| [sources](sources.md) | containers, ports and consoles, what is remembered, command history |
| [plugins](plugins.md) | native source ABI and standalone runner |
| [ui](ui.md) | main area, selection, the menu, settings, the debug window, what a screen reader reads |
| [signals](signals.md) | the plate of the times and the plate of the signals |
| [transfer](transfer.md) | file transfer, the panel of what runs, files |
| [scripts](scripts.md) | transfer scripts: the engine, where they are found, how one is stopped |
| [osc](osc.md) | what a program can ask for, trust, the bell |
| [tmux](tmux.md) | tmux control mode: the panes of tmux as terminals of the window |
| [desktop](../development/desktop.md) | the icon of the executable, the item a file manager shows |
| [config-only](../reference/config-only.md) | settings kept in the configuration file and shown on no page |
| [journal](../development/journal.md) | the journals of debugging: the line, the messages |
| [tools](../development/tools.md) | the tools to read, measure, check and test the code |
| the branch `plans` | work that is put off, one file a subject |
| [Workspace](workspace.md) | Packages and experiments |
| [Line and screen](flow.md) | Ownership and screen updates |

## Crates

```
zyterm (binary: eframe, rust-i18n, dark-light, egui-file-dialog,
          arboard (only its feature for Wayland, under egui-winit),
          egui-plate-menu (git, egui + nucleo-matcher),
          fontconfig (linux), fontdb (windows),
          sys-locale, memmap2)
├── zyt-term      alacritty_terminal
├── zyt-term-egui egui + zyt-term
├── zyt-keymux    serde_yaml_ng + nucleo-matcher
├── zyt-script    mlua + Tokio
├── zyt-files     trash + mime_guess
├── zyt-config    directories + serde_yaml_ng
├── zyt-tmux      memchr: the protocol of tmux control mode
└── zyt-bytes     payload buffer, optional Tokio waits

Source libraries
├── console       ptry-driver, portable-pty
├── containers    Bollard
└── serial        serial-driver, libc (Linux), serialport (Windows)
```

No library crate depends on another, except `zyt-term-egui`, which renders
`zyt-term`, and the three that carry payload — `serial-driver`, `ptry-driver`,
`zyt-script` — which share its buffer, `zyt-bytes`. The host and the plugins compile the same value definitions for
line controls and the same shell resolver. The UI uses `zyterm::line`.
Device access and PTY workers stay in the plugins. The normal host
dependency graph excludes both driver crates. What a caller has to know about a crate is in its own README.
`egui-plate-menu` is a project of its own, https://github.com/noktoborus/egui-plate-menu,
shared with other applications and taken at one commit (`RULE plate_menu.shared`).

## Threads

```
ui thread        draws, reads settings, owns Session: the source, the scripts
screen           one per window: owns the terminal and tmux, feeds them
port worker      one per open port: opens, reads, writes, polls modem lines
plugin worker    serializes native source calls, including the console
pty read/write   one pair per console
pty wait         Windows only, one per console: waits for exit and closes ConPTY
script           one per running Lua script
zyt-io           one Tokio worker per runtime, started on demand
zyt-script-line  one bridge per attached program for blocking host calls
transfer         one per file task
theme watcher    waits for the desktop colour change signal
exit             one, on the way out: lets go of the session
```

The GUI and CLI use the same runtime design. The containers plugin starts its own runtime for both engines. Script I/O, timers and child processes start the host runtime on demand. Each worker
drives sockets, child pipes and exit notifications. It lives until process
exit. Tokio can use extra threads for blocking system calls. Each script
owns its processes and sockets. See [the data path](data-path.md).

The screen thread owns the terminal; nothing else touches it. It waits in one
place (`screen::wake`) for the bytes of the source and the commands of the
window, feeds the terminal as the bytes come, frames or not, and answers the
program itself. It puts a copy of the page and what the terminal said on a
board; the ui thread swaps the page out once a frame and sends commands
(`ScreenCommand`). The panes of tmux drawn beside the one shown have a page
each on the board, put when its terminal changed and swapped the same way. A question of the window — the text of the selection, a
picture, a step of the search — is answered on the board on a later frame,
with what it was asked for (`session::Purpose`).

A turn that panics — a fault of the emulation or of tmux on bytes the device
sent — does not end the thread: the terminal is made anew and the window is
told. A turn that goes on for `session::SCREEN_BUSY` is shown in the status
bar; the window draws the last page meanwhile and waits for nothing.

A terminal is not `Send`, so the screen is made in its own thread and never
leaves it. The workers of the sources fill buffers and send events; the ui
thread drives the source — lines, parameters, the stop — and the scripts.

### The way out

```
window closes ──► on_exit: Session::leave and the jobs ──► the thread of the exit
      │                                                          │ drops them
      ▼                                                          ▼
window off the screen ──► main: exit::finish ──► done, or exit::LIMIT up ──► process::exit
```

- The exit thread joins the plugin worker. The process exit deadline
  bounds the wait if a plugin stalls.
- The script goes first, then its line, then the source (`session::Leaving`).
- Each console and script stops its own programs. This keeps shutdown
  simple and avoids tracking a second list of processes for the window.
  ZYTerm creates no window-wide cgroup or Windows job object.
- On Linux a signal reaches only the targeted process group. A descendant
  that changed groups can survive the window.
- On Windows the console stops its main process and closes ConPTY.
  Each script has its own job object (see `docs/architecture/scripts.md`).
- A port is emptied before it is closed, so the close does not wait for the
  line (`plugins/serial/serial-driver/README.md`, *Stop*).
- What is left when the limit is up, the system closes: descriptors, sockets,
  ports and job handles.

## Data path

Payload bytes never travel through a channel.

```
port/plugin worker       ByteSwap (Mutex<Vec<u8>>)        screen thread
  read what fits ──push──►  filled   ──take_into──►  spare ──► Splitter ──► Terminal::feed
                                                                  └──► tmux::Control ──► a terminal per pane
  write_all     ◄─take_into─ outgoing ◄──push───── key input, terminal answers, commands of tmux

screen thread ──page, values──► board (one lock, the page swapped) ──► ui thread
ui thread     ──ScreenCommand──► channel ──────────────────────────► screen thread
```

The console plugin exchanges blocks with the PTY threads through their
own swapped buffers. It copies a prefix into the host buffer on each step
and keeps the remainder until the host has room.

The line of the session (`src/line.rs`) has one owner: the screen, or a run
with `hold_line`. The owner reads `rx` and writes `tx` through its `Lease`; a
lease that does not own the line reads nothing and drops what it writes. The
`Notify` of the source wakes the owner. The line counts every byte, whoever
owns it, and the window reads the counters from it. A run gives the line back
when its thread ends.

The splitter of `zyt-tmux` looks for tmux control mode only while its switch
is on; off, the bytes go to `Terminal::feed` as they come. `docs/architecture/tmux.md` is the
rest.

`take_into` clears the caller buffer and swaps it with the shared one: one lock
and one pointer swap per read, and no allocation once both buffers stand at
their size. `ptry-driver` and `zyt-script` use the same type.

Control information — connection state, modem lines, errors, transfer progress —
travels as messages (`PortEvent`, `TransferEvent`): it is small and rare.

The size of the buffer and how long the bytes wait in it are in
`docs/architecture/data-path.md`.

## Startup

Nothing that can wait is done before the window shows.

```
main ──► Settings, keymap, consoles ──► window ──► first frame ──► port scan
```

No font file is read but the ones the window draws with: on Linux fontconfig
names them from its cache (`docs/architecture/terminal.md`, *Fonts*). The port scan waits for the frame that shows the window:
`App::ui` marks the window as drawn and the scan runs on the next frame.

`main` opens the graphics device before the window, one interface of
`Settings::graphics` after another, so an interface the window is not drawn
through is never started (`docs/architecture/terminal.md`).

### Identity

`main::APP_ID` is `ru.styxheim.zyterm` and is the one name the desktop knows the
program by.

| carries it | as |
| --- | --- |
| the window | `app_id` on Wayland, `WM_CLASS` on X11 |
| the desktop entry | its file name, and `StartupWMClass` inside it |
| the icon | its file name under `share/icons/hicolor` |
| the Makefile | `ID`, which installs all three |

What the desktop does with that name — the icon it draws the executable with,
the item a file manager shows for a folder — is `docs/development/desktop.md`.

A window whose `app_id` names no desktop entry cannot be matched to the program:
the desktop draws it with the default icon and lists it a second time. The
window title (`main::WINDOW_TITLE`) is read by a person and changes with the
session.

The configuration directory is resolved from the same identity through
`directories`, which asks for the application name alone on Linux and for the
organization as well on Windows.

## The plate of a block and the command history

These two subjects live in separate chapters — `docs/architecture/ui.md` and
`docs/architecture/sources.md` — and they do not change separately. The plate of a command of
several lines (`src/ui/block.rs`) is the one place in the program where a person
writes a command out and sends it, so what it sends is also one entry of
`history::List::Source` for that source. What is written down is the text of the
field, not the bytes that went out.

| the plate holds | the entry holds |
| --- | --- |
| the text of the field, carets and all | `Entry::command`, that same text |
| the switch that reads the carets (`UiState::block_caret`, kept in `SourceMemory::block_caret`) | `Entry::caret`, what the switch was at that moment |
| the directory the session stands in | `Entry::directory` |

A change to the plate — what it sends, what it keeps, a switch added to its row
— is read against four places before it is made:

- `history::Entry` and `history::remember`, which is what has to carry the new
  thing. A switch the entry does not carry is a command whose plate lies about
  how it ran.
- `ui::history::whole`, the plate beside the menu, which is where a person finds
  out what an entry was sent as.
- `App::run_from_history`, which types the text back the way `Entry::caret`
  says it ran: the carets of such an entry are read a second time
  (`typed_again`) and the breaks of it are not, and nothing closes it
  (`closes_a_command`) — the notation already says where the command ends. For
  every other entry the carriage return follows when it is sent, not inserted.
- the files already written. A new field of `Entry` is `#[serde(default)]`, by
  `RULE config.legacy`: an entry written before it reads as the default of it.

One rule holds on both sides of this: with the carets read, nothing of this
program closes the command. `typed_block` adds no return to a block whose text
does not carry one, and `closes_a_command` answers no whether the entry
was sent or inserted. A control code of such a command is one somebody wrote, and that
includes the `^M` that runs it.

Two things the rule of one entry per command settles. An entry is replaced by `command` alone, so
two runs of one text with the switch turned differently are one entry and the
last run is what it says. And `Settings.command_history` of nothing keeps no
history at all — the plate still sends, so nothing of the sending may depend on
the entry being there afterwards.

## Errors

Library crates return closed enums with `#[source]` causes and English
diagnostic messages. The binary maps each variant to a translation key in
`src/error.rs`, so all localized text is in `locales/app.yml`.

The message is printed into the terminal in a box drawn with frame characters,
with the chain of causes; the frame carries the colour and the text keeps the
normal foreground. Repeated identical blocks are suppressed. There is no message
area: a failure stays next to the output it belongs to.

## Where the application stands

The working directory of the process is the only answer, and `enter_directory`
in `src/app.rs` is the only thing that moves it. A console profile moves it at
the connection and OSC 7 moves it when the shell says so. The file dialog, a
dropped file, a file move and a new window all read it. `ptry-driver` hands
`portable-pty` that directory — it would use the home directory otherwise — and
knows of no other.
