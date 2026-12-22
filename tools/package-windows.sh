#!/bin/sh
# Produce the portable ZIP and the installer from the same checked build.
set -eu
cd "$(dirname "$0")/.."
version=$(sh tools/version.sh)
sh tools/build.sh windows
target=${CARGO_TARGET_DIR:-target}
bin="$target/x86_64-pc-windows-gnu/release/aconsole.exe"
dist="$target/dist"
archive="aconsole-$version-windows-x86_64.zip"
setup="aconsole-$version-windows-x86_64-setup.exe"
mkdir -p "$dist"
stage=$(mktemp -d "$dist/.package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT

python3 - "$version" "$bin" "$stage/$archive" <<'PY'
from pathlib import Path
from struct import unpack_from
import sys
from zipfile import ZIP_DEFLATED, ZipFile


def check_version(data):
    # windres stores the version strings from build.rs as UTF-16 pairs of key and value.
    for key in ("FileVersion", "ProductVersion"):
        start = data.find(f"{key}\0".encode("utf-16-le"))
        value = data[start + 2 * len(key):start + 2 * len(key) + 64].decode("utf-16-le", "replace")
        if start < 0 or value.strip("\0").split("\0")[0] != version:
            raise SystemExit(f"Expected {key} {version} in aconsole.exe")


def check_gui(data, icon):
    offset = int.from_bytes(data[60:64], "little")
    pe = data[offset:offset + 24]
    # The optional header follows the PE signature and 20-byte COFF header.
    optional = data[offset + 24:offset + 24 + 70]
    machine = int.from_bytes(pe[4:6], "little")
    magic = int.from_bytes(optional[:2], "little")
    subsystem = int.from_bytes(optional[68:70], "little")
    if not data.startswith(b"MZ") or not pe.startswith(b"PE\0\0"):
        raise SystemExit("Expected a Windows PE executable")
    if (machine, magic, subsystem) != (0x8664, 0x20B, 2):
        raise SystemExit("Expected a Windows x86-64 GUI executable")

    # Resource compilers split an ICO into one RT_ICON payload per size.
    reserved, kind, count = unpack_from("<HHH", icon)
    if (reserved, kind) != (0, 1) or not count:
        raise SystemExit("Invalid application icon")
    for index in range(count):
        length, start = unpack_from("<II", icon, 6 + 16 * index + 8)
        frame = icon[start:start + length]
        if not length or len(frame) != length or frame not in data:
            raise SystemExit(f"Missing application icon frame {index} in aconsole.exe")


version = sys.argv[1]
exe, archive = map(Path, sys.argv[2:])
icon = Path("assets/icon/aconsole.ico")
paths = [
    Path("LICENSE"), Path("examples/aconsole.toml"), Path("assets/jetbrains-mono/OFL.txt"),
    icon, Path("assets/icon/aconsole.png"),
]
# Ship the guides that the README links to, in both languages.
for pattern in ("README*.md", "docs/*.md", "docs/images/*/*.png"):
    paths.extend(sorted(Path().glob(pattern)))
files = {path.as_posix(): path for path in paths}
files["aconsole.exe"] = exe

with ZipFile(archive, "w", ZIP_DEFLATED) as package:
    for name, path in files.items():
        package.write(path, name)
with ZipFile(archive) as package:
    if package.namelist() != list(files):
        raise SystemExit("Unexpected Windows ZIP contents")
    for name, path in files.items():
        data = package.read(name)
        if data != path.read_bytes():
            raise SystemExit(f"ZIP verification failed for {name}")
        if name == "aconsole.exe":
            check_gui(data, icon.read_bytes())
            check_version(data)
PY

makensis -V2 -WX -NOCD -DVERSION="$version" -DEXE="$bin" -DOUT="$stage/$setup" packaging/installer.nsi
sh tools/replace-dist.sh windows "$stage" "$archive" "$setup"
