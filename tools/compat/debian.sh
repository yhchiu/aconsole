#!/bin/sh
# Build only the test environment. Every suite consumes the same package.
set -eu
cd "$(dirname "$0")/../.."
suite=${1:?usage: debian.sh buster|bullseye|bookworm|trixie}
case "$suite" in
    buster|bullseye|bookworm|trixie) ;;
    *) echo "Unsupported Debian suite" >&2; exit 2 ;;
esac
dist="${CARGO_TARGET_DIR:-target}/dist"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$dist/aconsole-linux-x86_64.tar.gz" -C "$work" aconsole
cmp "$dist/aconsole" "$work/aconsole"
docker build --build-arg suite="$suite" -t "aconsole-test:$suite" - <tools/compat/Dockerfile
timeout 150 docker run --rm --network none \
    -v "$PWD/tools:/tools:ro" -v "$work/aconsole:/aconsole:ro" \
    "aconsole-test:$suite" sh /tools/compat/desktop.sh /aconsole
if [ "$suite" = buster ]; then
    timeout 60 sh tools/compat/modern-wayland.sh "$work/aconsole"
fi
