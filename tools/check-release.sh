#!/bin/sh
# Require exactly the downloads for the current version, all intact.
set -eu
cd "$(dirname "$0")/.."
version=$(sh tools/version.sh)
dist=${1:-"${CARGO_TARGET_DIR:-target}/dist"}
files="aconsole-$version-linux-amd64.deb
aconsole-$version-linux-x86_64.rpm
aconsole-$version-linux-x86_64.tar.gz
aconsole-$version-windows-x86_64-setup.exe
aconsole-$version-windows-x86_64.zip"
fail() {
    printf '%s\n' "$1" >&2
    exit 1
}
export LC_ALL=C
expected=$(printf '%s\nSHA256SUMS\n' "$files" | sort)
[ "$(find "$dist" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort)" = "$expected" ] || fail "Expected exactly these files in $dist
$expected"
for file in $expected; do
    if [ ! -f "$dist/$file" ] || [ -L "$dist/$file" ] || [ ! -s "$dist/$file" ]; then
        fail "Expected a non-empty regular file at $dist/$file"
    fi
done
[ "$(awk '{ print $2 }' "$dist/SHA256SUMS" | sort)" = "$files" ] || fail "SHA256SUMS must list every download once"
(cd "$dist" && sha256sum --check --strict SHA256SUMS)
