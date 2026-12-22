# Plans

## Open

| Subject | Status |
| --- | --- |
| [Container exec host checks](container-exec.md) | Host checks pending. |
| [Gamepad Access](open/gamepad-access.md) | First release planned. OSC 8 links and OSC 22 pointer shapes only. |
| [Graphics tablet and stylus](open/stylus.md) | Blocked on winit. Wayland and Windows first. X11 has the lowest priority. |
| [Glyphs drawn by zyterm, not by a font](drawn-glyphs.md) | Open |
| [Source plugins](plugins.md) | Give plugins independent Cargo packages and versions. Add generic signals and migrate Serial controls. Check installed builds, real engines, devices and resource use. |
| [A port that cannot be opened](port-that-cannot-be-opened.md) | Open |
| [Child processes on window close](process-shutdown.md) | Cleanup chosen. Checks pending. |
| [Profile settings](profiles.md) | Open |
| [Terminal scrolling](open/scrolling.md) | Keyboard shortcuts remain open. |
| [Size](size.md) | Open |
| [Telnet: the client](telnet-client.md) | Open |
| [Telnet: the server](telnet-server.md) | Open |
| [The terminal](terminal.md) | Open |
| [Threads](threads.md) | Open |
| [tmux control mode](tmux.md) | Disconnect, startup and file transfers remain open. |
| [Should PTY and serial I/O move to Tokio?](tokio-pty-serial.md) | Open |
| [Tokio for asynchronous I/O](tokio.md) | Implemented. Low priority checks remain. |
| [Windows console](windows-console.md) | Open |
| [Window freeze on Windows](windows-resize.md) | Open |

## Possible implementations

- [Bluetooth LE and Classic](bluetooth.md) — deferred.

## Closed decisions and implemented work

- [tmux window size on user input](closed/tmux-window-size.md)
- [Selection gestures](closed/selection-gestures.md)
- [Selection drag scrolling](closed/selection-drag-scrolling.md)
- [Selection panel position](closed/selection-panel-position.md)
- [Touch scrolling](closed/touch-scrolling.md)
- [Rust source runner](closed/plugin-runner.md)
