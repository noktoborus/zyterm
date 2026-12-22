# Workspace

| Crate | Purpose |
|---|---|
| `plugins/serial/serial-driver` | ports, line parameters, hot plug supervision |
| `plugins/console/ptry-driver` | local console |
| `crates/zyt-bytes` | the buffer of payload bytes between two threads |
| `crates/zyt-term` | terminal emulation over a byte stream |
| `crates/zyt-tmux` | tmux control protocol |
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
| `experiments/tmux-cc` | tmux control mode |
