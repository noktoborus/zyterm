# Configuration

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
