#!/bin/sh
# Builds dist/boomrust.app and dist/boomrust.dmg, and fails if one is over its limit in SPEC.md.
# Signs with the certificate "boomrust" from the keychain, so that the Screen Recording permission
# stays after an update. Without it the signature is ad hoc, and each build needs the permission again.
# With BOOMRUST_KEYCHAIN=<file> the certificate must be in that keychain, or nothing is built.
# With BOOMRUST_BUILT=<file> it packages that program and compiles nothing.
# Extra arguments go to cargo, for example: scripts/package.sh --locked
set -eu
cd "$(dirname "$0")/.."

keychain=${BOOMRUST_KEYCHAIN:-}
if security find-identity -p codesigning ${keychain:+"$keychain"} | grep -q '"boomrust"'; then
	certificate=yes
elif [ -n "$keychain" ]; then
	echo "The certificate boomrust is not in $keychain" >&2
	exit 1
else
	certificate=no
fi

program=${BOOMRUST_BUILT:-}
if [ -z "$program" ]; then
	scripts/build.sh "$@"
	program=${CARGO_TARGET_DIR:-target}/release/boomrust
fi

app=dist/boomrust.app
rm -rf dist
mkdir -p "$app/Contents/MacOS"
cp packaging/Info.plist "$app/Contents/Info.plist"
install -m 755 "$program" "$app/Contents/MacOS/boomrust"
if strings -a "$app/Contents/MacOS/boomrust" | grep -m 3 -E '/Users/|/Volumes/'; then
	echo "The program contains folders of this Mac" >&2
	exit 1
fi
mkdir "$app/Contents/Resources"
cp LICENSE packaging/boomrust.icns "$app/Contents/Resources/"
cp packaging/notice/macos "$app/Contents/Resources/NOTICE"
# The hardened runtime keeps other programs from putting code into boomrust, which may see the screen.
set -- --force --options runtime --entitlements packaging/boomrust.entitlements
if [ "$certificate" = yes ]; then
	codesign "$@" --timestamp=none ${keychain:+--keychain "$keychain"} --sign boomrust "$app"
	signature="certificate boomrust"
else
	codesign "$@" --sign - "$app"
	signature="AD HOC. Do not share this build: updates would lose the Screen Recording permission"
fi
codesign --verify --strict "$app"
codesign --display --verbose "$app" 2>&1 | grep -q 'flags=.*runtime' || { echo "The app has no hardened runtime" >&2; exit 1; }
if strings -a "$app/Contents/MacOS/boomrust" | grep -q BOOMRUST_BENCH; then
	echo "This build is for measuring. Do not share it: other programs can see the screen with it."
	[ -z "$keychain" ] || exit 1
fi

image=$(mktemp -d)
cp -R "$app" "$image/"
ln -s /Applications "$image/Applications"
# Nobody may get the program without its license and the notices of the libraries.
for file in LICENSE NOTICE; do
	[ -s "$image/boomrust.app/Contents/Resources/$file" ] || { echo "$file is missing" >&2; exit 1; }
done
hdiutil create -quiet -volname boomrust -srcfolder "$image" -format ULMO dist/boomrust.dmg
rm -r "$image"

check() {
	size=$(find "$2" -type f -exec stat -f %z {} + | awk '{ sum += $1 } END { printf "%d", sum / 1000 }')
	echo "$1: $size KB, limit $3 KB"
	[ "$size" -le "$3" ] || { echo "$1 is too big" >&2; exit 1; }
}
echo "signature: $signature"
check "app" "$app" 7050
check "disk image" dist/boomrust.dmg 4000
