#!/bin/bash
# Build the release binary and wrap it in a pacman package (Arch/CachyOS/etc).
# Mirrors the daemon's build-pkg.sh. Version comes from Cargo.toml so there
# is one source of truth.
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # manager/
OUT="$(cd "$SRC/../.." && pwd)"                           # repo parent (with the daemon package)

VERSION=$(grep -m1 '^version' "$SRC/Cargo.toml" | cut -d'"' -f2)

echo "building scc-lcd-settings $VERSION"

BUILDDIR=$(mktemp -d)
cleanup() {
    rm -f "$SRC/PKGBUILD"
    rm -rf "$BUILDDIR"
}
trap cleanup EXIT

sed "s/@VERSION@/$VERSION/" "$SRC/packaging/PKGBUILD.in" > "$SRC/PKGBUILD"

(cd "$SRC" && BUILDDIR="$BUILDDIR" makepkg -f --noconfirm --nodeps)

rm -f "$OUT"/scc-lcd-settings-*.pkg.tar.*
mv "$SRC"/scc-lcd-settings-*.pkg.tar.* "$OUT/"

PKG=$(ls "$OUT"/scc-lcd-settings-*.pkg.tar.* | head -1)
echo "built $PKG"
echo "install with: sudo pacman -U $PKG"
