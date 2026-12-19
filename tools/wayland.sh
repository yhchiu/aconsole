#!/bin/sh
# Exercise winit and wgpu under an isolated compositor using synthetic output.
set -eu
unset DISPLAY
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
export WAYLAND_DISPLAY=aconsole-test
export XDG_CONFIG_HOME="$XDG_RUNTIME_DIR"
export ACONSOLE_BENCH=1
weston --backend=headless --renderer=pixman --no-config --width=1600 --height=1080 \
    --socket="$WAYLAND_DISPLAY" >"$XDG_RUNTIME_DIR/compositor.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
until test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; do
    kill -0 "$pid"
    sleep .1
done
for lang in en zh-TW; do
    printf '[ui]\nlanguage="%s"\nshow_menu_bar=true\n' "$lang" >"$XDG_RUNTIME_DIR/test.toml"
    if [ "$lang" = zh-TW ]; then
        printf '[window]\nhide_title_bar=true\n' >>"$XDG_RUNTIME_DIR/test.toml"
    fi
    target/release/aconsole --config "$XDG_RUNTIME_DIR/test.toml" \
        -e /bin/sh -c 'printf "\033[32mabc 中文\033[m\n"; sleep 3' >"$XDG_RUNTIME_DIR/adapter"
    grep '^adapter ' "$XDG_RUNTIME_DIR/adapter"
    printf '%s ok\n' "$lang"
done
