"""Run on the authorized KVM host with an external lab configuration."""
import argparse
import os
from pathlib import Path
import pwd
import re
import secrets
import shutil
import time
import zipfile

from common import require
from lab import load
from lifecycle import Run, call, lock
from provision import guest, media, tui, viewer
from provision.measure import check_load, exclusive
from worker import check
from .fixture import row, response, summary

HERE = Path(__file__).resolve().parent
WT = "46ec9ce3b2a5ab413bd16136302b8213fd56a2ea7d5f94a9f6a3866ff31ede52"


def disk(run, args):
    data = run.path / "data"
    data.mkdir()
    cache = media.tools(run.root)
    guest.install_tools(cache, data)
    tui.stage(cache, data)
    media.verify(args.wt, WT)
    with zipfile.ZipFile(args.wt) as z:
        z.extractall(data)
    (data / "terminal-1.25.3551.0").rename(data / "WT")
    shutil.copyfile(args.app, data / "aconsole.exe")
    shutil.copyfile(HERE / "perf.cs", data / "perf.cs")
    for src in [HERE.parent / "drivers/input.ps1", HERE / "matrix.ps1"]:
        (data / src.name).write_text(src.read_text(), encoding="utf-8-sig")
    (data / "start.cmd").write_text(
        "@powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:\\matrix.ps1\r\n"
    )
    (data / "order.txt").write_text(args.order)
    (data / "distance.txt").write_text(str(args.distance))
    if args.auto:
        (data / "autocopy").touch()
    if args.edit:
        (data / "edit").touch()
    if args.quick:
        (data / "short").touch()
    lines = [row(i) for i in range(5000)]
    (data / "lines.txt").write_text("\n".join(lines) + "\n")
    (data / "sse.txt").write_text("".join(response(lines)))
    iso = run.path / "data.iso"
    call("genisoimage", "-quiet", "-J", "-joliet-long", "-R", "-o", iso, data, timeout=180)
    os.chown(iso, -1, pwd.getpwnam("libvirt-qemu").pw_gid)
    iso.chmod(0o640)
    return iso


def results(lines, order, auto, quick, edit=False):
    """Reject partial runs including missing or duplicate samples."""
    expected = {"Short": 10, "Jump": 10}
    if auto:
        expected = {"Auto" + k: v for k, v in expected.items()}
    else:
        expected.update(All=10, SelectCopy=10, Extend=10, Shrink=10, Edge=5, Range=6, Hold=5)
    for k in list(expected):
        if k not in ("Extend", "Shrink", "Hold"):
            expected[k + "Read"] = expected[k]
    for k in ("Short", "Jump", "Edge", "Range"):
        if k in expected or "Auto" + k in expected:
            expected[k + "Rows"] = expected.get(k, 10)
    if quick:
        expected = {k: 2 if n == 10 else 1 for k, n in expected.items()}
    if edit:
        loops = 2 if quick else 10
        expected = dict(Type=48, TypeRead=48, Paste=loops, Newline=loops,
                        Delete=loops, Clear=loops, EditRead=4*loops)
    data = {}
    groups = []
    for line in lines:
        if line.startswith("metric "):
            _, pair, name, raw = line.split()
            require(len(groups) < len(order) and pair == order[len(groups)], "samples")
            require(name in expected and name not in data, "samples")
            values = list(map(float, raw.split(",")))
            require(len(values) == expected[name], "samples")
            summary(values)
            data[name] = values
        if line.startswith("ok "):
            require(len(groups) < len(order) and line == "ok " + order[len(groups)], "samples")
            require(data.keys() == expected.keys(), "samples")
            groups.append(data)
            data = {}
    require(not data and len(groups) == len(order) and lines[-1:] == ["done"], "samples")
    return groups


def observe(run, windows, iso):
    slot = guest.boot(run, windows, iso, rdp=True)
    guest.login(slot, windows, time.monotonic() + 180)
    client = viewer.launch(run, windows, benchmark=True, between=True)
    owned = {(Path("/proc") / str(run.active(role)) / "cgroup").read_text()
             for role in ("windows", "viewer")}
    before = exclusive(owned)
    start = time.monotonic()
    deadline = start + 1800
    seen = index = 0
    while True:
        time.sleep(1)
        now = time.monotonic()
        require(now < deadline, "timeout")
        with os.fdopen(os.open(slot / "status", os.O_RDONLY | os.O_NOFOLLOW), "rb") as stream:
            lines = stream.read(256000).decode("ascii", "replace").split("\n")[:-1]
        for line in lines[seen:]:
            if re.fullmatch("step [aw][57b]", line):
                (client / f"between{index}").touch()
                index += 1
                print(line, flush=True)
            require(not line.startswith(("error", "failure")), "guest")
        seen = len(lines)
        done = lines[-1:] == ["done"]
        if now - start >= 3 or done:
            after = exclusive(owned)
            check_load(before, after, now - start)
            before, start = after, now
        if done:
            return lines
        require(run.active("windows") and run.active("viewer"), "guest")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--wt", type=Path, required=True)
    parser.add_argument("--order", default="a7,w7,w5,a5,ab,wb")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--auto", action="store_true")
    mode.add_argument("--edit", action="store_true")
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--distance", type=int, default=40)
    args = parser.parse_args()
    require(1 <= args.distance <= 60 and re.fullmatch(r"[aw][57b](,[aw][57b]){0,5}", args.order), "config")
    config = load(args.config, False)
    require(config["exclusive"] is True, "config")
    os.umask(0o077)
    with lock("/run/lock/aconsole-kvm.lock"):
        check(config, "benchmark")
        guest.check_base(config)
        before = exclusive()
        time.sleep(3)
        check_load(before, exclusive(), 3)
        run = Run(config["root"], secrets.token_hex(16))
        run.begin()
        try:
            lines = observe(run, config["windows"], disk(run, args))
            order = args.order.split(",")
            groups = results(lines, order, args.auto, args.quick, args.edit)
        finally:
            run.cleanup()
    for pair, values in zip(order, groups, strict=True):
        for name, samples in values.items():
            print("metric", pair, name, ",".join(map(str, samples)))
        print("ok", pair)
    print("done")


if __name__ == "__main__":
    main()
