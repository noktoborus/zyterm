# Checking a change

Install the [development tools](tools.md) and run `make check`.
This builds and stages the source plugins, checks formatting, runs Clippy,
builds and tests the workspace, audits Cargo.lock and checks for unused
dependencies. On Debian, install the test programs and Mesa lavapipe
for headless rendering:

```sh
sudo apt-get install tmux socat lrzsz vim mesa-vulkan-drivers libvulkan1
```

For a focused test, run `make plugins` first, then
`cargo test -p zyterm --bin zyterm selection`.
