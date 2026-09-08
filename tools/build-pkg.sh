#!/bin/bash
# Build the release binary and wrap it in a pacman package (Arch/CachyOS/etc).
# Mirrors build-deb.sh; version comes from Cargo.toml so there is one source
# of truth.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(dirname "$SRC")"

VERSION=$(grep -m1 '^version' "$SRC/Cargo.toml" | cut -d'"' -f2)

echo "building scc-lcd-daemon $VERSION"

BUILDDIR=$(mktemp -d)
cleanup() {
    rm -f "$SRC/PKGBUILD" "$SRC/scc-lcd-daemon.install"
    rm -rf "$BUILDDIR"
}
trap cleanup EXIT

sed "s/@VERSION@/$VERSION/" "$SRC/packaging/PKGBUILD.in" > "$SRC/PKGBUILD"
cp "$SRC/packaging/scc-lcd-daemon.install" "$SRC/scc-lcd-daemon.install"

(cd "$SRC" && BUILDDIR="$BUILDDIR" makepkg -f --noconfirm)

rm -f "$ROOT"/scc-lcd-daemon-*.pkg.tar.*
mv "$SRC"/scc-lcd-daemon-*.pkg.tar.* "$ROOT/"

PKG=$(ls "$ROOT"/scc-lcd-daemon-*.pkg.tar.* | head -1)
echo "built $PKG"
echo "install with: sudo pacman -U $PKG"
