#!/bin/sh
# Print the version from Cargo.toml. With a tag, also require an exact v<version> match.
set -eu
cd "$(dirname "$0")/.."
version=$(python3 - <<'PY'
import re
import sys
import tomllib

with open("Cargo.toml", "rb") as manifest:
    version = tomllib.load(manifest)["package"]["version"]
# Debian, NSIS and the vX.Y.Z tag all share this value. PE version fields hold 16 bits.
part = "(0|[1-9][0-9]*)"
if not re.fullmatch(rf"{part}\.{part}\.{part}", version) or max(map(int, version.split("."))) > 65535:
    sys.exit(f"Expected a stable X.Y.Z version in Cargo.toml, found {version}")
print(version)
PY
)
if [ "$#" -gt 0 ] && [ "$1" != "v$version" ]; then
    echo "Tag $1 does not match version $version in Cargo.toml" >&2
    exit 1
fi
echo "$version"
