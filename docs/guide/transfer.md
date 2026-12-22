# File transfer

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
