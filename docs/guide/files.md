# Files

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
