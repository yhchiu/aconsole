#!/bin/sh
# Keep compiler concurrency and development debug information small on low-RAM hosts.
set -eu
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
if ! command -v cargo >/dev/null 2>&1 && [ -n "${CARGO_HOME:-}" ]; then
    export PATH="$CARGO_HOME/bin:$PATH"
fi

usage() {
    echo 'Usage: tools/build.sh [release|dev|check|windows|package-windows|probe-windows|probe-heap|probe-linux|linux|package-linux]'
}

if [ "$#" -gt 1 ]; then
    usage >&2
    exit 2
fi
case "${1-release}" in
    release) exec cargo build --locked --release ;;
    dev) exec cargo build --locked ;;
    check)
        cargo fmt --check
        cargo clippy --locked --all-targets -- -D warnings
        exec cargo test --locked --all-targets
        ;;
    windows) exec cargo build --locked --release --target x86_64-pc-windows-gnu ;;
    package-windows) exec sh tools/package-windows.sh ;;
    probe-linux) exec cargo build --locked --profile diagnostic --features perf-probes ;;
    probe-heap) exec cargo build --locked --profile diagnostic --features heap-probes --target x86_64-pc-windows-gnu ;;
    probe-windows) exec cargo build --locked --profile diagnostic --features perf-probes --target x86_64-pc-windows-gnu ;;
    linux) exec sh tools/build-linux.sh ;;
    package-linux) exec sh tools/package-linux.sh ;;
    -h|--help) usage ;;
    *) usage >&2; exit 2 ;;
esac
