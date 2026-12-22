#!/bin/sh
# Build, archive and verify the portable Linux release before replacing the previous one.
set -eu
cd "$(dirname "$0")/.."
version=$(sh tools/version.sh)
sh tools/build-linux.sh
target=${CARGO_TARGET_DIR:-target}
bin="$target/x86_64-unknown-linux-gnu/release/aconsole"
dist="$target/dist"
archive="aconsole-$version-linux-x86_64.tar.gz"
mkdir -p "$dist"
stage=$(mktemp -d "$dist/.package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/check"
install -m 755 "$bin" "$stage/aconsole"
license=assets/jetbrains-mono/OFL.txt
desktop=assets/aconsole.desktop
vector=assets/icon/aconsole.svg
bitmap=assets/icon/aconsole.png
tar --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" \
    -czf "$stage/$archive" LICENSE examples/aconsole.toml "$license" \
    "$desktop" "$vector" "$bitmap" README*.md docs/*.md docs/images/*/*.png \
    -C "$stage" aconsole
tar -xzf "$stage/$archive" -C "$stage/check"
test -x "$stage/check/aconsole"
cmp "$bin" "$stage/check/aconsole"
for file in LICENSE "$license" "$desktop" "$vector" "$bitmap" \
    README*.md docs/*.md docs/images/*/*.png; do
    cmp "$file" "$stage/check/$file"
done
grep -qxF 'Exec=aconsole' "$stage/check/$desktop"
grep -qxF 'Icon=aconsole' "$stage/check/$desktop"
sh tools/check-linux-abi.sh "$stage/check/aconsole"
test "$("$stage/check/aconsole" --version)" = "aconsole $version"
sh tools/replace-dist.sh linux "$stage" "$archive"
