"""Synthetic desktop checks. Run inside a disposable Xvfb display."""
import os
from pathlib import Path
import subprocess
import tempfile
import time

def run(*args):
    return subprocess.check_output(args, timeout=10)

def key(*keys):
    run("xdotool", "key", "--delay", "35", *keys)
    time.sleep(.45)

def clipboard(kind="UTF8_STRING"):
    return run("xclip", "-selection", "clipboard", "-o", "-target", kind)

def smoke(lang):
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "aconsole"
        config.mkdir()
        (config / "aconsole.toml").write_text(f"""
[ui]
language = "{lang}"
[shell]
program = "/bin/sh"
args = ["-c", "printf 'abc<123>'; exec /bin/cat"]
[window]
initial_columns = 80
initial_rows = 24
[keys]
copy_tab = "Ctrl+Shift+D"
""")
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root)
        with subprocess.Popen(["target/release/aconsole"], env=env) as p:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)
                time.sleep(3)
                key("ctrl+shift+m", "Right", "Escape")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>"
                # The context menu consumes navigation without pasting or typing.
                run("xdotool", "mousemove", "--window", window, "200", "150", "click", "3")
                key("Down", "Escape", "ctrl+shift+d")
                assert clipboard() == b"abc<123>"
                key("ctrl+shift+a", "ctrl+shift+3")
                assert b"abc&lt;123&gt;" in clipboard("text/html")
                assert clipboard() == b"abc<123>"
                key("Escape", "ctrl+shift+v")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>abc<123>"
                run("xdotool", "keydown", "ctrl+shift", "click", "3", "keyup", "ctrl+shift")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>" * 4
                key("ctrl+shift+t")
                key("ctrl+shift+w", "Return")
                key("ctrl+shift+w", "Right", "Return")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>" * 4
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
                print(lang, "ok")
            finally:
                if p.poll() is None:
                    p.terminate()

for locale in ("en", "zh-TW"):
    smoke(locale)

def reload_and_restore():
    import tomllib
    with tempfile.TemporaryDirectory() as root:
        file = Path(root) / "custom.toml"
        mapping = Path(root) / "keys.toml"
        config = """
[window]
remember = true
[general]
keymap_file = 'keys.toml'
[profiles.demo]
program = '/bin/cat'
[keys]
copy_tab = 'F7'
"""
        file.write_text(config)
        mapping.write_text("[keys]\ncopy_screen='F6'")
        env = dict(os.environ, XDG_RUNTIME_DIR=root)
        command = ["target/release/aconsole", "--config", file, "--title", "Synthetic",
                   "--profile", "demo", "--working-directory", root, "-e", "/bin/sh", "-c",
                   "printf '%s' \"$1\"; exec /bin/cat", "fixture", "--flag two"]
        for first in (True, False):
            with subprocess.Popen(command, env=env) as p:
                try:
                    window = run("xdotool", "search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                    run("xdotool", "windowfocus", window)
                    time.sleep(3)
                    assert b"Synthetic" in run("xdotool", "getwindowname", window)
                    if first:
                        run("xdotool", "windowsize", window, "720", "480")
                        key("F7")
                        assert clipboard() == b"--flag two"
                        key("x")
                        mapping.write_text("[keys]\ncopy_screen='F7'")
                        time.sleep(.8)
                        key("F6")
                        assert clipboard() == b"--flag twox"
                        mapping.write_text("[keys]\ncopy_screen='F8'")
                        file.write_text(config + "\n[cursor]\nshape='bar'\nblink=true\n")
                        time.sleep(.8)
                        key("y", "F8")
                        assert clipboard() == b"--flag twoxy"
                        key("ctrl+shift+i", "ctrl+shift+i", "F11", "F11")
                        run("xdotool", "windowsize", window, "720", "480")
                    else:
                        assert b"720x480" in run("xdotool", "getwindowgeometry", window)
                    key("ctrl+shift+w", "Right", "Return")
                    assert p.wait(timeout=5) == 0
                    geo = tomllib.loads((file.parent / "aconsole-window.toml").read_text())
                    assert set(geo) <= {"width", "height", "pos", "dpi"}
                    assert (geo["width"], geo["height"]) == (720, 480)
                finally:
                    if p.poll() is None:
                        p.terminate()
        print("launch, reload and restore ok")

reload_and_restore()


def unavailable_display():
    # Restrict the loader to an empty Vulkan driver list on this desktop only.
    with tempfile.TemporaryDirectory() as root:
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root,
                   WGPU_BACKEND="vulkan", VK_DRIVER_FILES=os.devnull,
                   VK_ICD_FILENAMES=os.devnull)
        for lang in ("en", "zh-TW"):
            config = Path(root) / "test.toml"
            config.write_text(f'[ui]\nlanguage="{lang}"')
            with subprocess.Popen(["target/release/aconsole", "--config", config,
                                   "-e", "/bin/cat"], env=env) as app:
                try:
                    w = run("xdotool", "search", "--sync", "--pid", str(app.pid)).splitlines()[0]
                    run("xdotool", "windowfocus", w)
                    for event in ("x", "F5", "Return"):
                        key(event)
                        assert b"F5" in run("xdotool", "getwindowname", w)
                        assert app.poll() is None
                finally:
                    app.terminate()
        print("unavailable display and retry ok")


unavailable_display()
