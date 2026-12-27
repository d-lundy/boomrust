#!/bin/sh
# Draws packaging/boomrust.icns and the icons for Linux again. Only needed after changing the mark or the icon.
set -eu
cd "$(dirname "$0")/.."
folder=$(mktemp -d)
mkdir "$folder/boomrust.iconset"
cargo run --quiet --example icon "$folder/boomrust.iconset"
iconutil --convert icns "$folder/boomrust.iconset" --output packaging/boomrust.icns
rm -r "$folder"
cargo run --quiet --example icon packaging/linux linux
