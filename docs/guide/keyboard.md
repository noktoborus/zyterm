# Keys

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
