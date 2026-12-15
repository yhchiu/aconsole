#!/bin/sh
# Run from any directory. Keep native and glibc-targeted builds separate.
set -eu
cd "$(dirname "$0")/.."
target=x86_64-unknown-linux-gnu
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
# Avoid inheriting a host linker or target-cpu=native in release artifacts.
unset CARGO_ENCODED_RUSTFLAGS
export RUSTFLAGS="--remap-path-prefix=$PWD=/source --remap-path-prefix=$CARGO_HOME=/cargo"
cargo zigbuild --locked --release --target "$target.2.28"
bin="$CARGO_TARGET_DIR/$target/release/aconsole"
sh tools/check-linux-abi.sh "$bin"
printf 'Linux executable %s\n' "$bin"
