#!/bin/sh
# Run by deb.sh in a disposable container.
set -eu
export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8
mode=$1
version=$2
# Slim images skip documentation, but regular systems install it.
rm -f /etc/dpkg/dpkg.cfg.d/docker
install() {
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends "$1" >/tmp/apt.log 2>&1 ||
        { tail -20 /tmp/apt.log; exit 1; }
}
check() {
    test "$(dpkg-query -W -f '${Status} ${Version}' aconsole)" = "install ok installed $version"
    cmp /packages/aconsole /usr/bin/aconsole
    test "$(aconsole --version)" = "aconsole $version"
    test -z "$(dpkg --verify aconsole)"
}

if [ "$mode" = dependencies ]; then
    install /packages/aconsole.deb
    check
    for library in libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrandr.so.2 \
        libxkbcommon.so.0 libxkbcommon-x11.so.0 libwayland-client.so.0 libwayland-egl.so.1 \
        libEGL.so.1 libGLESv2.so.2; do
        ldconfig -p | grep -qF "$library " || { echo "Missing dependency for $library" >&2; exit 1; }
    done
    echo "Dependencies passed"
    exit
fi

dpkg-deb --contents /packages/aconsole.deb |
    awk '$2 != "root/root" || $1 ~ /^.....w/ || $1 ~ /^........w/ { print; bad = 1 } END { exit bad }'
# No earlier release has a package yet. Relabel this one with an older version,
# another executable and a file that the new version no longer ships.
dpkg-deb --raw-extract /packages/aconsole.deb /tmp/old
sed -i 's/^Version: .*/Version: 0.0.1/' /tmp/old/DEBIAN/control
printf '#!/bin/sh\necho old\n' >/tmp/old/usr/bin/aconsole
echo old >/tmp/old/usr/share/doc/aconsole/dropped
dpkg-deb --build /tmp/old /tmp/old.deb >/dev/null
install /tmp/old.deb
test "$(aconsole)" = old
config="$HOME/.config/aconsole/aconsole.toml"
mkdir -p "$(dirname "$config")"
echo '# synthetic settings' >"$config"
install /packages/aconsole.deb
check
test ! -e /usr/share/doc/aconsole/dropped
grep -q 'SIL OPEN FONT LICENSE' /usr/share/doc/aconsole/copyright
echo "Installation and upgrade passed"

sh /tools/compat/desktop.sh /usr/bin/aconsole

files=$(dpkg -L aconsole | grep aconsole)
apt-get purge -y aconsole >/dev/null
for file in $files; do
    test ! -e "$file" || { echo "Left behind $file" >&2; exit 1; }
done
grep -qxF '# synthetic settings' "$config"
echo "Removal passed"
