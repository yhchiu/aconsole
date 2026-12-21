"""Run under a dedicated Xvfb server with a debug or release executable."""

import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time
import tomllib

from bench import xdo
from titlebar import wait_for


def check(binary, default):
    with tempfile.TemporaryDirectory() as root:
        env = dict(os.environ, XDG_CONFIG_HOME=root, XDG_RUNTIME_DIR=root,
                   WAYLAND_DISPLAY="missing-compositor", ACONSOLE_SETTINGS_FRAME="1")
        args = [binary, "--settings"]
        path = Path(root, "aconsole/aconsole.toml" if default else "new dir/設定 檔.toml")
        if not default:
            args.extend(["--config", path.relative_to(root)])
        else:
            path.parent.mkdir()
            path.write_text('[window]\nremember=true\n[shell]\nprogram="/bin/cat"\n')
        with subprocess.Popen(args, env=env, cwd=root, stdout=subprocess.PIPE) as app:
            try:
                assert select.select([app.stdout], [], [], 20)[0]
                assert app.stdout.readline().strip() == b"settings_frame"
                wins = xdo("search", "--onlyvisible", "--pid", str(app.pid)).splitlines()
                assert len(wins) == 1
                proc = Path("/proc", str(app.pid))
                assert not any(p.read_text() for p in (proc / "task").glob("*/children"))
                assert not any("ptmx" in os.readlink(p) for p in (proc / "fd").iterdir())
                xdo("windowfocus", wins[0])
                time.sleep(.2)
                if not default:
                    xdo("mousemove", "--window", wins[0], "185", "187")
                    time.sleep(.2)
                    xdo("click", "1")
                    time.sleep(.3)
                    xdo("key", "Escape")
                    wait_for(lambda: xdo("getwindowname", wins[0]).endswith(
                        ("— Unsaved settings", "— 尚未儲存的設定")), "close prompt")
                    assert not path.exists()
                xdo("key", "Escape" if default else "ctrl+s")
                assert app.wait(timeout=10) == 0
                assert path.exists() and not path.with_name("aconsole-window.toml").exists()
                if not default:
                    assert tomllib.loads(path.read_text())["ui"]["show_menu_bar"] is True
            finally:
                if app.poll() is None:
                    app.kill()


for use_default in (True, False):
    check(Path(sys.argv[1]).resolve(), use_default)
