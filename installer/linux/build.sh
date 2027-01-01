#!/bin/sh
# Builds dist/Roadmap-<version>-linux-x64.tar.gz: the app, and a script that installs it.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=Roadmap-$version-linux-x64
cargo build --release --locked -p roadmap
out=target/linux/$name
rm -rf "$out"
mkdir -p "$out/licenses" dist
cp "${CARGO_TARGET_DIR:-target}/release/roadmap" installer/linux/install.sh installer/linux/roadmap.desktop "$out/"
cp data/icons/sketch.png "$out/roadmap.png"
cp data/icons/sketch.svg "$out/roadmap.svg"
cp data/fonts/*LICENSE.txt data/lucide-LICENSE.txt "$out/licenses/"
chmod 755 "$out/roadmap" "$out/install.sh"
cat >"$out/README.txt" <<'T'
Roadmap for Linux

Install:    ./install.sh              (for you only; no password needed)
Uninstall:  ./install.sh --uninstall  (your roadmaps are kept)

Or just run ./roadmap from here.
T
tar -C target/linux --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"
ls -l "dist/$name.tar.gz"
