#!/bin/busybox sh
# This file is PID 1 only in the ephemeral QEMU initramfs.
[ "$0" = /init ] || exit 1
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
if [ "${1:-}" = exercise ]; then
    set -eu
    case "$(uname -r)" in 4.19.*) ;; *) exit 1 ;; esac
    test "$(getconf GNU_LIBC_VERSION)" = 'glibc 2.28'
    /aconsole --config /config.toml --title synthetic -e /bin/cat >/tmp/session 2>&1 &
    app=$!
    wait_for() {
        until grep -q "^$1" /tmp/session; do kill -0 "$app"; sleep .3; done
    }
    wait_for adapter
    head -3 /tmp/session
    window=$(xdotool search --sync --pid "$app" | head -1)
    xdotool windowfocus "$window"
    xdotool key F9
    wait_for settings_frame
    # Older xdotool can read the UTF-8 title but miss the em dash in a search.
    editor=$(xdotool search --sync --onlyvisible --name 'Settings$' | head -1)
    test "$(xdotool getwindowname "$editor")" = 'aconsole — Settings'
    child=$(xdotool getwindowpid "$editor")
    test "$child" != "$app"
    xdotool windowfocus "$editor"
    xdotool key Escape
    while test -d "/proc/$child"; do kill -0 "$app"; sleep .1; done
    xdotool windowfocus "$window"
    xdotool key x
    wait_for submit_us
    echo "egui and PTY echo passed"
    xdotool key F8
    until test -s /tmp/child; do kill -0 "$app"; sleep .3; done
    child=$(cat /tmp/child)
    test -d "/proc/$child"
    xdotool key --delay 90 ctrl+shift+w
    sleep 3
    test ! -d "/proc/$child"
    echo "Resistant child reaped"
    xdotool key --delay 90 ctrl+shift+w
    wait "$app"
    exit
fi

[ "$$" = 1 ] || exit 1
b=/bin/busybox
$b mkdir -p /proc /sys /dev /tmp /run
$b mount -t proc proc /proc
$b mount -t sysfs sys /sys
$b mount -t devtmpfs devtmpfs /dev
$b mkdir -p /dev/pts /dev/shm
$b mount -t devpts devpts /dev/pts
$b mount -t tmpfs tmpfs /dev/shm
exec >/dev/ttyS0 2>&1
echo "Booted $(uname -sr) $(getconf GNU_LIBC_VERSION)"
export HOME=/tmp/guest XDG_RUNTIME_DIR=/run/aconsole XDG_CONFIG_HOME=/tmp/guest
export LC_ALL=C.UTF-8 ACONSOLE_BENCH=1 ACONSOLE_SETTINGS_FRAME=1 LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=2
mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
cat > /config.toml <<'TOML'
[window]
initial_columns = 48
initial_rows = 12
[tabs]
confirm_close = false
[keys]
settings = 'F9'
[keys.new_tab_profile]
test = 'F8'
[profiles.test]
program = "/bin/sh"
args = ["-c", "trap '' HUP; echo $$ >/tmp/child; exec sleep 300"]
TOML
mkdir -p /var/lib/xkb /var/log /tmp/.X11-unix
chmod 1777 /tmp /tmp/.X11-unix
export DISPLAY=:2
Xvfb :2 -ac -nolisten tcp -screen 0 800x600x24 >/tmp/xlog 2>&1 &
sleep 2
if timeout 220 sh /init exercise; then
    echo LEGACY_KERNEL_OK
else
    echo LEGACY_KERNEL_FAIL
    tail /tmp/xlog
    tail -20 /tmp/session
fi
$b poweroff -f
