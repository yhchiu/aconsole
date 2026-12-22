#!/bin/sh
# Run by rpm.sh in a disposable container.
set -eu
export LC_ALL=C.UTF-8
mode=$1
version=$2
# Container images skip documentation, but regular systems install it.
run_dnf() {
    dnf -y --setopt=install_weak_deps=False --setopt=tsflags= "$@" >/tmp/dnf.log 2>&1 ||
        { tail -20 /tmp/dnf.log; exit 1; }
}
check() {
    test "$(rpm -q --queryformat '%{VERSION}' aconsole)" = "$version"
    test "$(sha256sum </packages/aconsole)" = "$(sha256sum </usr/bin/aconsole)"
    test "$(aconsole --version)" = "aconsole $version"
    rpm -V aconsole
}

if [ "$mode" = dependencies ]; then
    run_dnf install /packages/aconsole.rpm
    check
    for library in libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrandr.so.2 \
        libxkbcommon.so.0 libxkbcommon-x11.so.0 libwayland-client.so.0 libwayland-egl.so.1 \
        libEGL.so.1 libGLESv2.so.2; do
        ldconfig -p | grep -qF "$library " || { echo "Missing dependency for $library" >&2; exit 1; }
    done
    echo "Dependencies passed"
    exit
fi

rpm -qplv /packages/aconsole.rpm |
    awk '$3 != "root" || $4 != "root" || $1 ~ /^.....w/ || $1 ~ /^........w/ { print; bad = 1 } END { exit bad }'
# No earlier release has a package yet. Rebuild this one with an older version,
# another executable and a file that the new version no longer ships.
mkdir /tmp/old
rpm2cpio /packages/aconsole.rpm | (cd /tmp/old && cpio -idm --quiet)
printf '#!/bin/sh\necho old\n' >/tmp/old/usr/bin/aconsole
echo old >/tmp/old/usr/share/doc/aconsole/dropped
{ cat /packages/aconsole.spec; echo /usr/share/doc/aconsole/dropped; } >/tmp/old.spec
rpmbuild -bb --quiet --define "_topdir /tmp/rpmbuild" --define "_rpmdir /tmp" --define "_rpmfilename old.rpm" \
    --define "version 0.0.1" --define "payload /tmp/old" /tmp/old.spec
run_dnf --disablerepo='*' install /tmp/old.rpm
test "$(aconsole)" = old
config="$HOME/.config/aconsole/aconsole.toml"
mkdir -p "$(dirname "$config")"
echo '# synthetic settings' >"$config"
run_dnf --disablerepo='*' install /packages/aconsole.rpm
check
test ! -e /usr/share/doc/aconsole/dropped
for file in LICENSE OFL.txt; do
    test -s "/usr/share/licenses/aconsole/$file"
done
echo "Installation and upgrade passed"

sh /tools/compat/desktop.sh /usr/bin/aconsole

files=$(rpm -ql aconsole | grep aconsole)
run_dnf --disablerepo='*' remove aconsole
for file in $files; do
    test ! -e "$file" || { echo "Left behind $file" >&2; exit 1; }
done
grep -qxF '# synthetic settings' "$config"
echo "Removal passed"
