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


def test_display(args, display, authority):
    # Only exempt the dedicated Xvfb started by our xvfb-run parent.
    return (
        bool(display and authority)
        and len(args) >= 4
        and Path(args[0]).name == "Xvfb"
        and args[1] == display
        and args[-2:] == ["-auth", authority]
    )


def helpers(processes):
    parent = os.getppid()
    siblings = Path(f"/proc/{parent}/task/{parent}/children").read_text().split()
    owned = set()
    for key in processes:
        pid = key[0]
        if pid == str(os.getpid()):
            owned.add(key)
        elif pid in siblings:
            try:
                args = (
                    Path(f"/proc/{pid}/cmdline")
                    .read_bytes()
                    .decode(errors="replace")
                    .rstrip("\0")
                    .split("\0")
                )
            except (FileNotFoundError, ProcessLookupError):
                continue
            if test_display(args, os.getenv("DISPLAY"), os.getenv("XAUTHORITY")):
                owned.add(key)
    return owned


class Guard:
    def __init__(self):
        self.last = exclusive()
        self.owned = helpers(self.last)
        self.time = time.monotonic()
        time.sleep(3)
        self.check()

    def check(self, pid=None, editor=None):
        now = time.monotonic()
        if now - self.time >= 3:
            current = exclusive(local_pid=pid, editor=editor)
            # The sampler and its private display are part of the workload.
            outside = {key: v for key, v in current.items() if key not in self.owned}
            check_load(self.last, outside, now - self.time)
            self.time, self.last = now, current


def snapshot(app):
    with Path(f"/proc/{app.pid}/smaps").open() as stream:
        return mappings(stream)


def idle(app, guard, name, *, adapter=None, focus=None):
    def ticks():
        return sum(map(int, Path(f"/proc/{app.pid}/stat").read_text().split()[13:15]))

    if adapter is None:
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
        if focus:
            require(focus(), "focus")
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


def rebuild(app, guard, mode):
    adapter = read_line(app.stdout, 45).split()
    require(
        adapter in (["adapter", "Vulkan", "Cpu"], ["adapter", "Gl", "Cpu"]), "samples"
    )
    print(mode, *adapter)
    proc = Path(f"/proc/{app.pid}")
    for cycle in range(10, 501, 10):
        data = read_line(app.stdout, 45).split()
        heap = read_line(app.stdout).split()
        require(
            data[:1] == ["rebuild"]
            and len(data) == 9
            and len(heap) == 4
            and heap[0] == "heap",
            "samples",
        )
        row = list(map(int, data[1:]))
        require(
            row[:4] == [cycle, 0, 0, int(mode == "rebuild-app")]
            and row[4] > 0
            and row[5] in (0, 1),
            "samples",
        )
        guard.check(app.pid)
        print(
            *row,
            *map(int, heap[1:]),
            *snapshot(app),
            len(list((proc / "fd").iterdir())),
            len(list((proc / "task").iterdir())),
            flush=True,
        )
        app.stdin.write(b"next\n")
    require(app.wait(timeout=30) == 0, "samples")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "mode", choices=("idle", "stages", "rebuild-minimal", "rebuild-app")
    )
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
            if args.mode.startswith("rebuild-"):
                env["ACONSOLE_PROBE"] = args.mode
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
                    elif args.mode.startswith("rebuild-"):
                        rebuild(app, guard, args.mode)
                    else:
                        stages(app, guard)
                finally:
                    if app.poll() is None:
                        app.terminate()
                        app.wait(timeout=10)


if __name__ == "__main__":
    main()
