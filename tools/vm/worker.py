import json
import os
import shutil
import subprocess
from pathlib import Path

from common import DESKTOP, LabError, require, resources, result
from lifecycle import Run, lock

HERE = Path(__file__).resolve().parent


def check(c, case):
    require(os.access("/dev/kvm", os.R_OK | os.W_OK), "tools")
    for binary in ("qemu-img", "qemu-system-x86_64", "systemd-run", "genisoimage"):
        require(shutil.which(binary), "tools")
    version = subprocess.check_output(
        ["qemu-system-x86_64", "--version"], text=True, timeout=10
    )
    require(int(version.split()[3].split(".")[0]) >= c["minimum_qemu"], "version")
    root = Path(c["root"])
    mem = int(
        next(
            l
            for l in Path("/proc/meminfo").read_text().splitlines()
            if l.startswith("MemAvailable:")
        ).split()[1]
    )
    capacity(
        resources(case, c.get("platform", "windows")),
        mem // 1024,
        shutil.disk_usage(root if root.exists() else root.parent).free // (1 << 20),
    )


def capacity(needed, memory, disk):
    require(memory >= needed["memory_mib"] and disk >= needed["disk_mib"], "resources")


def desktop_result(row, lines):
    observed = tuple(line for line in lines if line in DESKTOP)
    if row["reason"] == "ok" and observed != DESKTOP:
        row = result("desktop", "incomplete")
    if observed:
        row["stage"] = observed[-1]
    return row


def workload(req, run):
    if req["case"] in ("prepare", "smoke", "desktop", "ssh", "rdp"):
        from provision.guest import execute

        row = result(req["case"], execute(req, run))
        from provision.rdp import events

        if req["case"] == "desktop":
            return desktop_result(row, events(run.path / "windows"))
        if req["case"] == "rdp" and row["reason"] == "ok":
            row["grids"] = [
                list(map(int, line.split()[1:]))
                for line in events(run.path / "windows")
                if line.startswith("size ")
            ]
        return row
    if req["case"] in ("benchmark", "steady", "rotate"):
        from provision.measure import measure

        return measure(req, run)
    raise LabError("unavailable")


def dispatch(request):
    case = request["case"]
    c = request["config"]
    with lock("/run/lock/aconsole-kvm.lock"):
        run = Run(c["root"], request["run"])
        if case == "cleanup":
            try:
                run.cleanup()
            except Exception:
                return result(case, "cleanup", "failed")
            return result(case, "ok", "done")
        check(c, case)
        run.begin()
        try:
            row = workload(request, run)
        except LabError as e:
            row = result(case, e.reason)
        except Exception:
            row = result(case, "internal")
        if case == "rdp":
            row["stage"] = run.state["phase"]
        try:
            run.cleanup()
            row["cleanup"] = "done"
        except Exception:
            row["cleanup"] = "failed"
        return row


if __name__ == "__main__":
    request = json.loads((HERE / "request.json").read_text())
    try:
        row = dispatch(request)
    except LabError as e:
        row = result(request["case"], e.reason)
    except Exception:
        row = result(request["case"], "internal")
    print(json.dumps(row))
