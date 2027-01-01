#!/bin/sh
# Builds dist/Roadmap-<version>-macos.dmg on a Mac: the app for Apple silicon and Intel in
# one, to drag into Applications. It's signed only for itself (that needs no account), so a
# Mac asks before it opens it the first time.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=11.0
target=${CARGO_TARGET_DIR:-target}
for cpu in aarch64 x86_64; do
    rustup target add $cpu-apple-darwin
    cargo build --release --locked -p roadmap --target $cpu-apple-darwin
done

work=target/mac
app=$work/disk/Roadmap.app
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses" "$work/Roadmap.iconset" dist
lipo -create -output "$app/Contents/MacOS/roadmap" \
    "$target/aarch64-apple-darwin/release/roadmap" "$target/x86_64-apple-darwin/release/roadmap"
sed "s/VERSION/$version/" installer/mac/Info.plist >"$app/Contents/Info.plist"
cp data/fonts/*LICENSE.txt data/lucide-LICENSE.txt "$app/Contents/Resources/licenses/"
for size in 16 32 128 256 512; do
    twice=$((size * 2))
    sips -z $size $size data/icons/sketch-mac.png --out "$work/Roadmap.iconset/icon_${size}x$size.png" >/dev/null
    sips -z $twice $twice data/icons/sketch-mac.png --out "$work/Roadmap.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns -o "$app/Contents/Resources/Roadmap.icns" "$work/Roadmap.iconset"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

ln -s /Applications "$work/disk/Applications"
hdiutil create -volname Roadmap -srcfolder "$work/disk" -format UDZO -ov "dist/Roadmap-$version-macos.dmg"
ls -l "dist/Roadmap-$version-macos.dmg"
