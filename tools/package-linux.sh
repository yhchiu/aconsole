#!/bin/sh
# Produce a standalone executable and an archive from the same checked build.
set -eu
cd "$(dirname "$0")/.."
sh tools/build-linux.sh
target=${CARGO_TARGET_DIR:-target}
bin="$target/x86_64-unknown-linux-gnu/release/aconsole"
dist="$target/dist"
archive=aconsole-linux-x86_64.tar.gz
mkdir -p "$dist"
stage=$(mktemp -d "$dist/.package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/check"
install -m 755 "$bin" "$stage/aconsole"
plan=docs/plans/20261215_aconsole
license=assets/jetbrains-mono/OFL.txt
desktop=assets/aconsole.desktop
vector=assets/icon/aconsole.svg
bitmap=assets/icon/aconsole.png
tar --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" \
    -czf "$stage/$archive" LICENSE README.md examples/aconsole.toml "$license" \
    "$desktop" "$vector" "$bitmap" \
    "$plan/plan.md" "$plan/spec.md" "$plan/acceptance.md" "$plan/verification.md" \
    -C "$stage" aconsole
tar -xzf "$stage/$archive" -C "$stage/check"
test -x "$stage/check/aconsole"
cmp "$bin" "$stage/check/aconsole"
for file in LICENSE "$license" "$desktop" "$vector" "$bitmap"; do
    cmp "$file" "$stage/check/$file"
done
grep -qxF 'Exec=aconsole' "$stage/check/$desktop"
grep -qxF 'Icon=aconsole' "$stage/check/$desktop"
sh tools/check-linux-abi.sh "$stage/check/aconsole"
(cd "$stage" && sha256sum aconsole "$archive") >"$stage/SHA256SUMS"
if [ -f "$dist/SHA256SUMS" ]; then
    # Preserve checksums from independent builds, including Windows.
    awk -v archive="$archive" '$2 != archive && $2 != "aconsole"' \
        "$dist/SHA256SUMS" >>"$stage/SHA256SUMS"
fi
mv "$stage/aconsole" "$stage/$archive" "$stage/SHA256SUMS" "$dist/"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
