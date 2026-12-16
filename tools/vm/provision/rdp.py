"""Coordinate a single server through two real RDP implementations."""

import os
import re
import shutil
import time

from common import LabError, require
from lifecycle import call

from provision.guest import boot, login
from provision.viewer import launch


def confirm(lines):
    steps = [line for line in lines if re.fullmatch(r"(connected|phase)[0-2]", line)]
    sizes = [
        line for line in lines if re.fullmatch(r"size [1-9]\d{0,2} [1-9]\d{0,2}", line)
    ]
    require(
        steps == [label + str(i) for i in range(3) for label in ("connected", "phase")]
        and len(set(sizes)) == len(sizes) == 3,
        "incomplete",
    )
    return "ok"


def events(slot):
    path = slot / "status"
    if not path.exists():
        return []
    with os.fdopen(os.open(path, os.O_NOFOLLOW | os.O_RDONLY), "rb") as f:
        data = f.read(65537)
    require(len(data) <= 65536, "guest")
    return data.decode("ascii", "replace").replace("\r", "").split("\n")[:-1]


def client(run, w, cert, deadline):
    folder = run.path / "client-cd"
    folder.mkdir()
    for name in ("client.ps1", "start.cmd", "nonce", "account"):
        shutil.copyfile(
            run.path / "data" / name,
            folder / ("run.ps1" if name == "client.ps1" else name),
        )
    (folder / "cert").write_text(cert)
    shutil.copyfile(w["secret_file"], folder / "login")
    iso = run.path / "client.iso"
    call("genisoimage", "-quiet", "-J", "-R", "-o", iso, folder)
    os.chown(iso, -1, run.path.stat().st_gid)
    iso.chmod(0o640)
    slot = boot(run, w, iso, "client", "linux")
    login(slot, w, min(deadline, time.monotonic() + 180))
    return slot


def test(run, w, server, deadline):
    viewer = launch(run, w)

    def wait(slot, pattern, seconds=160, peer=None):
        end = min(deadline, time.monotonic() + seconds)
        while time.monotonic() < end:
            if peer:
                for event in events(peer):
                    if event.startswith(run.run + " "):
                        raise LabError(event[33:])
            for line in events(slot):
                if match := re.fullmatch(pattern, line):
                    return match
                if line.startswith(run.run + " "):
                    reason = line[33:]
                    raise LabError(reason if reason != "ok" else "incomplete")
            require(run.active(slot.name) > 0 and run.active("viewer") > 0, "guest")
            time.sleep(1)
        raise LabError("timeout")

    cert = wait(server, "cert ([A-F0-9]{64})")[1]
    run.save("first")
    (viewer / "go0").touch(exist_ok=False)
    wait(server, "phase0")
    run.save("disconnect")
    (viewer / "leave0").touch(exist_ok=False)
    until = min(deadline, time.monotonic() + 35)
    while not (viewer / "left0").exists():
        require(time.monotonic() < until, "timeout")
        time.sleep(1)
    run.save("mstsc")
    mstsc = client(run, w, cert, deadline)
    run.save("mstsc")
    wait(server, "phase1", peer=mstsc)
    wait(mstsc, "left1")
    run.save("reconnect")
    (viewer / "go2").touch(exist_ok=False)
    wait(server, "phase2")
    run.save("collect")
    (viewer / "leave2").touch(exist_ok=False)
    wait(server, run.run + " (ok)", 45)
    return confirm(events(server))
