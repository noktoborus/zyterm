# ptry-driver

Local console as a byte stream.

## Scope

| call | what it does |
| --- | --- |
| `PtySession::spawn` | runs a shell in a pseudo terminal (ConPTY on Windows, `openpty` on Unix) through `portable-pty` |
| `read_into(&mut Vec<u8>)`, `write(&[u8])` | move whole chunks through a swapped buffer, the same data path the serial crate uses |
| `set_read_buffer(bytes)` | the size of that buffer, zero being no limit |
| `read_buffer()` | how much waits, and whether the buffer is full |
| `set_read_hold(bool)`, `read_hold()` | stops the pty being read on purpose, and says whether it is stopped |
| `resize(columns, rows, cell)` | informs the child about the window size, in cells and in the pixels they come to |
| `pending_output()` | what is still queued for the shell; a pty has no driver queue behind it, so only the buffer of this crate counts |
| `is_running()` | true while the shell runs or output is still buffered |
| `exit_code()` | the code it ended with |
| `shutdown_and_wait()` | stop the child and join the workers before releasing the callback context |
| `default_shell()` | reads `SHELL` or `COMSPEC` |

The buffer is allocated at its size: the reading thread reads only what fits
(`ByteSwap::fill`), and a full buffer stops the pty being read. A size lowered
during a read is kept from the next read on, and nothing the read brought is
lost. A smaller size
given later is memory given back rather than only a limit lowered — the buffer
in hand is brought to it at once and the caller's at the next swap, so the pair
costs the size and not the largest it was ever given.

Nothing is thrown away. The pipe fills and the program writing into it blocks on
its next `write`, so a program saying more than the caller takes is slowed to
the caller's pace rather than kept in memory.

The reading waits on a condition variable while it is held, so a console held
for an hour costs no wakeups and begins again on the call that lets it go rather
than on the next look. A session that is ending is never held by it. The read
already waiting on the pty is answered once more — the flag is looked at between
two reads, and a read of a pty waits for as long as the program is quiet — so
one chunk may still arrive after the hold is set, and everything after it waits.

On Unix the reader uses `poll` so it can stop on shutdown even if a daemon
still holds the other end of the pty. After output stops, the reader checks
the child status for up to `REAP_LIMIT`.

On Windows the output pipe can stay open after the child exits. A worker
waits for the child, saves its exit code and closes ConPTY. This can end
other processes still attached to that console. The reader drains the pipe
during the close. On a normal exit, `is_running()` stays true until the
reader finishes and the caller takes the last bytes.

`shutdown` and dropping the session stop the child without waiting. On Unix
they also stop its process group. On Windows the reader discards any further
output so a full pipe cannot block the close.

The window size carries pixels beside the cells: `PtyConfig::cell` is how large
one cell is, and the size told to the kernel is that multiplied by the grid. A
program that draws reads those fields of the `winsize` (`TIOCGWINSZ`) rather
than asking the terminal in a sequence it may get no answer to, so a caller that
knows the size of a cell says it here as well as in its emulation. A cell of
nought pixels is a caller that does not know, and nought is what the field
carries then.

`PtyConfig::environment` is the variables the program is started with, over the
environment of this process, and `TERM` is set before them so a caller may
replace it.

The shell starts in the directory of this process; `portable-pty` would start it
in the home directory instead. Nothing names another directory: a caller that
wants the shell elsewhere goes there itself.

## Boundaries

No emulation, no rendering, no configuration. The caller decides what to do
with the bytes.

## Errors

Holding the reading is the one call here that cannot fail: it is a flag the
reading looks at, and a session that has ended reads no more whatever it says.

`Result<T, PtyError>`: `Open`, `Spawn`, `Pipes`, `Resize`, `ThreadStart`,
`Ended`. The pty layer reports untyped errors, so they are wrapped as a boxed
source inside the matching variant.
