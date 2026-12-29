#!/usr/bin/env bash
# Buduje w trybie release i pakuje do AppImage.
# Wymaga appimagetool w PATH albo w zmiennej APPIMAGETOOL.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

BIN=target/release/glassbox
TOOL="${APPIMAGETOOL:-appimagetool}"
ARCH="${ARCH:-$(uname -m)}"

command -v "$TOOL" >/dev/null || {
    echo "Brak appimagetool (github.com/AppImage/appimagetool/releases)" >&2; exit 1; }

command -v cargo >/dev/null || { echo "Brak cargo, zainstaluj Rust: rustup.rs" >&2; exit 1; }
cargo build --release

APPDIR=$(mktemp -d)
trap 'rm -rf "$APPDIR"' EXIT
chmod 755 "$APPDIR"

install -Dm755 "$BIN" "$APPDIR/usr/bin/glassbox"
install -Dm644 glassbox.desktop "$APPDIR/usr/share/applications/glassbox.desktop"
cp glassbox.desktop "$APPDIR/"
install -Dm644 assets/icon.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/glassbox.png"
cp assets/icon.png "$APPDIR/glassbox.png"
cp assets/icon.png "$APPDIR/.DirIcon"
ln -s usr/bin/glassbox "$APPDIR/AppRun"

ARCH="$ARCH" "$TOOL" ${RUNTIME_FILE:+--runtime-file "$RUNTIME_FILE"} "$APPDIR" Glassbox.AppImage
echo "Gotowe: Glassbox.AppImage"
