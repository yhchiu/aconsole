#!/bin/sh
# Check dispatch, build defaults and packaging without Rust, Zig or MinGW.
# Packaging itself needs Python 3.11, dpkg-deb, rpmbuild,
# cpio, makensis, 7z and desktop-file-validate.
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

# The manifest is the only version source. A tag must repeat it exactly.
version=$(sh "$repo/tools/version.sh")
test "$(sh "$repo/tools/version.sh" "v$version")" = "$version"
for tag in "$version" "v$version-rc.1" "v$version.0" v0.0.0 "V$version" ''; do
    if sh "$repo/tools/version.sh" "$tag" 2>/dev/null; then exit 1; fi
done
mkdir -p manifest/tools
cp "$repo/tools/version.sh" manifest/tools/
for invalid in 1.2 1.2.3-beta.1 01.2.3 1.2.65536 '1.2.3 '; do
    printf '[package]\nversion = "%s"\n' "$invalid" >manifest/Cargo.toml
    if sh manifest/tools/version.sh 2>/dev/null; then exit 1; fi
done
printf '[package]\nversion = "10.20.30"\n' >manifest/Cargo.toml
test "$(sh manifest/tools/version.sh v10.20.30)" = 10.20.30

# Exercise packaging from outside the repository with an isolated Cargo target.
export CARGO_TARGET_DIR="$work/output with spaces"
bin="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/aconsole.exe"
dist="$CARGO_TARGET_DIR/dist"
archive="aconsole-$version-windows-x86_64.zip"
setup="aconsole-$version-windows-x86_64-setup.exe"
mkdir -p "$(dirname "$bin")" "$dist"
python3 - "$bin" "$repo/assets/icon/aconsole.ico" "$version" <<'PY'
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
for key in ("FileVersion", "ProductVersion"):
    image.extend(f"{key}\0\0{sys.argv[3]}\0".encode("utf-16-le"))
Path(sys.argv[1]).write_bytes(image)
PY
other="aconsole-$version-linux-x86_64.tar.gz"
stale=aconsole-0.0.1-windows-x86_64.zip
(cd "$dist" && echo linux >"$other" && echo old >"$stale" && sha256sum "$other" "$stale" >SHA256SUMS)
"$build" package-windows >calls
test ! -e "$dist/$stale"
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
7z x -so "$dist/$setup" aconsole.exe 2>/dev/null | cmp "$bin" -
(cd "$dist" && sha256sum "$other" "$archive" "$setup" | sort >"$work/expected-sums" && sort SHA256SUMS | cmp "$work/expected-sums" -)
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
# Reject an executable left over from another version.
python3 - "$bin" "$version" <<'PY'
from pathlib import Path
import sys

exe = Path(sys.argv[1])
exe.write_bytes(exe.read_bytes().replace(sys.argv[2].encode("utf-16-le"), "9.9.9".encode("utf-16-le")))
PY
if "$build" package-windows >/dev/null 2>&1; then exit 1; fi
cmp expected "$dist/SHA256SUMS"
cp "$work/with-icon.exe" "$bin"
# The console subsystem must not replace the last good GUI package.
printf '\003' | dd of="$bin" bs=1 seek=$((128 + 24 + 68)) conv=notrunc 2>/dev/null
if "$build" package-windows >/dev/null 2>&1; then exit 1; fi
cmp expected "$dist/SHA256SUMS"
(cd "$dist" && sha256sum -c SHA256SUMS)

# A script stands in for the Linux executable, so replace the ELF inspection too.
bin="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/aconsole"
archive="aconsole-$version-linux-x86_64.tar.gz"
deb="aconsole-$version-linux-amd64.deb"
rpm="aconsole-$version-linux-x86_64.rpm"
mkdir -p "$(dirname "$bin")"
printf '#!/bin/sh\necho "aconsole %s"\n' "$version" >"$bin"
chmod +x "$bin"
cat >"$work/readelf" <<'STUB'
#!/bin/sh
cat <<'ELF'
  Class:                             ELF64
  Machine:                           Advanced Micro Devices X86-64
      [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
  0x0010:   Name: GLIBC_2.28  Flags: none  Version: 2
ELF
STUB
chmod +x "$work/readelf"
(cd "$dist" && echo old >aconsole-0.0.1-linux-x86_64.tar.gz)
"$build" package-linux >/dev/null
test ! -e "$dist/aconsole-0.0.1-linux-x86_64.tar.gz"
tar -xzf "$dist/$archive" -O aconsole | cmp "$bin" -
dpkg-deb --fsys-tarfile "$dist/$deb" | tar -xO ./usr/bin/aconsole | cmp "$bin" -
test "$(dpkg-deb --field "$dist/$deb" Package Version Architecture)" = "Package: aconsole
Version: $version
Architecture: amd64"
ar t "$dist/$deb" | grep -qxF data.tar.xz
rpm2cpio "$dist/$rpm" | cpio -i --quiet --to-stdout ./usr/bin/aconsole | cmp "$bin" -
test "$(rpm -qp --queryformat '%{NAME} %{VERSION} %{ARCH} %{PAYLOADCOMPRESSOR}' "$dist/$rpm")" = "aconsole $version x86_64 xz"
desktop-file-validate "$repo/assets/aconsole.desktop"
# Both platforms are complete, so this is exactly what a release uploads.
sh "$repo/tools/check-release.sh" "$dist"
cp "$dist/SHA256SUMS" expected
echo 'echo "aconsole 9.9.9"' >"$bin"
if "$build" package-linux >/dev/null 2>&1; then exit 1; fi
cmp expected "$dist/SHA256SUMS"
(cd "$dist" && sha256sum -c SHA256SUMS)

if "$build" invalid 2>/dev/null || "$build" dev extra 2>/dev/null; then
    exit 1
fi
