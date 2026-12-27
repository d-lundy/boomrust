#!/bin/sh
# Fuzzes all targets at the same time: scripts/fuzz.sh [seconds]
# Needs nightly Rust and cargo-fuzz. New finds are in fuzz/artifacts.
set -eu
cd "$(dirname "$0")/.."
seconds=${1:-60}
cargo +nightly fuzz build
for file in fuzz/fuzz_targets/*.rs; do
	target=$(basename "$file" .rs)
	mkdir -p "fuzz/corpus/$target" "fuzz/seeds/$target"
	(
		if cargo +nightly fuzz run "$target" "fuzz/corpus/$target" "fuzz/seeds/$target" -- \
			-max_total_time="$seconds" -timeout=20 -rss_limit_mb=4096 >"fuzz/corpus/$target.log" 2>&1; then
			echo "$target: nothing found. $(grep '^Done' "fuzz/corpus/$target.log")"
		else
			echo "$target: FOUND SOMETHING, see fuzz/corpus/$target.log"
			exit 1
		fi
	) &
	jobs="${jobs:-} $!"
done
result=0
for job in $jobs; do
	wait "$job" || result=1
done
exit $result
