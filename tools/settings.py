"""Exercise preferences in a disposable X11 session with synthetic data."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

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
"""
        config.write_text(source)
        env = dict(os.environ, XDG_RUNTIME_DIR=root, ACONSOLE_BENCH="1")
        with subprocess.Popen(["target/release/aconsole", "--config", config],
                              env=env, stdout=stats) as p:
            try:
                proc = Path("/proc") / str(p.pid)
                window = xdo("search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                xdo("windowfocus", window)
                time.sleep(2)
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
                key("a", "ctrl+shift+d")
                assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                               timeout=5) == b"a"
                print(lang, "closed", flush=True)
                sample(proc, 2)
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
            finally:
                if p.poll() is None:
                    p.terminate()


for locale in ("en", "zh-TW"):
    check(locale)
