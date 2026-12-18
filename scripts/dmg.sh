#!/bin/sh
# Wraps target/Clean Gitty.app in a disk image: open it, drag the app onto Applications.
set -e
cd "$(dirname "$0")/.."
APP="target/Clean Gitty.app"
OUT="${1:-Clean-Gitty-macos-arm64.dmg}"
STAGE="$(mktemp -d)"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$OUT"
hdiutil create -volname "Clean Gitty" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$OUT"
rm -rf "$STAGE"
echo "Built $OUT"
