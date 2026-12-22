#!/bin/sh
# Move verified downloads into target/dist and refresh SHA256SUMS. Replace every
# earlier file for the same platform and leave the other platform untouched.
set -eu
platform=${1:?usage: replace-dist.sh linux|windows STAGE FILE...}
stage=${2:?}
shift 2
cd "$(dirname "$0")/.."
dist="${CARGO_TARGET_DIR:-target}/dist"
(cd "$stage" && sha256sum "$@") >"$stage/SHA256SUMS"
if [ -f "$dist/SHA256SUMS" ]; then
    awk -v old="^aconsole-.*-$platform-" '$2 !~ old' "$dist/SHA256SUMS" >>"$stage/SHA256SUMS"
fi
rm -f "$dist"/aconsole-*-"$platform"-*
for file in "$@"; do
    mv "$stage/$file" "$dist/"
done
mv "$stage/SHA256SUMS" "$dist/"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
