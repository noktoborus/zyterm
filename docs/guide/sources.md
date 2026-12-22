# Sources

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
and memory. See [opening a fixed source](../architecture/plugins.md#opening-a-fixed-source)
and [finding targets](../architecture/plugins.md#finding-targets).

### A container

Open the source menu and choose a running Docker or Podman container.
The engine appears beside the name. The same form as for SSH asks for
`command` each time. Enter a program and its arguments, such as
`/bin/sh` or `python -i`. Quotes group arguments. The command runs directly
inside the container with a TTY. The window reports its exit code.

See [local endpoints](../architecture/sources.md#container-discovery).

### A console

![A local console running Vim](../screenshots/terminal.png)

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

![Signal history in a local shell with sample data](../screenshots/signals.png)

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
