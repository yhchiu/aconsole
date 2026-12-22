#!/bin/sh
# Install, upgrade, run and remove the RPM in disposable containers.
set -eu
cd "$(dirname "$0")/../.."
image=${1:?usage: rpm.sh fedora:45|almalinux:8|almalinux:9|almalinux:10}
case "$image" in
    fedora:45|almalinux:9) desktops="x11 wayland" ;;
    almalinux:8) desktops=x11 ;;
    almalinux:10) desktops=wayland ;;
    *) echo "Unsupported image" >&2; exit 2 ;;
esac
version=$(sh tools/version.sh)
dist="${CARGO_TARGET_DIR:-target}/dist"
(cd "$dist" && sha256sum -c --ignore-missing SHA256SUMS)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$dist/aconsole-$version-linux-x86_64.tar.gz" -C "$work" aconsole
cp "$dist/aconsole-$version-linux-x86_64.rpm" "$work/aconsole.rpm"
cp packaging/rpm/aconsole.spec "$work/"
tag=$(echo "$image" | tr : -)
docker build --build-arg image="$image" --target clean -t "aconsole-clean:$tag" - <tools/compat/rpm.Dockerfile
docker build --build-arg image="$image" -t "aconsole-test:$tag" - <tools/compat/rpm.Dockerfile
# dnf resolves the dependencies from the network on a system without desktop libraries.
timeout 300 docker run --rm -v "$PWD/tools:/tools:ro" -v "$work:/packages:ro" \
    "aconsole-clean:$tag" sh /tools/compat/rpm-guest.sh dependencies "$version"
# The second image already has the test desktop, so the rest runs offline.
timeout 200 docker run --rm --network none -v "$PWD/tools:/tools:ro" -v "$work:/packages:ro" \
    -e DESKTOPS="$desktops" "aconsole-test:$tag" sh /tools/compat/rpm-guest.sh desktop "$version"
