#!/bin/bash
# Builds target/dist/Excalidraw RS.app for this Mac, and a zip of it. Needs Xcode's command line tools.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
app="target/dist/Excalidraw RS.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
cp target/release/excalidraw-rs "$app/Contents/MacOS/"
sed "s/VERSION/${version:?}/" macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cp licenses/*.txt "$app/Contents/Resources/licenses/"
cp macos/LIBRARIES.txt "$app/Contents/Resources/licenses/"

# the Dock gets a sharper one while the app runs
icons=$(mktemp -d)/icon.iconset
mkdir "$icons"
for size in 16 32 128 256; do
    sips -z $size $size linux/excalidraw-rs.png --out "$icons/icon_${size}x$size.png" > /dev/null
done
sips -z 256 256 linux/excalidraw-rs.png --out "$icons/icon_128x128@2x.png" > /dev/null
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

# without an identity of Apple's it only opens on other Macs once the user allows it
codesign --force --sign "${CODESIGN_IDENTITY:--}" "$app"
zip="target/dist/excalidraw-rs-$version-macos-$(uname -m).zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
shasum -a 256 "$zip"
