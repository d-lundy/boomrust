#!/bin/sh
# Puts the signing certificate into a new keychain, for the release workflow:
#   scripts/import-certificate.sh <new keychain file>
# Reads MACOS_CERTIFICATE (a .p12 file as base64) and MACOS_CERTIFICATE_PASSWORD. The keychain gets a
# random password that is not kept, so it works only until it locks. Delete it when done.
# It changes the list of keychains that programs search, so it runs only on GitHub's computers.
set -eu
if [ "${GITHUB_ACTIONS:-}" != true ]; then
	echo "This is only for the release workflow. It would change the keychains of this Mac." >&2
	exit 1
fi
umask 077
keychain=$1
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT

printf %s "$MACOS_CERTIFICATE" | base64 -D >"$folder/certificate.p12"
password=$(openssl rand -hex 24)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 1800 "$keychain"
security unlock-keychain -p "$password" "$keychain"
# Only codesign may use the key, and without asking.
security import "$folder/certificate.p12" -k "$keychain" -f pkcs12 \
	-P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null

# codesign finds only certificates in keychains on this list. Those that are there already stay.
security list-keychains -d user | sed 's/^ *"//; s/"$//' >"$folder/list"
set -- "$keychain"
while IFS= read -r other; do set -- "$@" "$other"; done <"$folder/list"
security list-keychains -d user -s "$@"
security list-keychains -d user
