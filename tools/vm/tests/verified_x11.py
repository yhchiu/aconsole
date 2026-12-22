"""Run in a dedicated Xvfb with a locked release and real PTYs."""

import json
import os
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from linux_desktop import kiosk_size, linux
from replies import InvalidSample, read_line, verified


def exercise(scenario):
    # Only the background PTY produces the expected line. The foreground
    # deliberately never answers, including after an overlapping input.
    helper = """import os,tty
tty.setraw(0)
open("ready","w").close()
while os.read(0,1): pass
"""
    producer = """import time
while True:
 print('LAB00000001!',flush=True)
 open("noise","w").close()
 time.sleep(.05)
"""
    cfg = f"""
[shell]
program="python3"
args=["-c",{json.dumps(helper)}]
[profiles.output]
program="python3"
args=["-c",{json.dumps(producer)}]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"""
    linux.start(cfg)
    try:
        linux.wait(Path("ready").exists)
        linux.extra("ctrl+shift+g", 2)
        linux.wait(Path("noise").exists)
        linux.key("alt+1")
        linux.key("x")
        if scenario == "tab_change":
            linux.key("alt+2")
        if scenario == "overlap":
            linux.key("x")
        try:
            verified(read_line(linux.app.stdout), 1)
        except InvalidSample as error:
            if str(error) == scenario:
                print("ok", scenario)
                return
            raise
        raise AssertionError("invalid timing accepted")
    finally:
        linux.stop()
        linux.app.stdout.close()


def check_geometry(visible):
    # Verify the Wayland kiosk dimensions against an unconstrained X11 window.
    try:
        state = linux.menu_start(linux.benchmark_config(), visible, local=True)
        actual = tuple(state[4:6])
        expected = kiosk_size(visible, legacy=False)
        if actual != expected:
            raise AssertionError(f"120 × 40 grid needs {actual}, expected {expected}")
        print("ok", "visible" if visible else "hidden", *actual)
    finally:
        linux.stop()
        linux.app.stdout.close()


if __name__ == "__main__":
    root = Path.cwd()
    for scenario in ("tab_change", "overlap", "timeout", "geometry"):
        with tempfile.TemporaryDirectory() as folder:
            os.environ.update(XDG_RUNTIME_DIR=folder, XDG_CONFIG_HOME=folder)
            os.chdir(folder)
            try:
                Path("aconsole").symlink_to(root / "target/release/aconsole")
                if scenario == "geometry":
                    check_geometry(False)
                    check_geometry(True)
                else:
                    exercise(scenario)
            finally:
                os.chdir(root)
