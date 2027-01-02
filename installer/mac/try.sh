#!/bin/sh
# Opens the app from its disk image, uses it with a real mouse and keys, and quits it.
# Pictures go into shots/.
set -eux
cd "$(dirname "$0")/../.."
mkdir -p shots
try=$(mktemp -d)
hdiutil attach -nobrowse -mountpoint "$try/disk" dist/Roadmap-*-macos.dmg
ls -la "$try/disk"
cp -R "$try/disk/Roadmap.app" "$try/"
hdiutil detach "$try/disk"
codesign -dv "$try/Roadmap.app"
lipo -archs "$try/Roadmap.app/Contents/MacOS/roadmap"
otool -l "$try/Roadmap.app/Contents/MacOS/roadmap" | grep -A4 -E "LC_BUILD_VERSION|LC_VERSION_MIN"
swiftc -o "$try/act" installer/mac/act.swift

export ROADMAP_DATA_DIR="$try/data"
"$try/Roadmap.app/Contents/MacOS/roadmap" >shots/log.txt 2>&1 &
app=$!
sleep 6
screencapture -x shots/1-start.png
"$try/act" place $app
# A card, by the keys.
"$try/act" click $app 0.5 0.5
"$try/act" key 49
sleep 1
"$try/act" type "Plan a trip"
sleep 1
screencapture -x shots/2-adding.png
"$try/act" key 125
"$try/act" key 36
sleep 1
"$try/act" type "Somewhere warm."
"$try/act" key 53
sleep 1
screencapture -x shots/3-card.png
# Without the mouse, and as a screen reader has it.
"$try/act" key 48
"$try/act" key 48
sleep 1
screencapture -x shots/4-tab.png
"$try/act" read $app >shots/read.txt
cat shots/read.txt
if grep -q "May read" shots/read.txt; then
    for s in "Add a card" "Plan a trip" "<- the keys"; do grep -q "$s" shots/read.txt; done
fi
# The theme button, which is as high up as the window's own.
"$try/act" point $app -75 25
sleep 1
screencapture -x shots/5-themes.png
"$try/act" cmd 12
sleep 3
if kill -0 $app 2>/dev/null; then echo "It didn't quit"; kill $app; exit 1; fi
cat shots/log.txt
cat "$ROADMAP_DATA_DIR"/roadmaps/*.json
grep -q "Plan a trip" "$ROADMAP_DATA_DIR"/roadmaps/*.json
