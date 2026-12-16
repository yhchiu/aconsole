"""Exercise preferences in a disposable X11 session with synthetic data."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import tomllib

sys.dont_write_bytecode = True
from bench import sample, xdo


def key(*keys):
    xdo("key", "--delay", "50", *keys)
    time.sleep(.25)


def wait_window(window, settings):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        title = xdo("getwindowname", window)
        if title.endswith(("— Settings", "— 設定")) == settings:
            return
        time.sleep(.05)
    raise AssertionError("Settings focus did not change")


def click(window, x, y):
    xdo("mousemove", "--window", window, str(x), str(y), "click", "1")
    time.sleep(.25)


def edit(window, config, original):
    # Fixed Xvfb scale, 80 x 24 terminal. The settings page is independent
    # of the configured terminal typeface.
    geom = xdo("getwindowgeometry", "--shell", window)
    size = dict(line.split("=") for line in geom.splitlines())
    height = int(size["HEIGHT"])
    click(window, int(size["WIDTH"]) - 15, 10)  # Tab bar menu
    key("Left", "Left", "Return")
    wait_window(window, True)
    click(window, 185, 187)  # Show menu bar
    key("Escape")
    wait_window(window, False)
    assert config.read_text() == original

    key("F9")
    wait_window(window, True)
    click(window, 60, 123)  # Shortcuts
    click(window, 235, 280)  # About
    xdo("type", "--delay", "55", "Ctrl+Shift+C")
    key("ctrl+s")
    wait_window(window, True)
    assert config.read_text() == original
    key("ctrl+a")
    xdo("type", "F8")
    time.sleep(.3)
    config.chmod(0o400)
    key("ctrl+s")
    wait_window(window, True)
    assert config.read_text() == original
    config.chmod(0o600)
    key("ctrl+s")
    wait_window(window, False)
    edited = config.read_text()
    assert tomllib.loads(edited)["keys"]["about"] == "F8"
    assert edited.startswith("# hand edited")
    key("F8")
    assert "aconsole — aconsole " in xdo("getwindowname", window)
    key("F9")
    wait_window(window, True)
    click(window, 185, 187)
    external = edited + "\n[font]\nsize = 15.0 # external\n"
    config.write_text(external)
    time.sleep(.6)
    key("ctrl+s")
    wait_window(window, True)
    assert config.read_text() == external
    click(window, 245, height - 20)  # Reload from disk
    click(window, 185, 187)
    key("ctrl+s")
    wait_window(window, False)
    saved = config.read_text()
    assert tomllib.loads(saved)["ui"]["show_menu_bar"] is True
    assert "size = 15.0 # external" in saved
    assert tomllib.loads(saved)["keys"]["about"] == "F8"
    print("cancel, conflict, retry, reload and save ok", flush=True)


def check(lang):
    with tempfile.TemporaryDirectory() as root, tempfile.TemporaryFile() as stats:
        config = Path(root) / "custom.toml"
        source = f"""# hand edited
[ui]
language = "{lang}"
[shell]
program = "/bin/cat"
[window]
initial_columns = 80
initial_rows = 24
[keys]
settings = 'F9'
copy_tab = 'Ctrl+Shift+D'
"""
        config.write_text(source)
        env = dict(os.environ, XDG_RUNTIME_DIR=root, ACONSOLE_BENCH="1")
        with subprocess.Popen(["target/release/aconsole", "--config", config],
                              env=env, stdout=stats) as p:
            try:
                proc = Path("/proc") / str(p.pid)
                window = xdo("search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                xdo("windowfocus", window)
                time.sleep(3)
                key("a", "ctrl+shift+d")  # Warm clipboard ownership before sampling.
                time.sleep(2.5)  # Let the copy notice expire.
                print(lang, "before", flush=True)
                sample(proc, 2)
                key("ctrl+shift+m", "Left", "Left", "Return")
                wait_window(window, True)
                time.sleep(1)
                start = stats.tell()
                print(lang, "open", flush=True)
                sample(proc, 2)
                assert start == stats.tell(), "unexpected idle redraw"
                key("z", "ctrl+shift+t", "Escape")
                wait_window(window, False)
                key("F9")
                wait_window(window, True)
                key("Escape")
                wait_window(window, False)
                assert config.read_text() == source
                key("b", "ctrl+shift+d")
                assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                               timeout=5) == b"ab"
                time.sleep(2.5)
                print(lang, "closed", flush=True)
                sample(proc, 2)
                edit(window, config, source)
                key("ctrl+shift+t")
                key("ctrl+shift+w", "Right", "Return")
                key("ctrl+shift+d")
                assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                               timeout=5) == b"ab"
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
            finally:
                if p.poll() is None:
                    p.terminate()


for locale in ("en", "zh-TW"):
    check(locale)
