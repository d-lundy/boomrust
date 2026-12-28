#!/bin/sh
# Writes NOTICE: boomrust's own notice, then every library compiled into the Linux, macOS and Windows builds, with its license text.
# The same for each system alone is in packaging/notice. That is what comes with the app there.
set -eu
cd "$(dirname "$0")/.."

# notice FILE TARGET...
notice() {
	file=$1
	shift
	for target; do
		set -- "$@" --target "$target"
		shift
	done
	# In steps of their own, so that a failure stops the script and keeps the old file.
	libraries=$(cargo tree --locked "$@" --edges normal,no-proc-macro \
		--color never --prefix none --format '{p} | {l} | {r}')
	libraries=$(echo "$libraries" | sed 's/ (\*)$//' | grep -v -e '^boomrust ' -e '^$' | LC_ALL=C sort -u)
	texts=$(echo "$libraries" | python3 scripts/license-texts.py)
	{
		cat <<-'END'
			boomrust, a small toolbox for Mac, Windows and Linux
			Copyright (C) 2026 d-lundy

			This program is free software: you can redistribute it and/or modify it under the terms of the
			GNU General Public License, version 3, as published by the Free Software Foundation. No other
			version applies.

			This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
			without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
			See the GNU General Public License for more details.

			The text of that license comes with the program. It is also at <https://www.gnu.org/licenses/>.

			The source code is at https://github.com/d-lundy/boomrust, and that of each release is under the
			tag with its version. Cargo.lock there names every library with its exact version.
			Their source code is at https://crates.io, and that of boomdesign at
			https://github.com/d-lundy/boomdesign.

			The libraries and the icons keep their own licenses, which follow.

		END
		echo "boomrust includes these open-source libraries, unmodified. All but boomdesign are from crates.io."
		echo "Written by scripts/notice.sh. Run it again after changing a dependency."
		echo
		echo "$libraries"
		echo
		echo "The icons are from Lucide (https://lucide.dev). Its license:"
		echo
		cat scripts/lucide-license.txt
		echo
		echo "$texts"
	} >"$file"
}

mac=aarch64-apple-darwin
windows="aarch64-pc-windows-msvc x86_64-pc-windows-msvc"
linux=x86_64-unknown-linux-gnu
mkdir -p packaging/notice
# shellcheck disable=SC2086 # Each word is a target.
notice NOTICE $mac $windows $linux
notice packaging/notice/macos $mac
# shellcheck disable=SC2086
notice packaging/notice/windows $windows
notice packaging/notice/linux $linux
