"""Measure preferences on a private Xvfb display, in KiB. Diagnostic only."""

import argparse
import os
import select
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

from artifacts import digest
from common import require
from drivers.replies import read_line
from linux_memory import Guard, snapshot

CONFIG = """[window]
initial_columns=120
initial_rows=40
[font]
size=14.0
[cursor]
blink=false
[ui]
language="en"
"""


def xdo(*args):
    return subprocess.check_output(["xdotool", *args], timeout=8, text=True).strip()


def identity(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    require(fields[0] != "Z", "process")
    return pid, fields[19]


def series(rows, count, interval):
    """Sum simultaneous samples only, never the two independent maxima."""
    require(len(rows) == count and count > 0, "samples")
    totals = []
    parent, child = rows[0][1:3]
    for index, (stamp, main, editor, private, extra, swap) in enumerate(rows):
        require(abs(stamp - rows[0][0] - index * interval) < interval / 2, "samples")
        require((main, editor) == (parent, child), "process")
        require(private > 0 and (extra > 0 if child else extra == 0), "samples")
        totals.append(private + extra)
    return statistics.median(totals), max(totals), max(row[-1] for row in rows)


def sample(app, guard, window, count, interval):
    start = time.monotonic()
    rows = []
    for index in range(count):
        stamp = time.monotonic()
        guard.check(app.pid)
        require(xdo("getwindowfocus") == window, "focus")
        main = identity(app.pid)
        private, *_, swap = snapshot(app)
        require(identity(app.pid) == main, "process")
        rows.append((stamp, main, None, private, 0, swap))
        time.sleep(max(0, start + (index + 1) * interval - time.monotonic()))
    return series(rows, count, interval)


def measure(app, guard, action):
    window = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid)).splitlines()[0]
    xdo("windowfocus", window)
    print(read_line(app.stdout), flush=True)
    time.sleep(2)
    print("before", *sample(app, guard, window, 60, 1), flush=True)
    for attempt in range(2):
        start = time.monotonic()
        xdo("key", "ctrl+shift+comma")
        line = read_line(app.stdout, 10)
        if line.startswith("adapter "):
            print(line)
            line = read_line(app.stdout, 10)
        require(line == "settings_frame", "samples")
        print("input_to_frame_ms", round((time.monotonic() - start) * 1000, 1))
        print("open", *sample(app, guard, window, 30, .1), flush=True)
        xdo("key", action)
        time.sleep(1)
        require(not xdo("getwindowname", window).endswith("— Settings"), "focus")
        if not attempt:
            # Discard any redraws from the previous editor.
            while select.select([app.stdout], [], [], 0)[0]:
                require(read_line(app.stdout) == "settings_frame", "samples")
    print("after", *sample(app, guard, window, 60, 1), flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binaries", type=Path, nargs="+")
    parser.add_argument("--save", action="store_true")
    args = parser.parse_args()
    guard = Guard()
    for binary in args.binaries:
        with tempfile.TemporaryDirectory() as work:
            config = Path(work) / "test.toml"
            config.write_text(CONFIG)
            env = dict(os.environ, ACONSOLE_BENCH="1", WAYLAND_DISPLAY="",
                       XDG_CACHE_HOME=work, XDG_RUNTIME_DIR=work)
            print(digest(binary), flush=True)
            with subprocess.Popen(
                [binary.resolve(), "--config", config, "-e", "/bin/cat"],
                cwd=work, env=env, stdout=subprocess.PIPE, bufsize=0,
            ) as app:
                try:
                    measure(app, guard, "ctrl+s" if args.save else "Escape")
                finally:
                    if app.poll() is None:
                        app.terminate()
                        app.wait(timeout=10)


if __name__ == "__main__":
    main()
