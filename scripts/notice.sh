#!/bin/sh
# Writes NOTICE: boomrust's own notice, then every library compiled into the Linux, macOS and Windows builds, with its license text.
set -eu
cd "$(dirname "$0")/.."
# In a step of its own, so that a failure stops the script and keeps the old NOTICE.
libraries=$(cargo tree --locked --target aarch64-apple-darwin \
	--target aarch64-pc-windows-msvc --target x86_64-pc-windows-msvc \
	--target x86_64-unknown-linux-gnu --edges normal,no-proc-macro \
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
		Their source code is at https://crates.io.

		The libraries and the icons keep their own licenses, which follow.

	END
	echo "boomrust includes these open-source libraries from crates.io, unmodified."
	echo "Written by scripts/notice.sh. Run it again after changing a dependency."
	echo
	echo "$libraries"
	echo
	echo "The icons are from Lucide (https://lucide.dev). Its license:"
	echo
	cat scripts/lucide-license.txt
	echo
	echo "$texts"
} >NOTICE
