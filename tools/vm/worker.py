import json
import os
import shutil
import subprocess
from pathlib import Path

from common import LabError, require, resources, result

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
        resources(case),
        mem // 1024,
        shutil.disk_usage(root if root.exists() else root.parent).free // (1 << 20),
    )


def capacity(needed, memory, disk):
    require(memory >= needed["memory_mib"] and disk >= needed["disk_mib"], "resources")


def dispatch(request):
    case = request["case"]
    check(request["config"], case)
    return result(case, "unavailable")


if __name__ == "__main__":
    request = json.loads((HERE / "request.json").read_text())
    try:
        row = dispatch(request)
    except LabError as e:
        row = result(request["case"], e.reason)
    except Exception:
        row = result(request["case"], "internal")
    print(json.dumps(row))
