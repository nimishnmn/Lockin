#!/bin/sh
# Build "Lockin GPUI.app" from the release binary.
set -e
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
cargo build --release -p lockin-gpui
APP="$ROOT/target/release/bundle/macos/Lockin GPUI.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/lockin-gpui "$APP/Contents/MacOS/lockin-gpui"
cp apps/lockin/src-tauri/icons/icon.icns "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Lockin GPUI</string>
  <key>CFBundleDisplayName</key><string>Lockin GPUI</string>
  <key>CFBundleIdentifier</key><string>com.epicn.lockin.gpui</string>
  <key>CFBundleExecutable</key><string>lockin-gpui</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>4.0.0</string>
  <key>CFBundleVersion</key><string>4.0.0</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict></plist>
PLIST
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
du -sh "$APP"
echo "$APP"
