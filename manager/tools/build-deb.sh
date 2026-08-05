#!/bin/bash
# Build the release binary and wrap it in a .deb. Mirrors the daemon's script.
# Version comes from Cargo.toml so there is one source of truth.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # manager/
OUT="$(cd "$SRC/../.." && pwd)"                           # repo parent (with the daemon .deb)
PKG="$SRC/pkg"

VERSION=$(grep -m1 '^version' "$SRC/Cargo.toml" | cut -d'"' -f2)
DEB="$OUT/scc-lcd-settings_${VERSION}_amd64.deb"

echo "building scc-lcd-settings $VERSION"
cargo build --release --manifest-path "$SRC/Cargo.toml"
cargo test --release --manifest-path "$SRC/Cargo.toml"

rm -rf "$PKG"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" \
         "$PKG/usr/share/applications" \
         "$PKG/usr/share/icons/hicolor/scalable/apps" \
         "$PKG/usr/share/polkit-1/actions"

install -m 755 "$SRC/target/release/scc-lcd-settings" "$PKG/usr/bin/scc-lcd-settings"
install -m 644 "$SRC/packaging/scc-lcd-settings.desktop" \
        "$PKG/usr/share/applications/scc-lcd-settings.desktop"
install -m 644 "$SRC/packaging/scc-lcd-settings.svg" \
        "$PKG/usr/share/icons/hicolor/scalable/apps/scc-lcd-settings.svg"
install -m 644 "$SRC/packaging/com.github.nikhil_pagote.scc-lcd-settings.policy" \
        "$PKG/usr/share/polkit-1/actions/com.github.nikhil_pagote.scc-lcd-settings.policy"

sed "s/@VERSION@/$VERSION/" "$SRC/packaging/control.in" > "$PKG/DEBIAN/control"

rm -f "$OUT"/scc-lcd-settings_*.deb
fakeroot dpkg-deb --build --root-owner-group "$PKG" "$DEB" >/dev/null
rm -rf "$PKG"

echo "built $DEB"
echo "install with: sudo apt install $DEB"
