#!/bin/sh
# Use a host Weston with stable xdg-shell, keeping all client libraries in Debian 10.
set -eu
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
bin=$1
if weston --help | grep -q 'headless-backend.so'; then
    set -- --backend=headless-backend.so --use-pixman
else
    set -- --backend=headless --renderer=pixman
fi
weston "$@" --no-config --socket=compat >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
wpid=$!
cleanup() {
    kill "$wpid" 2>/dev/null || true
    wait "$wpid" || true
    rm -rf "$XDG_RUNTIME_DIR"
}
trap cleanup EXIT
until test -S "$XDG_RUNTIME_DIR/compat"; do
    kill -0 "$wpid" || { tail -10 "$XDG_RUNTIME_DIR/weston.log"; exit 1; }
    sleep .1
done
docker run --rm --network none -v "$bin:/aconsole:ro" \
    -v "$XDG_RUNTIME_DIR/compat:/tmp/wayland:ro" \
    -e WAYLAND_DISPLAY=/tmp/wayland -e ACONSOLE_BENCH=1 -e LIBGL_ALWAYS_SOFTWARE=1 \
    aconsole-test:buster sh -ec '
        XDG_RUNTIME_DIR=$(mktemp -d)
        export XDG_RUNTIME_DIR
        timeout 30 /aconsole -e /bin/sh -c "test -t 0 && sleep 4" >/tmp/adapter
        grep "^adapter " /tmp/adapter
        echo "Debian 10 Wayland client passed"
    '
