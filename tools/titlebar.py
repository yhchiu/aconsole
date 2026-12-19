"""Run in a dedicated Xvfb and D-Bus session with xfwm4 and xdotool installed."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
from bench import xdo


def wait_for(condition, description):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        if condition():
            return
        time.sleep(.1)
    raise AssertionError(description)


def exercise(binary, root):
    config = root / "test.toml"

    def save(hide):
        config.write_text(f"[window]\nhide_title_bar = {str(hide).lower()}\n"
                          "[keys]\ncopy_tab = 'Ctrl+Shift+D'\n")

    save(True)
    with subprocess.Popen([binary, "--config", config, "-e", "/bin/cat"]) as app:
        try:
            win = xdo("search", "--onlyvisible", "--sync", "--pid", str(app.pid))
            xdo("windowactivate", "--sync", win)

            def prop(name):
                return subprocess.check_output(["xprop", "-id", win, name], text=True)

            def geometry():
                info = xdo("getwindowgeometry", "--shell", win)
                fields = dict(line.split("=") for line in info.splitlines())
                return tuple(int(fields[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))

            def frameless():
                return "= 0, 0, 0, 0" in prop("_NET_FRAME_EXTENTS")

            def maximized():
                return "_NET_WM_STATE_MAXIMIZED_VERT" in prop("_NET_WM_STATE")

            def click(x, repeat=1):
                xdo("mousemove", "--window", win, str(x), "15",
                    "click", "--repeat", str(repeat), "--delay", "120", "1")

            def drag(x, y):
                xdo("mousemove", "--window", win, str(x), str(y),
                    "mousedown", "1", "sleep", ".1",
                    "mousemove_relative", "5", "5", "sleep", ".2",
                    "mousemove_relative", "45", "38", "sleep", ".2", "mouseup", "1")

            wait_for(lambda: xdo("getwindowname", win).startswith("aconsole — "), "first frame")
            wait_for(frameless, "startup decorations")
            xdo("key", "a")
            save(False)
            wait_for(lambda: not frameless(), "show title bar")
            save(True)
            wait_for(frameless, "hide title bar")
            time.sleep(.3)
            x, y, width, height = geometry()
            drag(430, 15)
            wait_for(lambda: geometry()[:2] != (x, y), "drag blank tab bar")
            drag(width - 1, height - 1)
            wait_for(lambda: geometry()[2] > width and geometry()[3] > height, "corner resize")
            time.sleep(.3)
            width = geometry()[2]
            click(430, repeat=2)
            wait_for(maximized, "double-click maximize")
            click(geometry()[2] - 45)
            wait_for(lambda: not maximized() and geometry()[2] == width, "restore button")
            click(width - 75)
            wait_for(lambda: "_NET_WM_STATE_HIDDEN" in prop("_NET_WM_STATE"), "minimize")
            xdo("windowactivate", "--sync", win)
            xdo("key", "F11")
            wait_for(lambda: "_NET_WM_STATE_FULLSCREEN" in prop("_NET_WM_STATE"), "enter fullscreen")
            xdo("key", "F11")
            wait_for(lambda: "_NET_WM_STATE_FULLSCREEN" not in prop("_NET_WM_STATE")
                     and frameless() and geometry()[2] == width, "leave fullscreen")
            xdo("key", "b", "ctrl+shift+d")
            time.sleep(.3)
            assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                           timeout=5) == b"ab"
            click(width - 15)
            xdo("key", "Right", "Return")
            assert app.wait(timeout=5) == 0
            print("title bar, drag, resize, maximize, restore, minimize, F11, PTY and close ok")
        finally:
            if app.poll() is None:
                app.terminate()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        os.environ.pop("WAYLAND_DISPLAY", None)
        os.environ.update(HOME=temp, XDG_CONFIG_HOME=temp, XDG_RUNTIME_DIR=temp)
        with subprocess.Popen(["xfwm4", "--compositor=off"]) as wm:
            try:
                wait_for(lambda: "window id" in subprocess.check_output(
                    ["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], text=True), "window manager")
                exercise(sys.argv[1] if len(sys.argv) > 1 else "target/release/aconsole", Path(temp))
            finally:
                wm.terminate()
