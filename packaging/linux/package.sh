#!/usr/bin/env bash
# Run from the repository root after the release build.
set -euo pipefail
name=${1:?archive name}
export ARCH VERSION
ARCH=$(dpkg --print-architecture)
VERSION=$(cargo pkgid --locked -p zyterm)
VERSION=${VERSION##*[@#]}
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

make install PREFIX=/usr DESTDIR="$STAGE"
install -Dm644 LICENSE "$STAGE/usr/share/doc/zyterm/copyright"
mkdir "$name"
cp -r "$STAGE/usr/bin/." README.md LICENSE docs assets scripts "$name/"
for manifest in "$name"/zyterm-plugins/*/plugin.json; do
    plugin=$(basename "$(dirname "$manifest")")
    target/release/zyt-plugin-test run "$manifest" "plugins/$plugin/scenario.json"
done
tar -czf "$name.tar.gz" "$name"
for format in deb rpm; do
    (cd "$STAGE" && nfpm package -f "$OLDPWD/packaging/linux/nfpm.yaml" -p "$format" -t "zyterm.$format")
    mv "$STAGE/zyterm.$format" "$name.$format"
done
test "$(dpkg-deb -f "$name.deb" Architecture)" = "$ARCH"
test "$(rpm -qp --qf '%{ARCH}' "$name.rpm")" = "$(uname -m)"
