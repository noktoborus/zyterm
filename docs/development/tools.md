# Tools

This file lists which tool to use for each task. The rules for using them are
in `AGENTS.md`.

Each tool is a command on PATH, of the version this file names.

## Local tools

See [build and install](../build/README.md) for the release build.
For local development with Rustup, install these tools:

```sh
rustup default stable
rustup component add clippy rustfmt llvm-tools-preview
rustup target add x86_64-pc-windows-gnu
cargo install --locked cargo-audit cargo-shear
cargo install --locked rustloc --version 0.29.0
```

| task | command |
| --- | --- |
| Cross-compile the console exit tests with MinGW-w64 | `cargo test -p ptry-driver --test windows_exit --target x86_64-pc-windows-gnu --no-run` |
| Run them on Windows | `cargo test -p ptry-driver --test windows_exit` |

Wine 11.0 rejects the `--inheritcursor` option that its console host receives
when `portable-pty` asks to inherit the cursor. Check the output on Windows.

## Reading code

Read a summary first. Open a file only when the summary does not answer.

| task | tool |
| --- | --- |
| find text | `rg` |
| find code by its syntax | `ast-grep run -l rust -p '<pattern>'` |
| change code by its syntax, in many places | `ast-grep run -l rust -p '<pattern>' -r '<new>' -U` |
| the public API of a crate, ours or a dependency | `cargo brief`, `ruskel` |
| the modules and items of a package | `tools/inventory.sh map <package>` |
| the source of a dependency | `cargo fetch`, then the registry of cargo |

## Measuring code

`tools/inventory.sh` prints a short report. The full output is in
`target/inventory`.

| question | command | tool under it |
| --- | --- | --- |
| how many lines, per crate | `size` | rustloc |
| how the lines changed since a commit | `size <rev>` | rustloc |
| the largest files | `files [n]` | rustloc |
| code that is copied | `clones [tokens]` | PMD 7.30.0 CPD, Rust and Lua |
| what the tests run | `cover [n]` | cargo-llvm-cov 0.9.4 |
| dependencies that no code uses | `deps` | cargo-shear |

A function that no test runs is one of two things:

- dead code: delete it;
- a feature with no test: write the test.

A clone is one of two things:

- one subject in two places: move it to one place;
- two subjects that look the same: leave it.

## Checking a change

| check | command |
| --- | --- |
| format | `cargo fmt --all` |
| lints | `cargo clippy --workspace --all-targets` |
| build | `cargo build --workspace` |
| tests | `cargo test --workspace` |
| advisories | `cargo audit` |
| unused dependencies | `tools/inventory.sh deps` |

## Testing

| what is tested | tool |
| --- | --- |
| the window: its tree, its keys, what goes to the line | `egui_kittest` |
| the picture of a widget | `egui_kittest` with `snapshot` |
| a slow serial line | `experiments/pty-throttle` |
| tmux control mode on old and new releases | `tmux-3.0a`, `tmux-3.2a`, `tmux-3.4`, `tmux-3.8` |
| the window on a real display | Xvfb with xdotool, or cage with wtype and grim |
| what a screen reader reads | `tools/atspi-tree` |

## Answering a question

Each experiment answers one question. None of them is a part of the program.

| question | tool |
| --- | --- |
| which glyphs the icon font has | `cargo run -p glyphs` |
| what the terminal sends for a key | `cargo run -p keys` |
| what a terminal does when the bytes come faster | `cargo run -p flood` |
| what a sixel payload holds and what it costs | `cargo run -p sixel` |
| what a real tmux says in control mode | `cargo run -p tmux-cc` |

## Native source tests

Use `zyt-plugin-test` (package version) for ABI v1. See `docs/architecture/plugins.md`.

## Window input on Linux

Use Xvfb (X.Org Server 21.1.25) for a private X11 display, xdotool
4.20260303.1 for keyboard and mouse input and ImageMagick 7.1.2-36
(`magick import`) for a window capture. Use fresh configuration and
data directories for each run.
