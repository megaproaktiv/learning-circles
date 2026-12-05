#!/bin/sh
# Build Learning Circles for Macs with Apple silicon and Intel, and pack it as
# an app in a disk image: dist/LearningCircles-<version>-macos.dmg
#
# Needs: Rust with the targets aarch64-apple-darwin and x86_64-apple-darwin
# (rustup target add x86_64-apple-darwin), and the macOS command line tools.
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NAME="Learning Circles"
BIN=learning-circles
DIST=dist
APP="$DIST/$NAME.app"
WORK="$DIST/macos-work"

cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

mkdir -p "$DIST" "$WORK"
[ -e "$APP" ] && mv "$APP" "$WORK/old-app-$(date +%s)"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# One program for both kinds of Mac.
lipo -create -output "$APP/Contents/MacOS/$BIN" \
  "target/aarch64-apple-darwin/release/$BIN" \
  "target/x86_64-apple-darwin/release/$BIN"

# The icon.
ICONSET="$WORK/AppIcon-$VERSION.iconset"
mkdir -p "$ICONSET"
# assets/icon.png is drawn by packaging/make_icon.py.
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$NAME</string>
  <key>CFBundleDisplayName</key><string>$NAME</string>
  <key>CFBundleIdentifier</key><string>app.learningcircles.LearningCircles</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>$BIN</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.education</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Learning Circles card set</string>
      <key>CFBundleTypeExtensions</key><array><string>cl</string></array>
      <key>CFBundleTypeRole</key><string>Viewer</string>
    </dict>
  </array>
</dict>
</plist>
PLIST

# Ad-hoc signature (not notarised: the first start needs right-click > Open).
codesign --force --deep --sign - "$APP"

# The disk image: the app and a shortcut to Applications.
STAGE="$WORK/dmg-$VERSION-$(date +%s)"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp packaging/first-start-macos.txt "$STAGE/First start.txt"
DMG="$DIST/LearningCircles-$VERSION-macos.dmg"
[ -e "$DMG" ] && mv "$DMG" "$WORK/old-$(date +%s).dmg"
# Made in steps (blank image, copy, detach, compress): "hdiutil create -srcfolder"
# fails with "resource busy" when Spotlight holds its temporary volume.
RW="$WORK/rw-$(date +%s).dmg"
SIZE_MB=$(( $(du -sm "$STAGE" | cut -f1) + 20 ))
hdiutil create -size "${SIZE_MB}m" -fs HFS+ -volname "$NAME $VERSION" -type UDIF "$RW" >/dev/null
MNT=$(hdiutil attach "$RW" -nobrowse -noautoopen | sed -n 's|.*\(/Volumes/.*\)$|\1|p' | tail -1)
mdutil -i off "$MNT" >/dev/null 2>&1 || true
ditto "$STAGE" "$MNT"
sync
hdiutil detach "$MNT" >/dev/null 2>&1 || hdiutil detach -force "$MNT" >/dev/null
hdiutil convert "$RW" -format UDZO -imagekey zlib-level=9 -o "$DMG" >/dev/null
echo "$DMG"
