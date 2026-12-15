"""Isolated X11 lifecycle, constant-output and rotating workloads."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
from bench import sample, xdo


def workload(mode):
    count = 10 if mode == "rotate" else 1
    if mode == "cycles":
        return 'program = "/bin/cat"'
    # Use one producer per PTY. Emit a fixed alphabet at 100 lines/second.
    code = (
        "import time,sys; start=time.monotonic(); i=0\n"
        "while True:\n"
        "    i+=1; phase=int((time.monotonic()-start)//30)\n"
        f"    if phase%{count + 1}<{count} or {count}==1:\n"
        "        print('0123456789abcdef'*4,flush=True)\n"
        "    time.sleep(.01)"
    )
    import json
    return 'program = "python3"\nargs = ["-c", ' + json.dumps(code) + ']'


def children(proc):
    pids = set()
    for task in (proc / "task").iterdir():
        try:
            pids.update((task / "children").read_text().split())
        except FileNotFoundError:
            pass
    return len(pids)


def wait_for(proc, target):
    deadline = time.monotonic() + 10
    while children(proc) != target:
        if time.monotonic() > deadline:
            raise RuntimeError("Session count did not converge")
        time.sleep(.01)


def cycles(proc, batches, seconds):
    for batch in range(batches + 1):
        for _ in range(1 if not batch else 100):
            xdo("key", "--delay", "3", "ctrl+shift+t")
            wait_for(proc, 2)
            xdo("key", "--delay", "3", "x", "ctrl+shift+w", "Right", "Return")
            wait_for(proc, 1)
        time.sleep(.5)
        print("batch", batch, flush=True)
        sample(proc, seconds)


def load(proc, mode, seconds, warm):
    if mode == "rotate":
        for i in range(2, 11):
            xdo("key", "ctrl+shift+t")
            wait_for(proc, i)
    time.sleep(warm)
    start = time.monotonic()
    deadline = start + seconds
    while time.monotonic() < deadline:
        elapsed = int(time.monotonic() - start)
        print("elapsed_s", elapsed, flush=True)
        if mode == "rotate":
            xdo("key", "ctrl+Tab")
        sample(proc, min(30, max(1, seconds - elapsed)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["cycles", "steady", "rotate"])
    parser.add_argument("--warm", type=int, default=180)
    parser.add_argument("--seconds", type=int)
    parser.add_argument("--batches", type=int, default=10)
    args = parser.parse_args()
    seconds = args.seconds or {"steady": 1800, "rotate": 72 * 3600, "cycles": 60}[args.mode]
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "aconsole"
        config.mkdir()
        (config / "aconsole.toml").write_text("[shell]\n" + workload(args.mode))
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root)
        with subprocess.Popen(["target/release/aconsole"], env=env) as p:
            try:
                proc = Path("/proc") / str(p.pid)
                window = xdo("search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                xdo("windowfocus", window)
                time.sleep(3)
                if args.mode == "cycles":
                    cycles(proc, args.batches, seconds)
                else:
                    load(proc, args.mode, seconds, args.warm)
            finally:
                p.terminate()
