#!/bin/sh
# Installs the package in a folder of its own, uses the app with a real mouse and keys, and
# takes it away again. Needs a screen (see the workflow); pictures go into shots/.
set -eux
cd "$(dirname "$0")/../.."
mkdir -p shots
try=$(mktemp -d)
tar -C "$try" -xzf dist/Roadmap-*-linux-x64.tar.gz
export PREFIX="$try/home with space"
sh -n installer/linux/install.sh
"$try"/Roadmap-*/install.sh
desktop-file-validate "$PREFIX/share/applications/roadmap.desktop"
cat "$PREFIX/share/applications/roadmap.desktop"
ldd "$PREFIX/bin/roadmap"
objdump -T "$PREFIX/bin/roadmap" | grep -o 'GLIBC\(XX\)\?_[0-9.]*' | sort -Vu | tail -3

# As a screen reader does when it starts.
for what in IsEnabled ScreenReaderEnabled; do
    dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus \
        org.freedesktop.DBus.Properties.Set \
        string:org.a11y.Status string:$what variant:boolean:true
done
openbox &
sleep 1
export ROADMAP_DATA_DIR="$try/data"
"$PREFIX/bin/roadmap" >shots/log.txt 2>&1 &
app=$!
win=$(timeout 20 xdotool search --sync --onlyvisible --name "Roadmap" | head -1)
sleep 2
xprop -id "$win" WM_CLASS _NET_WM_NAME
import -window root shots/1-start.png
xdotool getwindowgeometry --shell "$win" >"$try/at"
. "$try/at"
# A card, by the keys.
xdotool mousemove $((X + WIDTH / 2)) $((Y + HEIGHT / 2)) click 1
xdotool key space
sleep 0.5
xdotool type "Plan a trip"
sleep 0.5
import -window root shots/2-adding.png
xdotool key Down Return
sleep 0.5
xdotool type "Somewhere warm."
xdotool key Escape
sleep 1
import -window root shots/3-card.png
# Its menu, by the mouse.
xdotool mousemove_relative 20 30 click 3
sleep 0.5
import -window root shots/4-menu.png
xdotool key Escape
xdotool key ctrl+shift+k
sleep 0.8
import -window root shots/5-themes.png
xdotool key Escape
# Without the mouse, and as a screen reader has it.
xdotool key Tab Tab Tab
sleep 0.5
import -window root shots/5-tab.png
python3 installer/linux/read.py >shots/read.txt
cat shots/read.txt
xdotool key Escape
# Copying between apps, the window's own buttons, and closing.
xdotool mousemove $((X + WIDTH - 70)) $((Y + 30)) click 1
sleep 1
import -window root shots/6-maximized.png
xdotool mousemove 1417 30 click 1
sleep 2
if kill -0 $app 2>/dev/null; then echo "It didn't close"; exit 1; fi
cat shots/log.txt
cat "$ROADMAP_DATA_DIR"/roadmaps/*.json
grep -q "Plan a trip" "$ROADMAP_DATA_DIR"/roadmaps/*.json
grep -q "Somewhere warm." "$ROADMAP_DATA_DIR"/roadmaps/*.json
"$try"/Roadmap-*/install.sh --uninstall
test -z "$(find "$PREFIX" -type f ! -name '*.cache')"
