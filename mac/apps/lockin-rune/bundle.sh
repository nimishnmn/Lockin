#!/bin/bash
# Builds "Lockin.app" into dist/.
set -e; cd "$(dirname "$0")"
cargo build --release 2>&1 | grep -E "^error|^src/|Finished" || true
A="dist/Lockin.app/Contents"; mkdir -p "$A/MacOS" "$A/Resources"
cp target/release/lockin "$A/MacOS/lockin.new" && mv -f "$A/MacOS/lockin.new" "$A/MacOS/lockin"
cp assets/icon.icns "$A/Resources/icon.icns"
cat > "$A/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDevelopmentRegion</key><string>English</string>
<key>CFBundleDisplayName</key><string>Lockin</string>
<key>CFBundleName</key><string>Lockin</string>
<key>CFBundleExecutable</key><string>lockin</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleIdentifier</key><string>com.epicn.lockin</string>
<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>5.1.1</string>
<key>CFBundleVersion</key><string>5.1.1</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict></plist>
P
codesign --force --deep --sign - "dist/Lockin.app" 2>&1; codesign --verify --deep "dist/Lockin.app" && echo "signed ok"; du -sh "dist/Lockin.app"
