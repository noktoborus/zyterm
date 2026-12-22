# Build and install

## Containers

Use either engine with the same `compose.yaml`. Choose `amd64` or `arm64`
for GNU Linux. Run one of these commands from the repository root:

```sh
docker compose run --rm --build amd64
podman compose run --rm --build arm64
```

Each service mounts the checkout read-only at `/work` and runs `make export`.
Find the binaries and the three source plugins in `dist/<service>/`.
The services share Cargo downloads and keep separate build volumes.

## Local build

Install stable Rust, Make, a C and C++ toolchain, CMake and pkg-config.
Run `make build` for a release or `make export` to copy it to
`dist/<host-triple>/`. Override the output and build paths as needed:

```sh
make export BUILD_DIR=target ARTIFACT_DIR=dist/local
```

Set `TARGET` to a Rust target triple for a cross build. Install its
linker, standard library and development packages first. Use `CARGO_FLAGS`
for extra Cargo options. See [release packages](packaging.md) for Windows
and Linux distributions and [development tools](../development/tools.md)
for test dependencies.

## Build and run

```sh
make plugins
cargo run
```

Run `make plugins` before `cargo test --workspace` and after editing a plugin.

On Linux the build links `libudev` and `fontconfig`, so their development
packages are needed: `libudev-dev libfontconfig-dev` on Debian,
`systemd-devel fontconfig-devel` on Fedora.

The window is drawn through Vulkan, then OpenGL when Vulkan finds no graphics
chip (on Windows Direct3D 12 stands between them). The order is the key
`graphics` of `settings.yaml`, which the settings page does not show:
`[vulkan, opengl]`, `[opengl, vulkan]`, `[opengl]` or `[vulkan]`, and `dx12` on
Windows. An interface left out is never started. `WGPU_BACKEND` in the
environment stands in for the key.

| command | what it does |
| --- | --- |
| `make build` | release binaries and the [source plugins](../architecture/plugins.md#local-console) |
| `make build-pgo` | the same, profile guided, through `cargo-pgo` |
| `make install` | the binaries and source plugins from `make build`, the shipped scripts, desktop entry, file manager entries, icons and `osc133-bash.sh` under `/usr/local` |
| `make install-pgo` | install the output of `make build-pgo` |
| `make uninstall` | takes them back out |
| `make version VERSION=<x.y.z>` | sets the version of the workspace and refreshes `Cargo.lock` |

`PREFIX` and `DESTDIR` set the destination. Run the matching build before
installing. Keep the whole `zyterm-plugins` directory beside the executable when
moving a packaged installation.

The version is declared once, under `[workspace.package]`, and every path
dependency that names a crate of this workspace repeats it — ten lines, nine of
them a copy. `tools/version.sh` behind `make version` sets all ten and refreshes
`Cargo.lock` for the members alone. It commits nothing and tags nothing, and it
lists what still names the old version in a sentence rather than rewriting the
sentence.

The desktop entry and the icons are installed under the application identity,
`ru.styxheim.zyterm`, which is also the `app_id` the window carries. The two
have to agree or the desktop cannot tell that the window is this program. The
scripts go to `share/zyterm/scripts`, which is the directory of the machine;
yours go to the configuration directory and are found first.

Installing also puts *Open with ZYTerm* in the context menu of a file manager,
for a folder: an entry under `share/kio/servicemenus` for KDE, an extension
under `share/nautilus-python/extensions` for GNOME Files, and the folder mime
type on the desktop entry, which is what puts the program in the *Open With*
list of either. The window opens a shell in the folder. The GNOME extension
needs the `nautilus-python` package and does nothing without it; the rest works
on its own. `docs/development/desktop.md` is the chapter.

`zyterm <path>` is the same thing from a shell: the window starts in that
directory, or in the one the named file stands in.

```
make build-pgo: instrumented build ──► cargo test, the workload ──► llvm-profdata
                                  (allowed to fail)             │
                                  a red test still measured     ▼
                                  something              the binaries again
```

`llvm-profdata` comes from `rustup component add llvm-tools-preview`. To profile
the program itself rather than the tests:

| command | what it does |
| --- | --- |
| `cargo pgo run -- --bin zyterm` | runs the instrumented window |
| `cargo pgo optimize build -- --bin zyterm` | builds with what it left |
| `cargo pgo clean` | throws the profiles away |

`osc133-bash.sh` is installed because it is the only script meant to be kept:
sourcing it makes bash mark its commands, which is what fills the history. The
rest of `assets/osc` is played once from a console and run out of the source
tree.
