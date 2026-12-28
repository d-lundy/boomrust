#!/bin/sh
# Builds dist/boomrust-VERSION-linux-ARCH.deb and .tar.gz, and fails if one is over its limit in
# SPEC.md or needs a newer Linux than Ubuntu 24.04. It runs on Ubuntu 24.04.
# Extra arguments go to cargo, for example: scripts/package-linux.sh --locked
set -eu
cd "$(dirname "$0")/.."

# The first three keep the folders of whoever builds it out of the program. A panic ends the program,
# so nobody reads the tables for unwinding. The last flag packs a long list of addresses.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/boomrust --remap-path-prefix=$HOME=/home -C force-unwind-tables=no -C link-arg=-Wl,-z,pack-relative-relocs"
cargo build --release "$@"
program=${CARGO_TARGET_DIR:-target}/release/boomrust
if strings -a "$program" | grep -m 3 "$HOME/"; then
	echo "The program contains folders of this computer" >&2
	exit 1
fi
# A program needs the glibc it was built with, or a newer one. Ubuntu 24.04 has 2.39.
glibc=$(objdump -T "$program" | grep -oE 'GLIBC_2\.[0-9]+' | sort -uV | tail -n 1)
echo "needs $glibc"
if [ "$(printf '%s\n' "$glibc" GLIBC_2.39 | sort -V | tail -n 1)" != GLIBC_2.39 ]; then
	echo "The program needs a newer Linux than Ubuntu 24.04" >&2
	exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# Releases have x64 only. Elsewhere this makes a package for that computer.
arch=$(uname -m | sed 's/x86_64/x64/')
id=io.github.d-lundy.boomrust
name=boomrust-$version-linux-$arch
rm -rf dist
mkdir -p "dist/$name"

put() { install -D -m "$1" "$2" "dist/$name/$3"; }
put 755 "$program" bin/boomrust
put 644 "packaging/linux/$id.desktop" "share/applications/$id.desktop"
for size in 48 128 256; do
	put 644 "packaging/linux/boomrust-$size.png" "share/icons/hicolor/${size}x$size/apps/$id.png"
done
put 644 packaging/linux/boomrust-symbolic.svg "share/icons/hicolor/symbolic/apps/$id-symbolic.svg"
put 644 packaging/linux/boomrust-awake-symbolic.svg \
	"share/icons/hicolor/symbolic/apps/$id-awake-symbolic.svg"
cat LICENSE packaging/notice/linux >"dist/copyright"
put 644 dist/copyright share/doc/boomrust/copyright
tar -C dist --owner=0 --group=0 --sort=name -czf "dist/$name.tar.gz" "$name"

deb=$(mktemp -d)
mkdir -p "$deb/usr" "$deb/DEBIAN" "$deb/debian"
cp -R "dist/$name/." "$deb/usr/"
# KDE compares this with the program that asks for a picture of the screen, so it needs the folder.
sed -i 's|^Exec=boomrust|Exec=/usr/bin/boomrust|' "$deb/usr/share/applications/$id.desktop"
: >"$deb/debian/control"
# The libraries that the program names, and those it only looks for when it runs.
needs=$(cd "$deb" && dpkg-shlibdeps -O usr/bin/boomrust 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
rm -r "$deb/debian"
cat >"$deb/DEBIAN/control" <<END
Package: boomrust
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: d-lundy <d-lundy@users.noreply.github.com>
Homepage: https://github.com/d-lundy/boomrust
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $needs, fontconfig, libvulkan1, libwayland-client0
Recommends: curl, gstreamer1.0-libav, gstreamer1.0-pipewire, gstreamer1.0-plugins-good, gstreamer1.0-plugins-ugly, mesa-vulkan-drivers, xdg-desktop-portal, xwayland
Suggests: gstreamer1.0-plugins-bad, tesseract-ocr
Section: graphics
Priority: optional
Description: Small, fast toolbox: screenshots, recordings, colors and text from the screen
 Captures a part of the screen, copies or saves it, and draws on it.
END
chmod -R u=rwX,go=rX "$deb"
dpkg-deb --root-owner-group --build "$deb" "dist/$name.deb" >/dev/null
rm -r "$deb"
dpkg-deb --field "dist/$name.deb" Depends
# Nobody may get the program without its license and the notices of the libraries.
tar -xzOf "dist/$name.tar.gz" "$name/share/doc/boomrust/copyright" | cmp - dist/copyright
dpkg-deb --fsys-tarfile "dist/$name.deb" | tar -xO ./usr/share/doc/boomrust/copyright | cmp - dist/copyright

check() {
	size=$(($(stat -c %s "$2") / 1000))
	echo "$1: $size KB, limit $3 KB"
	[ "$size" -le "$3" ] || { echo "$1 is too big" >&2; exit 1; }
}
check "program" "dist/$name/bin/boomrust" 19000
check "deb" "dist/$name.deb" 7000
check "tar.gz" "dist/$name.tar.gz" 8500
