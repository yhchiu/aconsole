"""Measure preferences on a private Xvfb display, in KiB. Diagnostic only."""

import argparse
import os
import select
import signal
from pathlib import Path
import statistics
import subprocess
import tempfile
import threading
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


def phases(rows, marks, interval):
    """Split continuous samples at marks, so no change of stage hides a peak."""
    names = [name for _, name in marks[:-1]]
    require(names and all(a[0] < b[0] for a, b in zip(marks, marks[1:])), "samples")
    require(rows and rows[0][0] <= marks[0][0] and rows[-1][0] >= marks[-1][0], "samples")
    result = []
    for previous, row in zip(rows, rows[1:]):
        require(0 < row[0] - previous[0] < interval * 6, "samples")
        require(row[1] == previous[1], "process")
        require(row[2] == previous[2] or None in (row[2], previous[2]), "process")
        require(row[6] >= previous[6], "samples")
        require(row[2] != previous[2] or row[7] >= previous[7], "samples")
    for name, (start, _), (end, _) in zip(names, marks, marks[1:]):
        # Keep the sample just before the stage: CPU time is a difference.
        first = max(i for i, row in enumerate(rows) if row[0] <= start)
        part = [row for row in rows[first:] if row[0] <= end]
        inside = part[1:]
        require(inside, "samples")
        for row in inside:
            require(row[3] > 0 and (row[4] > 0 if row[2] else row[4] == 0), "samples")
        totals = [row[3] + row[4] for row in inside]
        # A process that appears brings its whole CPU time, one that leaves none.
        editor = sum(row[7] - (old[7] if old[2] else 0) for old, row in zip(part, inside) if row[2])
        result.append((name, len(inside), round((end - start) * 1000), statistics.median(totals),
                       max(totals), part[-1][6] - part[0][6], editor))
    return result


def ranks(values):
    """Median, nearest-rank P95, and maximum."""
    require(values, "samples")
    values = sorted(values)
    return values[(len(values) - 1) // 2], values[(95 * len(values) - 1) // 100], values[-1]


def shown(line, cause):
    """A list on screen: microseconds from the input, matches, and reads of the library."""
    fields = line.split()
    require(len(fields) == 5 and fields[:2] == ["font_list", cause], "samples")
    us, matches, reads = map(int, fields[2:])
    require(us > 0 and reads == 1, "samples")
    return us, matches


def ticks(key):
    if key is None:
        return 0
    fields = Path("/proc", str(key[0]), "stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) * 1000 // os.sysconf("SC_CLK_TCK")


class Trace:
    """Sample both processes in the background while the driver sends input."""

    def __init__(self, main, interval=.05):
        self.main, self.editor, self.interval = main, None, interval
        self.rows, self.marks, self.error = [], [], None
        self.stopping = threading.Event()
        self.thread = threading.Thread(target=self.run)
        self.thread.start()

    def run(self):
        try:
            while not self.stopping.wait(self.interval):
                editor = self.editor
                try:
                    row = capture(self.main, editor)
                    self.rows.append((*row, ticks(self.main), ticks(editor)))
                except (FileNotFoundError, ProcessLookupError):
                    # Only the settings window may close during a trace.
                    require(editor is not None and Path("/proc", str(self.main[0])).exists(), "process")
                    self.editor = None
        except Exception as error:
            self.error = error

    def mark(self, name):
        require(self.error is None and self.thread.is_alive(), "samples")
        # A stage starts after its first sample, never between two of them.
        count = len(self.rows)
        while len(self.rows) == count:
            require(self.error is None, "samples")
            time.sleep(.002)
        self.marks.append((time.monotonic(), name))

    def finish(self):
        self.mark("end")
        time.sleep(self.interval * 3)
        self.stopping.set()
        self.thread.join(5)
        require(self.error is None and not self.thread.is_alive(), "samples")
        return phases(self.rows, self.marks, self.interval)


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
        xdo("mousemove", "--window", target, "517", "169")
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


def click(window, x, y):
    xdo("mousemove", "--window", window, str(x), str(y))
    time.sleep(.1)
    xdo("click", "1")


def fonts(app, guard, config, field):
    """Trace the font page, then prove the typed name reached the file."""
    window = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid)).splitlines()[0]
    xdo("windowfocus", window)
    require(read_line(app.stdout) == "adapter X11 Cpu", "samples")
    time.sleep(2)
    main = identity(app.pid)
    for name in ("Trace Mono", "Trace Sans"):
        trace = Trace(main)
        try:
            trace.mark("idle")
            time.sleep(2)
            trace.mark("start")
            xdo("key", "--delay", "25", "F9")
            deadline = time.monotonic() + 10
            while not select.select([app.stdout], [], [], .01)[0]:
                require(time.monotonic() < deadline, "timeout")
                trace.editor = trace.editor or current_editor(app)
            require(read_line(app.stdout) == "settings_frame", "samples")
            trace.editor = trace.editor or current_editor(app)
            editor = trace.editor
            target = xdo("search", "--sync", "--onlyvisible", "--pid", editor[0])
            xdo("windowfocus", target)
            guard.check(app.pid, editor)
            trace.mark("general")
            time.sleep(2)
            trace.mark("page")
            click(target, 60, 192)
            time.sleep(2)
            trace.mark("typing")
            click(target, *field)
            xdo("key", "ctrl+a")
            xdo("type", "--delay", "40", name)
            time.sleep(.5)
            trace.mark("save")
            xdo("key", "ctrl+s")
            deadline = time.monotonic() + 8
            while Path("/proc", editor[0]).exists():
                require(time.monotonic() < deadline, "timeout")
                time.sleep(.01)
            trace.mark("after")
            xdo("windowfocus", window)
            time.sleep(2)
            for row in trace.finish():
                print(*row, flush=True)
        finally:
            trace.stopping.set()
        require(tomllib.loads(config.read_text())["font"]["family"] == name, "config")
        guard.check(app.pid)


def listing(app, guard, config, field, count):
    """Time one font list in a settings process of its own, then open it again and again."""
    require(read_line(app.stdout) == "settings_frame", "samples")
    window = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid))
    xdo("windowfocus", window)
    source = config.read_text()
    main = identity(app.pid)
    quiet = lambda: not select.select([app.stdout], [], [], 0)[0]
    trace = Trace(main)
    try:
        time.sleep(1)
        for name, action in (("general", None), ("page", ("60", "192")), ("first", field)):
            require(quiet(), "samples")
            trace.mark(name)
            if action:
                click(window, *action)
            if name == "first":
                xdo("key", "Down")
                print("first_us", *shown(read_line(app.stdout), "open"), flush=True)
            time.sleep(2)
        # Matches most names, some, none, and all of them again.
        trace.mark("search")
        times = []
        for key in (*"noto", *"zz", *["BackSpace"] * 6):
            xdo("key", key)
            times.append(shown(read_line(app.stdout), "search"))
        print("search_us", *ranks([us for us, _ in times]), "matches", *(n for _, n in times))
        trace.mark("scroll")
        xdo("key", "--repeat", "40", "--delay", "20", "Down")
        xdo("mousemove", "--window", window, "650", "300", "click", "--repeat", "20", "--delay", "20", "5")
        time.sleep(.3)
        trace.mark("open_idle")
        time.sleep(3)
        trace.mark("close")
        xdo("key", "Escape")
        shown(read_line(app.stdout), "close")
        time.sleep(1)
        trace.mark("closed_idle")
        time.sleep(3)
        for row in trace.finish():
            print(*row, flush=True)
    finally:
        trace.stopping.set()
    times = []
    for index in range(count + 1):
        if index % 100 == 0:
            guard.check(app.pid)
            require(xdo("getwindowfocus") == window, "focus")
            proc = Path("/proc", str(app.pid))
            print("cycle", index, *memory(main),
                  *(len(list((proc / name).iterdir())) for name in ("task", "fd")), flush=True)
        xdo("key", "--delay", "2", "Down")
        times.append(shown(read_line(app.stdout), "open")[0])
        xdo("key", "--delay", "2", "Escape")
        shown(read_line(app.stdout), "close")
    # The first one only warms up.
    print("reopen_us", count, *ranks(times[1:]), flush=True)
    require(quiet() and config.read_text() == source, "config")
    xdo("key", "Escape")
    require(app.wait(timeout=10) == 0, "process")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binaries", type=Path, nargs="+")
    parser.add_argument("--save", action="store_true")
    parser.add_argument("--cycles", action="store_true")
    parser.add_argument("--fonts", action="store_true", help="trace the font page by stage")
    parser.add_argument("--list", choices=("main", "fallback"), help="time the list of one font field")
    parser.add_argument("--count", type=int, default=300, help="how often --list opens it again")
    parser.add_argument("--field", default="650,195", help="font family field, X,Y in the window")
    args = parser.parse_args()
    guard = Guard()
    require(len(guard.owned) == 2, "environment")
    for binary in args.binaries:
        with tempfile.TemporaryDirectory() as work:
            config = Path(work) / "test.toml"
            source = CONFIG
            if args.list:
                source = source.replace("[font]\n", '[font]\nfallback=["DejaVu Sans"]\n')
            config.write_text(source)
            env = dict(os.environ, ACONSOLE_BENCH="1", ACONSOLE_SETTINGS_FRAME="1", WAYLAND_DISPLAY="",
                       XDG_CACHE_HOME=work, XDG_RUNTIME_DIR=work)
            print(digest(binary), flush=True)
            command = [binary.resolve(), "--config", config]
            command += ["--settings"] if args.list else ["-e", "/bin/cat"]
            with subprocess.Popen(
                command,
                cwd=work, env=env, stdout=subprocess.PIPE, bufsize=0,
            ) as app:
                try:
                    if args.list:
                        field = {"main": ("650", "195"), "fallback": ("600", "455")}[args.list]
                        listing(app, guard, config, field, args.count)
                    elif args.fonts:
                        fonts(app, guard, config, args.field.split(","))
                    else:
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
