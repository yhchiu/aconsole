#!/bin/sh
# Run in a disposable Debian container. Only a synthetic PTY is used.
set -eu
export LC_ALL=C.UTF-8 LIBGL_ALWAYS_SOFTWARE=1 ACONSOLE_BENCH=1 ACONSOLE_SETTINGS_FRAME=1
bin=$1
case "${2:-}" in
    x11)
        "$bin" --config "$XDG_RUNTIME_DIR/test.toml" --title synthetic -e /bin/cat >"$XDG_RUNTIME_DIR/x11" &
        app=$!
        trap 'kill "$app" 2>/dev/null || true' EXIT
        wait_for() {
            until grep -q "^$1" "$XDG_RUNTIME_DIR/x11"; do
                kill -0 "$app"
                sleep .1
            done
        }
        window=$(xdotool search --sync --pid "$app" | head -1)
        xdotool windowfocus "$window"
        wait_for adapter
        xdotool key F9
        wait_for 'settings_frame$'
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
        xdotool key --delay 60 ctrl+shift+w
        wait "$app"
        trap - EXIT
        grep '^adapter ' "$XDG_RUNTIME_DIR/x11"
        echo "X11, egui and PTY echo passed"
        exit
        ;;
esac

cat /etc/debian_version
getconf GNU_LIBC_VERSION
uname -r
dpkg-query -W libgl1-mesa-dri mesa-vulkan-drivers libwayland-client0 libxkbcommon-x11-0
sh "$(dirname "$0")/../check-linux-abi.sh" "$bin"
deps=$(ldd -r "$bin" 2>&1)
if printf '%s\n' "$deps" | grep -E 'not found|undefined symbol'; then exit 1; fi

XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR HOME="$XDG_RUNTIME_DIR" XDG_CONFIG_HOME="$XDG_RUNTIME_DIR"
cat >"$XDG_RUNTIME_DIR/test.toml" <<'TOML'
[ui]
language = "en"
[window]
initial_columns = 64
initial_rows = 20
[tabs]
confirm_close = false
[keys]
settings = "F9"
TOML
unset WAYLAND_DISPLAY DISPLAY
timeout 60 xvfb-run -a sh "$0" "$bin" x11
export WAYLAND_DISPLAY=aconsole-test
if weston --help | grep -q 'headless-backend.so'; then
    set -- --backend=headless-backend.so --use-pixman
else
    set -- --backend=headless --renderer=pixman
fi
weston "$@" --no-config --socket="$WAYLAND_DISPLAY" >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
wpid=$!
trap 'kill "$wpid" 2>/dev/null || true; wait "$wpid" || true' EXIT
until test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; do
    kill -0 "$wpid" || { tail -10 "$XDG_RUNTIME_DIR/weston.log"; exit 1; }
    sleep .1
done
if weston --version | grep -q '^weston 5\.'; then
    # Weston 5 only advertises zxdg_shell_v6. Test selection with both displays.
    timeout 60 xvfb-run -a sh "$0" "$bin" x11
    echo "Weston 5 fallback passed"
    exit
fi
timeout 30 "$bin" --config "$XDG_RUNTIME_DIR/test.toml" \
    -e /bin/sh -c 'test -t 0 && printf "Wayland PTY\n" && sleep 4' >"$XDG_RUNTIME_DIR/wayland"
grep '^adapter ' "$XDG_RUNTIME_DIR/wayland"
echo "Wayland startup and exit passed"
