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
    time.sleep(.25)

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
""")
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root)
        with subprocess.Popen(["target/release/aconsole"], env=env) as p:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)
                time.sleep(1)
                key("ctrl+shift+m", "Right", "Escape")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>"
                key("ctrl+shift+a", "ctrl+shift+3")
                assert b"abc&lt;123&gt;" in clipboard("text/html")
                assert clipboard() == b"abc<123>"
                key("Escape", "ctrl+shift+v")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>abc<123>"
                key("ctrl+shift+t")
                key("ctrl+shift+w", "Return")
                key("ctrl+shift+w", "Right", "Return")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>abc<123>"
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
                print(lang, "ok")
            finally:
                if p.poll() is None:
                    p.terminate()

for locale in ("en", "zh-TW"):
    smoke(locale)
