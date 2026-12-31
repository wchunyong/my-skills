#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release
app="dist/My Skills.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources" target/App.iconset
cp target/release/my-skills "$app/MacOS/my-skills.new"
mv -f "$app/MacOS/my-skills.new" "$app/MacOS/my-skills"
swift scripts/icon.swift target/App.iconset
iconutil -c icns target/App.iconset -o "$app/Resources/App.icns"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>my-skills</string>
<key>CFBundleIdentifier</key><string>com.wcy.my-skills</string>
<key>CFBundleName</key><string>My Skills</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundleVersion</key><string>2</string>
<key>CFBundleIconFile</key><string>App</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign -fs - "dist/My Skills.app"
codesign --verify --strict "dist/My Skills.app"
ditto -c -k --keepParent "dist/My Skills.app" "dist/My-Skills-macOS-$(uname -m).zip"
