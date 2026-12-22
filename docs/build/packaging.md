# Release packages

The [releases](https://github.com/noktoborus/zyterm/releases) cover AMD64
(`x86_64`) and ARM64 (`aarch64`). On Windows, unpack the ZIP and keep the
ConPTY files beside `zyterm.exe`. On Linux, unpack the tar.gz or install
the DEB or RPM. Keep the `zyterm-plugins` directory beside the executable.

Run the `release` workflow by hand to get build artifacts. Pushing a
`v*` tag publishes all eight files. The DEB and RPM use the workspace
version from Cargo.toml.
