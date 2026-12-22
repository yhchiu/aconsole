"""Xvfb guest workload. Only aggregate numeric records leave the VM."""

import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

from replies import InvalidSample, read_line, verified

case = sys.argv[1] if __name__ == "__main__" else None
quick = case is not None and sys.argv[2] == "quick"
warm, seconds, window, count, batches, batch = (
    (1, 3, 2, 5, 1, 2) if quick else (60, 300, 60, 1000, 10, 100)
)


def check(ok):
    if not ok:
        raise RuntimeError("sample")


def xdo(*args):
    return subprocess.check_output(
        ["xdotool", *args], text=True, timeout=15, stderr=subprocess.DEVNULL
    ).strip()


def wait(check_fn, limit=15):
    end = time.monotonic() + limit
    while not check_fn():
        check(time.monotonic() < end and app.poll() is None)
        time.sleep(0.025)


def key(k):
    check(xdo("getwindowfocus") == handle)
    xdo("key", "--delay", "6", k)


def children():
    pids = set()
    for task in (proc / "task").iterdir():
        try:
            pids.update((task / "children").read_text().split())
        except FileNotFoundError:
            pass
    return pids


def memory(process=None):
    values = {}
    for row in ((process or proc) / "smaps_rollup").read_text().splitlines():
        k, _, v = row.partition(":")
        if k in ("Private_Clean", "Private_Dirty", "Swap"):
            values[k] = int(v.split()[0])
    return (values["Private_Clean"] + values["Private_Dirty"]) / 1024, values[
        "Swap"
    ] / 1024


def sample(n, *, focused=False):
    def ticks():
        return sum(map(int, (proc / "stat").read_text().split()[13:15]))

    start = time.monotonic()
    before = ticks()
    data, swaps = [], []
    for i in range(n):
        if focused:
            check(xdo("getwindowfocus") == handle)
        check(app.poll() is None and abs(time.monotonic() - start - i) < 0.85)
        size, swap = memory()
        data.append(size)
        swaps.append(swap)
        time.sleep(max(0, start + i + 1 - time.monotonic()))
    return (
        statistics.median(data),
        100
        * (ticks() - before)
        / os.sysconf("SC_CLK_TCK")
        / (time.monotonic() - start),
        statistics.median(swaps),
    )


def cross_check():
    # Measure the same process through full mappings and the kernel's
    # high-resolution process clock, independently of rollup and /proc/stat.
    import ctypes

    clock = ctypes.c_int()
    check(ctypes.CDLL(None).clock_getcpuclockid(app.pid, ctypes.byref(clock)) == 0)
    for phase in ("off", "on", "closed"):
        if phase != "off":
            key("ctrl+shift+i")
            time.sleep(1.5)
        private = (
            sum(
                int(row.split()[1])
                for row in (proc / "smaps").read_text().splitlines()
                if row.startswith(("Private_Clean:", "Private_Dirty:"))
            )
            / 1024
        )
        start = time.monotonic()
        before = time.clock_gettime(clock.value)
        size, cpu, _ = sample(4)
        used = time.clock_gettime(clock.value) - before
        print(
            "cross", phase, size, private, cpu, 100 * used / (time.monotonic() - start)
        )


def echo(menu=False):
    global ordinal
    key("ctrl+shift+m" if menu else "x")
    ordinal += 1
    duration = verified(read_line(app.stdout), ordinal)
    if menu:
        key("Escape")
    return duration


def latency(name):
    echo(name == "menu")
    values = [echo(name == "menu") for _ in range(count)]
    print("stat", name, count, sorted(values)[(95 * count - 1) // 100])


def start(config, compositor=None, *, bench="verified"):
    global app, proc, handle, ordinal
    ordinal = 0
    Path("test.toml").write_text(config)
    env = dict(os.environ, ACONSOLE_BENCH=bench)
    if compositor:
        del env["DISPLAY"]
    app = subprocess.Popen(
        ["./aconsole", "--config", "test.toml"],
        env=env,
        stdout=subprocess.PIPE,
        bufsize=0,
    )
    proc = Path("/proc") / str(app.pid)
    handle = (
        compositor or xdo("search", "--sync", "--pid", str(app.pid)).splitlines()[0]
    )
    xdo("windowfocus", handle)
    adapter = read_line(app.stdout, timeout=40).split()
    check(len(adapter) == 3 and adapter[0] == "adapter")
    wait(lambda: len(children()) == 1)
    return adapter[1:]


def stop():
    app.terminate()
    app.wait(timeout=10)


def extra(k, n):
    key(k)
    wait(lambda: len(children()) == n)


def menu_state(root):
    label, *fields = read_line(app.stdout).split()
    check(label == "menu_state" and len(fields) == 12)
    state = list(map(int, fields))
    check(state[1] == root)
    return state


def menu_start(config, visible, compositor=None, local=False):
    for flag in Path(".").glob("ready-*"):
        flag.unlink()
    os.environ["ACONSOLE_MENUS"] = "1"
    adapter = start(
        "[ui]\nshow_menu_bar=" + str(visible).lower() + "\n" + config, compositor
    )
    import platform

    version = platform.freedesktop_os_release()
    if local:
        print("desktop", version["ID"], version["VERSION_ID"], *adapter)
    else:
        check(version["ID"] == "ubuntu")
        print("env", *adapter, 1600, 1200, int(version["VERSION_ID"].replace(".", "")))
    state = menu_state(99)
    check(state[2:4] == [120, 40])
    wait(lambda: any(Path(".").glob("ready-*")))
    return state


def menu_idle(config):
    target = None
    for mode in ("hidden", "visible", "fixedbar", "fixed"):
        state = menu_start(config, mode in ("visible", "fixedbar"))
        if target is None:
            target = state[4:6]
        if mode.startswith("fixed") and target != state[4:6]:
            xdo("windowsize", handle, *map(str, target))
            state = menu_state(99)
            check(state[4:6] == target)
        time.sleep(warm)
        private, cpu, swap = sample(seconds)
        print(
            "idle",
            mode,
            *state[2:8],
            seconds,
            round(private * 1024),
            round(cpu * 10000),
            round(swap * 1024),
        )
        stop()


MODES = (("panel", 11), ("bar", 0), ("terminal", 9), ("tab", 8), ("profile", 6))


def menus(config, cycles=False, *, modes=MODES, compositor=None, guard=None):
    global ordinal
    max_idle = 0
    for mode, root in modes:
        state = menu_start(config, mode == "bar", compositor, guard is not None)
        time.sleep(3)
        if root in (9, 8, 6):
            x, y = {9: [420, 300], 8: state[10:12], 6: state[8:10]}[root]
            check(x and y)
            xdo("mousemove", "--window", handle, str(x), str(y))
            time.sleep(0.4)
        values = []
        for i in range(1001 if cycles else 101):
            if guard:
                guard.check(app.pid)
            if root in (9, 8, 6):
                check(xdo("getwindowfocus") == handle)
                xdo("mousedown", "3", "mouseup", "3")
            else:
                key("ctrl+shift+m")
            ordinal += 1
            values.append(round(1000 * verified(read_line(app.stdout), ordinal)))
            opened = menu_state(root)
            if i == 0:
                time.sleep(3)
            key("Escape")
            closed = menu_state(99)
            if i == 0:
                idle = closed[0] - opened[0] - 1
                max_idle = max(max_idle, idle)
            check(closed[2:6] == state[2:6] == opened[2:6])
            if cycles and i % 100 == 0:
                if guard:
                    from linux_memory import snapshot

                    print("mappings", mode, i, *snapshot(app))
                print(
                    "menu_point",
                    mode,
                    i,
                    closed[7],
                    round(memory()[0] * 1024),
                    len(list((proc / "fd").iterdir())),
                    len(list((proc / "task").iterdir())),
                )
        if cycles:
            echo()
            replies = []
            for _ in range(1000):
                if guard:
                    guard.check(app.pid)
                replies.append(round(1000 * echo()))
            replies.sort()
            print(
                "menu_check",
                mode,
                len(values) - 1,
                sorted(values[1:])[949],
                len(replies),
                replies[949],
                idle,
            )
            stop()
            continue
        print(
            "menus",
            mode,
            *state[2:8],
            opened[7],
            values[0],
            values[1],
            sorted(values[1:])[94],
            idle,
        )
        stop()
    return max_idle


def benchmark_config():
    code = """import os,tty
tty.setraw(0)
open('ready-'+str(os.getpid()),'w').close()
n=0
while True:
 data=os.read(0,1)
 if data==b'y':
  os.write(1,b'Y')
  open('produced','w').close()
 if data==b'x':
  n+=1
  os.write(1,b'\\r\\nLAB%08d!'%n)
"""
    return (
        '[shell]\nprogram="python3"\nargs=["-c",'
        + json.dumps(code)
        + "]\n"
        + """
[window]
initial_columns=120
initial_rows=40
[font]
size=14.0
[cursor]
blink=false
[tabs]
confirm_close=false
[profiles.output]
program="python3"
args=["-u","-c","import time;exec('while True: print(12345); time.sleep(.05)')"]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"""
    )


def measure_editor(original):
    before = sample(10, focused=True)[0]
    key("F9")
    check(read_line(app.stdout, timeout=20) == "settings_frame")
    (editor,) = children() - original
    target = xdo("search", "--sync", "--onlyvisible", "--pid", editor)
    xdo("windowfocus", target)
    child = Path("/proc") / editor
    started = (child / "stat").read_text().rsplit(")", 1)[1].split()[19]
    rows = []
    start_time = time.monotonic()
    for i in range(30):
        check(xdo("getwindowfocus") == target and children() == original | {editor})
        check((child / "stat").read_text().rsplit(")", 1)[1].split()[19] == started)
        terminal, settings = memory()[0], memory(child)[0]
        check(abs(time.monotonic() - start_time - i / 10) < 0.05)
        rows.append((terminal, settings, terminal + settings))
        time.sleep(max(0, start_time + (i + 1) / 10 - time.monotonic()))
    xdo("key", "Escape")
    wait(lambda: children() == original)
    xdo("windowfocus", handle)
    parent, child_sizes, total = zip(*rows)
    print(
        "editor",
        10,
        len(rows),
        before,
        statistics.median(parent),
        statistics.median(child_sizes),
        statistics.median(total),
        max(total),
    )


def isolated_idle(config, mode):
    import platform

    visible = str(mode.endswith("-bar")).lower()
    os.environ["ACONSOLE_SETTINGS_FRAME"] = "1"
    adapter = start(f'[ui]\nshow_menu_bar={visible}\n[keys]\nsettings="F9"\n' + config)
    try:
        version = platform.freedesktop_os_release()
        check(version["ID"] == "ubuntu")
        print("env", *adapter, 1600, 1200, int(version["VERSION_ID"].replace(".", "")))
        wait(lambda: any(Path(".").glob("ready-*")))
        original = children()
        check(len(original) == 1)
        if mode.startswith("settings"):
            measure_editor(original)
        time.sleep(warm)
        size, cpu, swap = sample(seconds, focused=True)
        print("stat private", seconds, size)
        print("stat cpu", seconds, cpu)
        print("stat swap", seconds, swap)
        latency("echo")
        check(children() == original)
    finally:
        stop()


def benchmark():
    config = benchmark_config()
    if sys.argv[2] in ("idle", "idle-bar", "settings", "settings-bar"):
        return isolated_idle(config, sys.argv[2])
    if sys.argv[2] == "menu-idle":
        return menu_idle(config)
    if sys.argv[2] in ("menus", "menu-cycles"):
        return menus(config, sys.argv[2] == "menu-cycles")
    for visible in (True, False):
        adapter = start("[ui]\nshow_menu_bar=" + str(visible).lower() + "\n" + config)
        if not visible:
            import platform

            version = platform.freedesktop_os_release()
            check(version["ID"] == "ubuntu")
            print(
                "env", *adapter, 1600, 1200, int(version["VERSION_ID"].replace(".", ""))
            )
        time.sleep(warm)
        size, cpu, swap = sample(seconds)
        prefix = "visible_" if visible else ""
        print("stat", prefix + "private", seconds, size)
        print("stat", prefix + "cpu", seconds, cpu)
        if visible:
            if quick:
                cross_check()
            stop()
    print("stat swap", seconds, swap)
    latency("echo")
    latency("menu")
    latency("after_menu")
    extra("ctrl+shift+t", 2)
    time.sleep(0.2)
    extra("ctrl+shift+w", 1)
    one = sample(window)[0]
    for n in range(2, 11):
        extra("ctrl+shift+t", n)
    ten = sample(window)[0]
    print("stat tab_delta", window, (ten - one) / 9)
    for n in range(9, 0, -1):
        extra("ctrl+shift+w", n)

    def batch_sample(index):
        size = sample(window)[0]
        check(len(children()) == 1)
        fds = len(list((proc / "fd").iterdir()))
        print("cycle", index, size, fds, len(list((proc / "task").iterdir())))
        return size, fds

    baseline, _ = batch_sample(0)
    high = 0
    descriptors = []
    for index in range(1, batches + 1):
        for _ in range(batch):
            before = children()
            extra("ctrl+shift+t", 2)
            (child,) = children() - before
            # setraw flushes pending keys. Wait for the new reader to be ready.
            ready = Path("ready-" + child)
            wait(ready.exists)
            ready.unlink()
            key("y")
            wait(lambda: (Path("produced")).exists())
            Path("produced").unlink()
            extra("ctrl+shift+w", 1)
        size, fds = batch_sample(index)
        high = max(high, size - baseline)
        descriptors.append(fds)
    check(quick or not all(a < b for a, b in zip(descriptors, descriptors[1:])))
    print("stat cycles", batches, high)
    for n in range(2, 11):
        extra("ctrl+shift+g", n)
    key("alt+1")
    latency("background")
    stop()


def snapshot(tab):
    key("ctrl+shift+d")
    time.sleep(0.2)
    rows = (
        subprocess.check_output(
            ["xclip", "-selection", "clipboard", "-o"], text=True, timeout=5
        )
        .strip()
        .splitlines()
    )
    # A PTY read may stop between the last row and its newline.
    rows = rows[:1039] if len(rows) == 1040 else rows
    first = int(rows[0].split("-")[1])
    check(all(r.startswith(f"{tab:02d}-{first + i:010d}-") for i, r in enumerate(rows)))
    record = read_line(app.stdout, limit=512)
    check(record.startswith("budget "))
    print(record)
    checkpoints.append(tuple(map(int, record.split()[1:])))
    return len(rows), first


def switch(tab):
    temp = Path("next")
    temp.write_text(str(tab))
    temp.replace("phase")
    if tab > 0 and case == "rotate":
        key("alt+" + str(tab % 10))


checkpoints = []


SOAK_CONFIG = """
[shell]
program="python3"
args=["-u","produce.py"]
[window]
initial_columns=120
initial_rows=40
[font]
size=14.0
[cursor]
blink=false
[scrollback]
max_lines_per_tab=1000
[keys]
copy_tab="Ctrl+Shift+D"
"""


def soak():
    import platform

    from series import Series, active_tab, saturated

    tabs = 10 if case == "rotate" else 1
    switch(-1)
    adapter = start(SOAK_CONFIG, bench="budgets")
    version = platform.freedesktop_os_release()
    print("env", *adapter, 1600, 1200, int(version["VERSION_ID"].replace(".", "")))
    for tab in range(1, tabs + 1):
        if tab > 1:
            extra("ctrl+shift+t", tab)
        wait(Path(f"beat-{tab}").exists)
        time.sleep(0.5)
        before = snapshot(tab)
        time.sleep(0.4)
        check(saturated(before, snapshot(tab)))
    pids = children()
    data = Series(case, quick)
    previous = None
    if not quick:
        # Warm all used glyphs, require two stable 30-second windows.
        a = sample(30)[0]
        snapshot(tabs)
        b = sample(30)[0]
        snapshot(tabs)
        check(abs(b - a) <= max(10, a * 0.05))
        check(checkpoints[-2][7:11] == checkpoints[-1][7:11])
    print("saturated", tabs)
    start_time = time.monotonic()
    for i in range(data.blocks * data.length):
        tab = 1 if case == "steady" else active_tab(i, quick)
        if tab != previous:
            switch(tab)
            previous = tab
        check(app.poll() is None and pids == children() and len(pids) == tabs)
        block = data.add(
            time.monotonic() - start_time,
            memory()[0],
            len(list((proc / "fd").iterdir())),
            len(list((proc / "task").iterdir())),
        )
        if block:
            print("block", *block)
        time.sleep(max(0, start_time + i + 1 - time.monotonic()))
        if tab:
            check(time.time() - Path(f"beat-{tab}").stat().st_mtime < 0.85)
    check(data.complete(time.monotonic() - start_time) and pids == children())
    check(saturated(before, snapshot(tabs)))
    print("complete", data.count)
    stop()


if __name__ == "__main__":
    time.sleep(1)
    if case == "benchmark":
        try:
            benchmark()
        except InvalidSample as error:
            print(sys.argv[3], str(error))
            sys.exit(1)
    else:
        soak()
