#!/bin/sh
# Produce the portable archive and the DEB and RPM packages from the same checked build.
set -eu
umask 022
cd "$(dirname "$0")/.."
version=$(sh tools/version.sh)
sh tools/build-linux.sh
target=${CARGO_TARGET_DIR:-target}
bin="$target/x86_64-unknown-linux-gnu/release/aconsole"
dist="$target/dist"
archive="aconsole-$version-linux-x86_64.tar.gz"
deb="aconsole-$version-linux-amd64.deb"
rpm="aconsole-$version-linux-x86_64.rpm"
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-0}"
mkdir -p "$dist"
stage=$(mktemp -d "$dist/.package.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/check"
install -m 755 "$bin" "$stage/aconsole"
license=assets/jetbrains-mono/OFL.txt
desktop=assets/aconsole.desktop
vector=assets/icon/aconsole.svg
bitmap=assets/icon/aconsole.png
tar --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" \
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

root="$stage/deb"
share="$root/usr/share"
install -D -m 755 "$bin" "$root/usr/bin/aconsole"
install -D -m 644 "$desktop" "$share/applications/aconsole.desktop"
install -D -m 644 "$vector" "$share/icons/hicolor/scalable/apps/aconsole.svg"
install -D -m 644 "$bitmap" "$share/icons/hicolor/512x512/apps/aconsole.png"
install -D -m 644 examples/aconsole.toml "$share/doc/aconsole/examples/aconsole.toml"
cp -a "$root" "$stage/rpm"
{
    cat packaging/debian/copyright
    # Indent the font license as a DEP-5 paragraph, with " ." for empty lines.
    sed -e 's/[[:space:]]*$//' -e 's/^$/./' -e 's/^/ /' "$license"
} >"$share/doc/aconsole/copyright"
size=$(du -sk --apparent-size "$root/usr" | cut -f1)
mkdir "$root/DEBIAN"
# Only linked libraries appear in the ELF file. winit and wgpu load the rest at run time.
cat >"$root/DEBIAN/control" <<CONTROL
Package: aconsole
Version: $version
Architecture: amd64
Maintainer: aconsole contributors <https://github.com/yhchiu/aconsole>
Installed-Size: $size
Depends: libc6 (>= 2.28), libgcc-s1 | libgcc1, libx11-xcb1, libxkbcommon-x11-0, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-egl1, libegl1, libgles2
Recommends: libgl1-mesa-dri, libvulkan1, mesa-vulkan-drivers, fonts-noto-cjk
Section: x11
Priority: optional
Homepage: https://github.com/yhchiu/aconsole
Description: lightweight terminal emulator
 aconsole keeps CPU and memory use low while many tabs stay open for a long
 time. It supports X11 and Wayland, and its interface is available in English
 and Traditional Chinese.
CONTROL
# Debian 10 and 11 cannot read the zstd members that Ubuntu's dpkg-deb writes by default.
dpkg-deb --root-owner-group -Zxz --build "$root" "$stage/$deb"
dpkg-deb --extract "$stage/$deb" "$stage/check/deb"
cmp "$bin" "$stage/check/deb/usr/bin/aconsole"
test "$(dpkg-deb --field "$stage/$deb" Version)" = "$version"

install -D -m 644 LICENSE "$stage/rpm/usr/share/licenses/aconsole/LICENSE"
install -D -m 644 "$license" "$stage/rpm/usr/share/licenses/aconsole/OFL.txt"
# Use an absolute path and a private work area instead of ~/rpmbuild.
top=$(cd "$stage" && pwd)
rpmbuild -bb --quiet --target x86_64 --define "_topdir $top/rpmbuild" --define "_rpmdir $top" \
    --define "_rpmfilename $rpm" --define "_buildhost localhost" \
    --define "version $version" --define "payload $top/rpm" packaging/rpm/aconsole.spec
mkdir "$stage/check/rpm"
rpm2cpio "$stage/$rpm" | (cd "$stage/check/rpm" && cpio -idm --quiet)
cmp "$bin" "$stage/check/rpm/usr/bin/aconsole"
test "$(rpm -qp --queryformat '%{VERSION}' "$stage/$rpm")" = "$version"
sh tools/replace-dist.sh linux "$stage" "$archive" "$deb" "$rpm"
