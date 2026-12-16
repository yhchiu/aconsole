"""Xvfb guest workload. Only aggregate numeric records leave the VM."""

import json
import os
import select
import statistics
import subprocess
import sys
import time
from pathlib import Path

case = sys.argv[1]
quick = sys.argv[2] == "quick"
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


def line():
    check(select.select([app.stdout], [], [], 5)[0])
    return app.stdout.readline().decode().strip()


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


def memory():
    values = {}
    for row in (proc / "smaps_rollup").read_text().splitlines():
        k, _, v = row.partition(":")
        if k in ("Private_Clean", "Private_Dirty", "Swap"):
            values[k] = int(v.split()[0])
    return (values["Private_Clean"] + values["Private_Dirty"]) / 1024, values[
        "Swap"
    ] / 1024


def sample(n):
    def ticks():
        return sum(map(int, (proc / "stat").read_text().split()[13:15]))

    start = time.monotonic()
    before = ticks()
    data, swaps = [], []
    for i in range(n):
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


def echo(menu=False):
    key("ctrl+shift+m" if menu else "x")
    output = line().split()
    check(len(output) == 2 and output[0] == "verified_us")
    if menu:
        key("Escape")
    return int(output[1]) / 1000


def latency(name):
    echo(name == "menu")
    values = [echo(name == "menu") for _ in range(count)]
    print("stat", name, count, sorted(values)[(95 * count - 1) // 100])


def start(config):
    global app, proc, handle
    Path("test.toml").write_text(config)
    app = subprocess.Popen(
        ["./aconsole", "--config", "test.toml"],
        env=dict(os.environ, ACONSOLE_BENCH="verified"),
        stdout=subprocess.PIPE,
        bufsize=0,
    )
    proc = Path("/proc") / str(app.pid)
    handle = xdo("search", "--sync", "--pid", str(app.pid)).splitlines()[0]
    xdo("windowfocus", handle)
    adapter = line().split()
    check(len(adapter) == 3 and adapter[0] == "adapter")
    wait(lambda: len(children()) == 1)
    return adapter[1:]


def stop():
    app.terminate()
    app.wait(timeout=10)


def extra(k, n):
    key(k)
    wait(lambda: len(children()) == n)


def benchmark():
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
    config = (
        '[shell]\nprogram="python3"\nargs=["-c",'
        + json.dumps(code)
        + "]\n"
        + """
[window]
initial_columns=120
initial_rows=40
[tabs]
confirm_close=false
[profiles.output]
program="python3"
args=["-u","-c","import time;exec('while True: print(12345); time.sleep(.05)')"]
[keys.new_tab_profile]
output="Ctrl+Shift+G"
"""
    )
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
    baseline = sample(window)[0]
    high = 0
    descriptors = []
    for _ in range(batches):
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
        high = max(high, sample(window)[0] - baseline)
        descriptors.append(len(list((proc / "fd").iterdir())))
    check(quick or not all(a < b for a, b in zip(descriptors, descriptors[1:])))
    print("stat cycles", batches, high)
    for n in range(2, 11):
        extra("ctrl+shift+g", n)
    key("alt+1")
    latency("background")
    stop()


if __name__ == "__main__":
    time.sleep(1)
    benchmark()
