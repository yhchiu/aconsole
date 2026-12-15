"""Run only under a dedicated Xvfb server. Emit counts and durations only."""
import argparse
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

def private(proc):
    fields = {}
    for line in (proc / "smaps_rollup").read_text().splitlines():
        k, _, v = line.partition(":")
        if k in ("Private_Clean", "Private_Dirty", "Swap"):
            fields[k] = int(v.split()[0])
    return fields["Private_Clean"] + fields["Private_Dirty"], fields["Swap"]

def sample(proc, seconds):
    values = []
    start = time.monotonic()
    def ticks():
        return sum(map(int, (proc / "stat").read_text().split()[13:15]))
    before = ticks()
    for i in range(seconds):
        values.append(private(proc)[0])
        time.sleep(max(0, start + i + 1 - time.monotonic()))
    cpu = (ticks() - before) / os.sysconf("SC_CLK_TCK") / (time.monotonic() - start)
    pids = set()
    for task in (proc / "task").iterdir():
        try:
            pids.update((task / "children").read_text().split())
        except FileNotFoundError:
            pass
    children = [private(Path("/proc") / pid)[0] for pid in pids]
    print("private_KiB", statistics.median(values), "swap_KiB", private(proc)[1],
          "cpu_pct", round(cpu * 100, 2), "threads", len(list((proc / "task").iterdir())),
          "fds", len(list((proc / "fd").iterdir())), "child_KiB", children, flush=True)

def xdo(*args):
    return subprocess.check_output(["xdotool", *args], timeout=15, text=True).strip()

def key(k):
    xdo("key", "--delay", "2", k)

def latency(app, count, event):
    durations = []
    for _ in range(count):
        key(event)
        line = app.stdout.readline()
        if not line.startswith(b"submit_us "):
            raise RuntimeError("No timing sample")
        durations.append(int(line.split()[1]))
        if event != "x":
            key("Escape")
    print("samples", count, "p95_us", sorted(durations)[(count * 95 - 1) // 100], flush=True)

def run(app, args):
    proc = Path("/proc") / str(app.pid)
    window = xdo("search", "--sync", "--pid", str(app.pid)).splitlines()[0]
    xdo("windowfocus", window)
    print(app.stdout.readline().decode().strip(), flush=True)
    time.sleep(args.warm)
    sample(proc, args.seconds)
    latency(app, args.events, "x")
    latency(app, args.events, "ctrl+shift+m")
    for _ in range(9):
        key("ctrl+shift+t")
        time.sleep(.15)
    sample(proc, args.seconds)
    for _ in range(9):
        key("ctrl+shift+w")
        time.sleep(.15)
    for _ in range(9):
        key("ctrl+shift+g")
        time.sleep(.15)
    key("alt+1")
    time.sleep(.5)
    latency(app, args.events, "x")

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--warm", type=int, default=60)
    parser.add_argument("--seconds", type=int, default=300)
    parser.add_argument("--events", type=int, default=1000)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as d:
        config = Path(d) / "aconsole"
        config.mkdir()
        (config / "aconsole.toml").write_text("""
[shell]
program = "/bin/cat"
[tabs]
confirm_close = false
[profiles.output]
program = "/bin/sh"
args = ["-c", "while true; do echo abcdefghijklmnopqrstuvwxyz; sleep .05; done"]
[keys.new_tab_profile]
output = "Ctrl+Shift+G"
""")
        env = dict(os.environ, XDG_CONFIG_HOME=d, XDG_RUNTIME_DIR=d, ACONSOLE_BENCH="1")
        with subprocess.Popen(["target/release/aconsole"], env=env, stdout=subprocess.PIPE) as app:
            try:
                run(app, args)
            finally:
                app.terminate()
