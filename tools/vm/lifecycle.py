"""Only a root-owned journal can authorize cleanup. QEMU can write its slot only."""

import fcntl
import json
import os
import pwd
import shutil
import socket
import subprocess
import time
from contextlib import contextmanager
from pathlib import Path

from common import RAM, RUN, LabError, require


def call(*args, timeout=120, **kw):
    try:
        return subprocess.run(
            args,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=True,
            timeout=timeout,
            **kw,
        ).stdout
    except subprocess.TimeoutExpired:
        raise LabError("timeout") from None
    except (OSError, subprocess.CalledProcessError):
        raise LabError("tools") from None


def identity(path):
    st = path.lstat()
    require(path.resolve() == path and path.is_dir(), "cleanup")
    return [st.st_dev, st.st_ino, st.st_uid]


@contextmanager
def lock(path):
    with os.fdopen(
        os.open(path, os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW, 0o600), "w"
    ) as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise LabError("busy") from None
        yield


def qmp(path, command, **args):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(5)
        s.connect(str(path / "qmp"))
        with s.makefile("rb") as f:
            require("QMP" in json.loads(f.readline(65536)), "guest")
            for op, values in [("qmp_capabilities", {}), (command, args)]:
                s.sendall(
                    json.dumps(dict(execute=op, arguments=values)).encode() + b"\n"
                )
                for _ in range(32):
                    msg = json.loads(f.readline(65536))
                    if "return" in msg:
                        break
                    require("event" in msg, "guest")
                else:
                    raise LabError("guest")
            return msg["return"]


def unit_info(unit):
    fields = "LoadState,ActiveState,Description,WorkingDirectory,MainPID,InvocationID"
    out = call("systemctl", "show", unit, "--property=" + fields, timeout=12)
    return dict(line.split("=", 1) for line in out.decode().splitlines())


class Run:
    def __init__(self, root, run):
        require(RUN.fullmatch(run), "config")
        self.root = Path(root)
        require(
            identity(self.root)[2] == os.geteuid()
            and not self.root.stat().st_mode & 0o022,
            "config",
        )
        self.path = self.root / run
        self.journal = self.root / (run + ".json")
        self.run = run
        self.state = {"run": run, "slots": {}, "phase": "creating"}

    def save(self, phase):
        self.state["phase"] = phase
        temp = self.journal.with_suffix(".new")
        with os.fdopen(
            os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, 0o600),
            "w",
        ) as f:
            json.dump(self.state, f)
            f.flush()
            os.fsync(f.fileno())
        temp.replace(self.journal)

    def begin(self):
        require(not any(self.root.glob("*.json")), "busy")
        self.path.mkdir(mode=0o700)
        self.state["identity"] = identity(self.path)
        self.save("created")

    def slot(self, role):
        require(role in RAM and role not in self.state["slots"], "config")
        user = pwd.getpwnam("libvirt-qemu")
        os.chown(self.path, -1, user.pw_gid)
        self.path.chmod(0o710)
        slot = self.path / role
        slot.mkdir(mode=0o700)
        os.chown(slot, user.pw_uid, user.pw_gid)
        self.state["slots"][role] = {"identity": identity(slot)}
        self.save("disk")
        return slot

    def unit(self, role):
        return f"aconsole-{self.run}-{role}.service"

    def launch(self, role, argv, network=None):
        path = self.path / role
        info = self.state["slots"][role]
        require(identity(path) == info["identity"] and "service" not in info, "cleanup")
        unit = self.unit(role)
        require(unit_info(unit)["LoadState"] == "not-found", "busy")
        props = ["PrivateNetwork=yes"]
        if network:
            pid = self.active(network)
            require(
                pid > 1
                and os.readlink(f"/proc/{pid}/ns/net") != os.readlink("/proc/1/ns/net"),
                "guest",
            )
            props = [f"NetworkNamespacePath=/proc/{pid}/ns/net"]
        if role == "viewer":
            props.append(f"BindReadOnlyPaths={path}/deps/usr/bin:/usr/bin")
        info["service"] = unit
        self.save("boot")
        props += [
            "NoNewPrivileges=yes",
            "ProtectSystem=strict",
            "ProtectHome=yes",
            "PrivateTmp=yes",
            "UMask=0077",
            f"ReadWritePaths={path}",
            "TimeoutStopSec=20s",
        ]
        call(
            "systemd-run",
            "--quiet",
            "--collect",
            "--unit=" + unit,
            "--description=" + unit,
            "--uid=libvirt-qemu",
            "--working-directory=" + str(path),
            *["--property=" + p for p in props],
            *argv,
        )
        info["invocation"] = unit_info(unit)["InvocationID"]
        self.save("running")

    def active(self, role):
        slot = self.state["slots"][role]
        if "service" not in slot:
            return 0
        unit = self.unit(role)
        require(slot["service"] == unit, "cleanup")
        info = unit_info(unit)
        if info["LoadState"] == "not-found":
            return 0
        require(
            info["Description"] == unit
            and info["WorkingDirectory"] == str(self.path / role)
            and info["InvocationID"] == slot.get("invocation", info["InvocationID"]),
            "cleanup",
        )
        if info["ActiveState"] in ("inactive", "failed") and info["MainPID"] == "0":
            return 0
        return int(info["MainPID"]) or -1

    def stop(self, role):
        if not self.active(role):
            return
        if role != "viewer":
            try:
                qmp(self.path / role, "system_powerdown")
            except (ValueError, OSError, LabError):
                pass
            end = time.monotonic() + 40
            while time.monotonic() < end and self.active(role):
                time.sleep(2)
        if self.active(role):
            call("systemctl", "stop", self.unit(role), timeout=35)
        require(not self.active(role), "cleanup")

    def cleanup(self):
        if not self.journal.exists():
            require(not os.path.lexists(self.path), "cleanup")
            return
        require(
            self.journal.resolve() == self.journal
            and self.journal.stat().st_uid == os.geteuid(),
            "cleanup",
        )
        self.state = json.loads(self.journal.read_text())
        require(self.state["run"] == self.run, "cleanup")
        if os.path.lexists(self.path):
            require(identity(self.path) == self.state["identity"], "cleanup")
            slots = self.state["slots"]
            for role, info in slots.items():
                require(
                    role in RAM and identity(self.path / role) == info["identity"],
                    "cleanup",
                )
            self.save("stopping")
            for role in ("viewer", "client", "windows", "linux"):
                if role in slots:
                    self.stop(role)
            require(not any(self.active(role) for role in slots), "cleanup")
            require(
                shutil.rmtree.avoids_symlink_attacks
                and identity(self.path) == self.state["identity"],
                "cleanup",
            )
            self.save("removing")
            shutil.rmtree(self.path)
        else:
            require(self.state["phase"] == "removing", "cleanup")
        self.journal.unlink()
