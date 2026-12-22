#!/bin/sh
# Install, upgrade, run and remove the Debian package in disposable containers.
set -eu
cd "$(dirname "$0")/../.."
suite=${1:?usage: deb.sh buster|bullseye|bookworm|trixie}
case "$suite" in
    buster|bullseye|bookworm|trixie) ;;
    *) echo "Unsupported Debian suite" >&2; exit 2 ;;
esac
version=$(sh tools/version.sh)
dist="${CARGO_TARGET_DIR:-target}/dist"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$dist/aconsole-$version-linux-x86_64.tar.gz" -C "$work" aconsole
cp "$dist/aconsole-$version-linux-amd64.deb" "$work/aconsole.deb"
docker build --build-arg suite="$suite" --target clean -t "aconsole-clean:$suite" - <tools/compat/Dockerfile
docker build --build-arg suite="$suite" -t "aconsole-test:$suite" - <tools/compat/Dockerfile
# apt resolves the dependencies from the network on a system without desktop libraries.
timeout 240 docker run --rm -v "$PWD/tools:/tools:ro" -v "$work:/packages:ro" \
    "aconsole-clean:$suite" sh /tools/compat/deb-guest.sh dependencies "$version"
# The second image already has the test desktop, so the rest runs offline.
timeout 200 docker run --rm --network none -v "$PWD/tools:/tools:ro" -v "$work:/packages:ro" \
    "aconsole-test:$suite" sh /tools/compat/deb-guest.sh desktop "$version"
