"""Recheck the historical Debian X11 workload on an isolated local desktop."""

import argparse
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from artifacts import digest
from common import require
from drivers.replies import read_line
from provision.measure import check_load, exclusive

STAGES = (
    "empty",
    "window",
    "blank",
    "font",
    "terminal",
    "pty",
    "settings",
    "closed",
    "trim",
    "released",
)


def mappings(lines):
    # smaps Anonymous includes COW pages in file mappings. Classify private
    # bytes by mapping separately so a COW page is counted exactly once.
    anonymous = files = graphics = executable = swap = 0
    file = gpu = code = None
    for line in lines:
        if line and line[0] in "0123456789abcdef" and "-" in line.split(" ", 1)[0]:
            fields = line.split(maxsplit=5)
            file = int(fields[4]) != 0
            gpu = file and any(
                part in line
                for part in ("libLLVM", "libvulkan", "libgallium", "libEGL", "/dri/")
            )
            code = "x" in fields[1]
        elif line.startswith(("Private_Clean:", "Private_Dirty:", "Swap:")):
            require(file is not None, "samples")
            kib = int(line.split()[1])
            if line.startswith("Swap:"):
                swap += kib
            elif file:
                files += kib
                if gpu:
                    graphics += kib
            else:
                anonymous += kib
                if code:
                    executable += kib
    require(anonymous + files > 0, "samples")
    return anonymous + files, anonymous, files, graphics, executable, swap


class Guard:
    def __init__(self):
        self.last = exclusive()
        self.time = time.monotonic()
        time.sleep(3)
        self.check()

    def check(self, pid=None):
        now = time.monotonic()
        if now - self.time >= 3:
            current = exclusive(local_pid=pid)
            # Reading smaps is work of the sampler itself. Its CPU is
            # counted separately, and all unrelated jobs stay in the guard.
            outside = {
                key: v for key, v in current.items() if key[0] != str(os.getpid())
            }
            check_load(self.last, outside, now - self.time)
            self.time, self.last = now, current


def snapshot(app):
    with Path(f"/proc/{app.pid}/smaps").open() as stream:
        return mappings(stream)


def idle(app, guard, name):
    def ticks():
        return sum(map(int, Path(f"/proc/{app.pid}/stat").read_text().split()[13:15]))

    adapter = read_line(app.stdout, 40).split()
    require(
        adapter
        in (
            ["adapter", "Vulkan", "Cpu"],
            ["adapter", "Gl", "Cpu"],
            ["adapter", "X11", "Cpu"],
        ),
        "samples",
    )
    start = time.monotonic()
    series = []
    for i in range(360):
        guard.check(app.pid)
        require(
            app.poll() is None and abs(time.monotonic() - start - i) < 0.85, "samples"
        )
        if i == 60:
            before = ticks()
            first = time.monotonic()
            sampler = time.process_time()
        if i >= 60:
            series.append(snapshot(app))
        time.sleep(max(0, start + i + 1 - time.monotonic()))
    elapsed = time.monotonic() - first
    require(
        len(series) == 300 and abs(elapsed - 300) < 0.85 and app.poll() is None,
        "samples",
    )
    cpu = 100 * (ticks() - before) / os.sysconf("SC_CLK_TCK") / elapsed
    print(
        name,
        *adapter[1:],
        len(series),
        *map(statistics.median, zip(*series)),
        round(cpu, 4),
        round(100 * (time.process_time() - sampler) / elapsed, 4),
        flush=True,
    )


def stages(app, guard):
    for stage in STAGES:
        heap = read_line(app.stdout, 40).split()
        if stage == "blank":
            require(
                heap in (["adapter", "Vulkan", "Cpu"], ["adapter", "Gl", "Cpu"]),
                "samples",
            )
            print(*heap)
            heap = read_line(app.stdout).split()
        point = read_line(app.stdout).split()
        require(
            len(heap) == 4
            and heap[0] == "heap"
            and len(point) == 6
            and point[:2] == ["point", stage],
            "samples",
        )
        guard.check(app.pid)
        print(stage, *snapshot(app), *map(int, heap[1:] + point[2:]), flush=True)
        app.stdin.write(b"next\n")
    require(app.wait(timeout=15) == 0, "samples")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("idle", "stages"))
    parser.add_argument("binaries", type=Path, nargs="+")
    args = parser.parse_args()
    guard = Guard()
    with tempfile.TemporaryDirectory() as work:
        config = Path(work) / "test.toml"
        config.write_text(
            "[window]\ninitial_columns=120\ninitial_rows=40\n[font]\nsize=14.0\n[cursor]\nblink=false\n"
        )
        for binary in args.binaries:
            cmd = [binary.resolve(), "--config", config, "-e", "/bin/cat"]
            env = dict(
                os.environ,
                ACONSOLE_BENCH="verified",
                WAYLAND_DISPLAY="",
                XDG_CACHE_HOME=work,
            )
            if args.mode == "stages":
                env["ACONSOLE_PROBE"] = "base"
            name = digest(binary)[:12]
            with subprocess.Popen(
                cmd,
                cwd=work,
                env=env,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                bufsize=0,
            ) as app:
                try:
                    if args.mode == "idle":
                        idle(app, guard, name)
                    else:
                        stages(app, guard)
                finally:
                    if app.poll() is None:
                        app.terminate()
                        app.wait(timeout=10)


if __name__ == "__main__":
    main()
