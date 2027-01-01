#!/bin/sh
# Installs Roadmap for you (no password needed), with an entry in the apps menu:
#   ./install.sh
# Takes it away again; your roadmaps stay where they are:
#   ./install.sh --uninstall
# For everyone on this computer: sudo ./install.sh, or PREFIX=/somewhere ./install.sh
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ "$(id -u)" = 0 ]; then usual=/usr/local; else usual=$HOME/.local; fi
prefix=${PREFIX:-$usual}
bin=$prefix/bin
apps=$prefix/share/applications
icons=$prefix/share/icons/hicolor

refresh() {
    # So the menu notices at once, where there are programs for that.
    update-desktop-database "$apps" >/dev/null 2>&1 || true
    gtk-update-icon-cache -q -t "$icons" >/dev/null 2>&1 || true
}

case "${1:-}" in
"") ;;
--uninstall)
    rm -f "$bin/roadmap" "$apps/roadmap.desktop" \
        "$icons/512x512/apps/roadmap.png" "$icons/scalable/apps/roadmap.svg"
    refresh
    echo "Roadmap is uninstalled. Your roadmaps are still in ${XDG_DATA_HOME:-$HOME/.local/share}/roadmap."
    exit 0
    ;;
*)
    echo "Usage: $0 [--uninstall]" >&2
    exit 1
    ;;
esac

if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
    echo "This is Roadmap for Linux on x86-64, and this computer is $(uname -s) on $(uname -m)." >&2
    exit 1
fi

mkdir -p "$bin" "$apps" "$icons/512x512/apps" "$icons/scalable/apps"
# (Put in place in one go, so it can be updated while it's running.)
cp "$here/roadmap" "$bin/.roadmap.new"
chmod 755 "$bin/.roadmap.new"
mv -f "$bin/.roadmap.new" "$bin/roadmap"
cp "$here/roadmap.png" "$icons/512x512/apps/roadmap.png"
cp "$here/roadmap.svg" "$icons/scalable/apps/roadmap.svg"
sed "s|^Exec=.*|Exec=\"$bin/roadmap\"|" "$here/roadmap.desktop" >"$apps/roadmap.desktop"
chmod 644 "$apps/roadmap.desktop" "$icons/512x512/apps/roadmap.png" "$icons/scalable/apps/roadmap.svg"
refresh

echo "Roadmap is installed. Open it from the apps menu, or with $bin/roadmap"
missing=$(ldd "$bin/roadmap" 2>/dev/null | sed -n 's/^[[:space:]]*\(.*\) => not found/\1/p')
# The window system's own libraries are only looked for when it starts.
need="libxkbcommon.so.0"
[ -n "${WAYLAND_DISPLAY:-}" ] || need="$need libxkbcommon-x11.so.0 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6"
if command -v ldconfig >/dev/null 2>&1; then
    for lib in $need; do
        ldconfig -p 2>/dev/null | grep -q "$lib" || missing="$missing $lib"
    done
fi
if [ -n "$missing" ]; then
    echo "It needs some libraries that seem to be missing:" $missing >&2
    echo "On Ubuntu or Debian: sudo apt install libfontconfig1 libfreetype6 libxkbcommon0 libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6" >&2
fi
