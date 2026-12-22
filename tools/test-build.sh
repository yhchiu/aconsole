#!/bin/sh
# Check dispatch and build defaults without requiring Rust, Zig or MinGW.
set -eu
cd "$(dirname "$0")/.."
build="$PWD/tools/build.sh"
repo=$PWD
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

# Exercise packaging from outside the repository with an isolated Cargo target.
export CARGO_TARGET_DIR="$work/output with spaces"
bin="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/aconsole.exe"
dist="$CARGO_TARGET_DIR/dist"
archive=aconsole-windows-x86_64.zip
mkdir -p "$(dirname "$bin")" "$dist"
python3 - "$bin" "$repo/assets/icon/aconsole.ico" <<'PY'
from pathlib import Path
import struct
import sys

image = bytearray(512)
image[:2] = b"MZ"
struct.pack_into("<I", image, 60, 128)
struct.pack_into("<4sH", image, 128, b"PE\0\0", 0x8664)
struct.pack_into("<H", image, 128 + 24, 0x20B)
struct.pack_into("<H", image, 128 + 24 + 68, 2)
# Simulate the resource compiler copying the frame payloads into the PE.
icon = Path(sys.argv[2]).read_bytes()
count = struct.unpack_from("<H", icon, 4)[0]
image.extend(icon[6 + 16 * count:])
Path(sys.argv[1]).write_bytes(image)
PY
(cd "$dist" && echo linux >aconsole && sha256sum aconsole >SHA256SUMS)
"$build" package-windows >calls
grep -qxF '1 0 build --locked --release --target x86_64-pc-windows-gnu' calls
printf 'second build' >>"$bin"
"$build" package-windows >/dev/null
python3 - "$dist/$archive" "$bin" "$repo" <<'PY'
from pathlib import Path
import sys
from zipfile import ZipFile

archive, exe, repo = map(Path, sys.argv[1:])
files = ["LICENSE", "examples/aconsole.toml", "assets/jetbrains-mono/OFL.txt"]
files.extend(["assets/icon/aconsole.ico", "assets/icon/aconsole.png"])
guides = [repo / "README.md", *(p for p in repo.glob("docs/*.md") if not p.name.endswith(".zh-TW.md"))]
assert repo / "docs/installation.md" in guides
for guide in guides:
    name = guide.relative_to(repo).as_posix()
    files.extend([name, name.removesuffix(".md") + ".zh-TW.md"])
images = [p.relative_to(repo / "docs/images") for p in repo.glob("docs/images/en/*.png")]
assert images
files.extend(f"docs/images/{lang}/{p.name}" for lang in ("en", "zh-TW") for p in images)
with ZipFile(archive) as package:
    assert sorted(package.namelist()) == sorted(files + ["aconsole.exe"])
    assert package.read("aconsole.exe") == exe.read_bytes()
    for name in files:
        assert package.read(name) == (repo / name).read_bytes()
PY
(cd "$dist" && sha256sum aconsole "$archive" | sort >expected-sums && sort SHA256SUMS | cmp expected-sums -)
cp "$dist/SHA256SUMS" expected
status=0
FAIL_AT=build "$build" package-windows >/dev/null || status=$?
test "$status" = 42
# Reject a stale executable without the expected icon before publishing the ZIP.
cp "$bin" "$work/with-icon.exe"
truncate -s 512 "$bin"
if "$build" package-windows >/dev/null 2>&1; then exit 1; fi
cmp expected "$dist/SHA256SUMS"
cp "$work/with-icon.exe" "$bin"
# The console subsystem must not replace the last good GUI package.
printf '\003' | dd of="$bin" bs=1 seek=$((128 + 24 + 68)) conv=notrunc 2>/dev/null
if "$build" package-windows >/dev/null 2>&1; then exit 1; fi
cmp expected "$dist/SHA256SUMS"
(cd "$dist" && sha256sum -c SHA256SUMS)

if "$build" invalid 2>/dev/null || "$build" dev extra 2>/dev/null; then
    exit 1
fi
