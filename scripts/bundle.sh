#!/bin/sh
# Build target/Notati.app (release, ad-hoc signed) with .md/.markdown/.txt registered, so Finder's
# "Open With" and dropping files on the Dock icon reach Notati. Pass --install to copy it into
# ~/Applications with Rune's installer (which also launches it).
set -eu
cd "$(dirname "$0")/.."
cargo build --release
APP=target/Notati.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/notati "$APP/Contents/MacOS/notati"
# The icon, rendered from assets/icon.svg by AppKit (no extra tools needed).
rm -rf target/Notati.iconset
swift scripts/render-icon.swift assets/icon.svg target/Notati.iconset >/dev/null
iconutil -c icns target/Notati.iconset -o "$APP/Contents/Resources/Notati.icns"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Notati</string>
  <key>CFBundleDisplayName</key><string>Notati</string>
  <key>CFBundleIdentifier</key><string>app.notati.Notati</string>
  <key>CFBundleExecutable</key><string>notati</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Notati</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Markdown note</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string></array>
      <key>CFBundleTypeExtensions</key><array><string>md</string><string>markdown</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Plain text note</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>public.plain-text</string></array>
      <key>CFBundleTypeExtensions</key><array><string>txt</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
codesign --force --sign "${MAC_APP_SIGN:--}" "$APP"
echo "built $APP ($(du -sh "$APP" | cut -f1))"
if [ "${1:-}" = "--install" ]; then
  RUNE=$(ls -d ~/.cargo/git/checkouts/rune-*/1f3a963 | head -1)
  "$RUNE/scripts/mac-app" --name Notati --id app.notati.Notati --exe notati --bundle "$APP"
fi
