#!/bin/sh
# Build Learning Circles for Windows (64-bit) on a Mac or Linux computer and
# pack it as dist/LearningCircles-<version>-windows-x64.zip
#
# Needs: Rust with the target x86_64-pc-windows-gnu
# (rustup target add x86_64-pc-windows-gnu) and MinGW-w64
# (macOS: brew install mingw-w64).
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DIST=dist
STAGE="$DIST/windows-work/LearningCircles-$VERSION-$(date +%s)"

# MinGW's dlltool can't cope with spaces in paths, so build in a folder without any.
WIN_TARGET="${LC_WIN_TARGET:-/tmp/learning-circles-win-target}"
CARGO_TARGET_DIR="$WIN_TARGET" cargo build --release --target x86_64-pc-windows-gnu

mkdir -p "$STAGE/Learning Circles"
cp "$WIN_TARGET/x86_64-pc-windows-gnu/release/learning-circles.exe" "$STAGE/Learning Circles/Learning Circles.exe"
cp README.md CHANGELOG.md "$STAGE/Learning Circles/"
# Windows line endings, so Notepad shows it properly everywhere.
sed 's/$/\r/' packaging/first-start-windows.txt > "$STAGE/Learning Circles/First start.txt"

ZIP="$PWD/$DIST/LearningCircles-$VERSION-windows-x64.zip"
[ -e "$ZIP" ] && mv "$ZIP" "$DIST/windows-work/old-$(date +%s).zip"
(cd "$STAGE" && zip -qr "$ZIP" "Learning Circles")
echo "$DIST/LearningCircles-$VERSION-windows-x64.zip"
