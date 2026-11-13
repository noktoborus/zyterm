# Telnet: the client

zyterm opens a serial port on a remote server. A discussion of its own, put
off until the server was built. Not decided.

- The telnet of the client is Lua, like the server (`scripts/telnet`).
- Needed: `zyt.net.connect`; a source that is a script (what it reads goes to
  the terminal, what is typed goes to it); the controls of a port reach the
  script, and the modem lines it was told come back to the status bar and the
  plate of the signals; `lines/<key>.yaml` for a key like `telnet:host:2217`;
  a lost connection is `Lost` and is tried again (`RULE port.fatal`).
- Two modes. `tcp`: bytes as they are, no line control (Moxa TCP Server,
  ser2net raw, socat). `telnet`: telnet frames, line control when the server
  agrees to option 44 (ser2net `telnet(rfc2217)`, Moxa RFC 2217 mode, pyserial
  `rfc2217_server.py`). A flag may make a refusal of option 44 an error.
- Without option 44 the controls of a port answer "not supported"; HOLD stops
  reading the socket. An answer is waited for with a limit; no answer is no
  error.
- Rejected: netcat in a console. A pseudo terminal changes bytes, ConPTY
  rewrites them, and a console has no controls of a port. A command as a
  transport, with pipes (`ssh gw -W host:2217`), may come later for tunnels.
- Interface: "Connect over network…" in the source menu, a form of address,
  port and mode; the row of the menu with a network icon (`RULE icon.search`)
  and `host:port`; the settings of a console and of a port; the controls of
  the status bar change after the negotiation; new `AppError` variants in
  `locales/app.yml`; a network source is not trusted by default
  (`docs/osc.md`).
- Open: where to add a network port (proposal: the menu to add, the settings
  to edit); missing controls hidden or disabled with a hint; a command line
  argument `--port telnet://host:2217`.
- Moxa Real COM is a closed protocol of two connections a port; NPort 5000
  and 6000 have an RFC 2217 mode, so a client of RFC 2217 serves them too.
