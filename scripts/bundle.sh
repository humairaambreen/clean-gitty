#!/bin/sh
# Builds "Clean Gitty.app" (with the cat icon) from a release build.
set -e
cd "$(dirname "$0")/.."
cargo build --release
APP="target/Clean Gitty.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/clean-gitty "$APP/Contents/MacOS/clean-gitty"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Clean Gitty</string>
<key>CFBundleDisplayName</key><string>Clean Gitty</string>
<key>CFBundleIdentifier</key><string>dev.cleangitty.app</string>
<key>CFBundleExecutable</key><string>clean-gitty</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Ad-hoc signature. Without any signature, Apple Silicon Macs refuse the app outright.
codesign --force --deep --sign - "$APP"
echo "Built $APP"
