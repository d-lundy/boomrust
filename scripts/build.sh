#!/bin/sh
# Compiles the release program for macOS. scripts/package.sh makes the app from it.
# Extra arguments go to cargo, for example: scripts/build.sh --locked
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=15.2
# Otherwise the program contains the folders of whoever builds it, with their user name.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/boomrust --remap-path-prefix=$HOME=/home"
cargo build --release "$@"
