#!/bin/sh
# Check dispatch and build defaults without requiring Rust, Zig or MinGW.
set -eu
cd "$(dirname "$0")/.."
build="$PWD/tools/build.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat >"$work/cargo" <<'STUB'
#!/bin/sh
set -eu
test -f Cargo.lock
echo "$CARGO_BUILD_JOBS $CARGO_PROFILE_DEV_DEBUG $*"
if [ "${FAIL_AT:-}" = "$1" ]; then exit 42; fi
STUB
chmod +x "$work/cargo"
export PATH="$work:$PATH"
unset CARGO_BUILD_JOBS CARGO_PROFILE_DEV_DEBUG FAIL_AT
cd "$work"
test "$("$build")" = '1 0 build --locked --release'
test "$("$build" dev)" = '1 0 build --locked'
test "$("$build" windows)" = '1 0 build --locked --release --target x86_64-pc-windows-gnu'
test "$("$build" probe-windows)" = '1 0 build --locked --profile diagnostic --features perf-probes --target x86_64-pc-windows-gnu'
test "$(CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=1 "$build" release)" = '2 1 build --locked --release'
test "$("$build" check)" = '1 0 fmt --check
1 0 clippy --locked --all-targets -- -D warnings
1 0 test --locked --all-targets'
status=0
FAIL_AT=clippy "$build" check >/dev/null || status=$?
test "$status" = 42
for mode in linux package-linux; do
    status=0
    FAIL_AT=zigbuild "$build" "$mode" >calls || status=$?
    test "$status" = 42
    grep -qxF '1 0 zigbuild --locked --release --target x86_64-unknown-linux-gnu.2.28' calls
done
if "$build" invalid 2>/dev/null || "$build" dev extra 2>/dev/null; then
    exit 1
fi
