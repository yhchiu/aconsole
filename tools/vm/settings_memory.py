"""Measure preferences on a private Xvfb display, in KiB. Diagnostic only."""

import argparse
import os
import select
import signal
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
import tomllib

from artifacts import digest
from common import require
from drivers.replies import read_line
from linux_memory import Guard, mappings, snapshot

CONFIG = """[window]
initial_columns=120
initial_rows=40
[font]
size=14.0
[cursor]
blink=false
[ui]
language="en"
[keys]
settings="F9"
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


def children(pid):
    found = set()
    for path in Path("/proc", str(pid), "task").glob("*/children"):
        try:
            found.update(path.read_text().split())
        except FileNotFoundError:
            pass
    return found


def current_editor(app):
    found = []
    for pid in children(app.pid):
        args = Path("/proc", pid, "cmdline").read_bytes().split(b"\0")
        if args[1:3] == [b"--settings", b"--config"]:
            found.append(identity(pid))
    require(len(found) <= 1, "process")
    return found[0] if found else None


def memory(key):
    with Path("/proc", str(key[0]), "smaps_rollup").open() as stream:
        private, *_, swap = mappings(stream)
    require(identity(key[0]) == key, "process")
    return private, swap


def capture(main, editor):
    stamp = time.monotonic()
    private, swap = memory(main)
    extra, other_swap = memory(editor) if editor else (0, 0)
    return stamp, main, editor, private, extra, swap + other_swap


def sample(app, guard, window, count, interval, editor=None):
    start = time.monotonic()
    rows = []
    main = identity(app.pid)
    for index in range(count):
        guard.check(app.pid, editor)
        require(xdo("getwindowfocus") == window, "focus")
        rows.append(capture(main, editor))
        time.sleep(max(0, start + (index + 1) * interval - time.monotonic()))
    summary = series(rows, count, interval)
    return (*summary, *(statistics.median(row[k] for row in rows) for k in (3, 4)))


def open_editor(app, guard, window):
    require(xdo("getwindowfocus") == window, "focus")
    main = identity(app.pid)
    start = time.monotonic()
    xdo("key", "--delay", "25", "F9")
    peak = 0
    editor = None
    while time.monotonic() < start + 10:
        editor = editor or current_editor(app)
        row = capture(main, editor)
        peak = max(peak, row[3] + row[4])
        if select.select([app.stdout], [], [], .05)[0]:
            line = read_line(app.stdout)
            if line.startswith("adapter "):
                print(line)
                continue
            require(line == "settings_frame", "samples")
            break
    else:
        print("timeout", "child", bool(editor), "focus", xdo("getwindowfocus") == window,
              "failed", "failed" in xdo("getwindowname", window), flush=True)
        raise TimeoutError("first frame")
    latency = round((time.monotonic() - start) * 1000, 1)
    editor = editor or current_editor(app)
    guard.check(app.pid, editor)
    target = window
    if editor:
        target = xdo("search", "--sync", "--onlyvisible", "--pid", editor[0])
        xdo("windowfocus", target)
    require(xdo("getwindowname", target).endswith("— Settings"), "focus")
    return target, editor, latency, peak


def close_editor(app, target, window, editor, save, config):
    require(xdo("getwindowfocus") == target, "focus")
    if save:
        # Ctrl+S needs a modification. Toggle twice to keep the same appearance.
        xdo("mousemove", "--window", target, "360", "215")
        time.sleep(.1)
        xdo("mousemove", "--window", target, "185", "187")
        time.sleep(.15)
        xdo("click", "--repeat", "2", "--delay", "300", "1")
        time.sleep(.3)
    xdo("key", "ctrl+s" if save else "Escape")
    deadline = time.monotonic() + 8
    while (Path("/proc", editor[0]).exists() if editor else
           xdo("getwindowname", window).endswith("— Settings")):
        require(time.monotonic() < deadline, "timeout")
        time.sleep(.025)
    xdo("windowfocus", window)
    if save:
        require(tomllib.loads(config.read_text())["ui"]["show_menu_bar"] is False, "config")
    else:
        require(config.read_text() == CONFIG, "config")
    while select.select([app.stdout], [], [], 0)[0]:
        require(read_line(app.stdout) == "settings_frame", "samples")


def measure(app, guard, args, config):
    window = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid)).splitlines()[0]
    xdo("windowfocus", window)
    require(read_line(app.stdout) == "adapter X11 Cpu", "samples")
    time.sleep(2)
    initial = children(app.pid)
    require(len(initial) == 1, "process")
    proc = Path("/proc", str(app.pid))
    print("mappings before", *snapshot(app))
    if not args.cycles:
        print("before", *sample(app, guard, window, 60, 1), flush=True)
    for attempt in range(100 if args.cycles else 2):
        target, editor, latency, peak = open_editor(app, guard, window)
        if args.cycles:
            require(editor is not None, "process")
            time.sleep(.1)
        else:
            print("input_to_frame_ms", latency, "startup_peak", peak, flush=True)
            print("open", *sample(app, guard, target, 30, .1, editor), flush=True)
        close_editor(app, target, window, editor, args.save, config)
        time.sleep(.15 if args.cycles else 1)
        require(children(app.pid) == initial, "process")
        guard.check(app.pid)
        if args.cycles and (attempt + 1) % 10 == 0:
            print("cycle", attempt + 1, *memory(identity(app.pid)),
                  *(len(list((proc / name).iterdir())) for name in ("task", "fd")), flush=True)
    if not args.cycles:
        print("after", *sample(app, guard, window, 60, 1), flush=True)
    print("mappings after", *snapshot(app), flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binaries", type=Path, nargs="+")
    parser.add_argument("--save", action="store_true")
    parser.add_argument("--cycles", action="store_true")
    args = parser.parse_args()
    guard = Guard()
    require(len(guard.owned) == 2, "environment")
    for binary in args.binaries:
        with tempfile.TemporaryDirectory() as work:
            config = Path(work) / "test.toml"
            config.write_text(CONFIG)
            env = dict(os.environ, ACONSOLE_BENCH="1", ACONSOLE_SETTINGS_FRAME="1", WAYLAND_DISPLAY="",
                       XDG_CACHE_HOME=work, XDG_RUNTIME_DIR=work)
            print(digest(binary), flush=True)
            with subprocess.Popen(
                [binary.resolve(), "--config", config, "-e", "/bin/cat"],
                cwd=work, env=env, stdout=subprocess.PIPE, bufsize=0,
            ) as app:
                try:
                    measure(app, guard, args, config)
                finally:
                    if app.poll() is None:
                        # The editor normally outlives its parent. On test failure,
                        # signal only an editor still owned by this workload.
                        for pid in children(app.pid):
                            try:
                                fd = os.pidfd_open(int(pid))
                                try:
                                    cmd = Path("/proc", pid, "cmdline").read_bytes()
                                    if pid in children(app.pid) and cmd.split(b"\0")[1:2] == [b"--settings"]:
                                        signal.pidfd_send_signal(fd, signal.SIGTERM)
                                finally:
                                    os.close(fd)
                            except (FileNotFoundError, ProcessLookupError):
                                pass
                        app.terminate()
                        app.wait(timeout=10)


if __name__ == "__main__":
    main()
