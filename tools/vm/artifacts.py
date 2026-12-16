"""Build once per command, pin exactly the files placed on the test CD."""

import json
import os
import re
import struct
import subprocess
from pathlib import Path

from common import LabError, require
from provision.media import digest, verify

TARGET = "x86_64-pc-windows-gnu"
NAMES = {"aconsole.exe", "conpty.exe", "aconsole.toml", "windows-copy.ps1"}


def machine(path):
    with path.open("rb") as f:
        require(f.read(2) == b"MZ", "artifact")
        f.seek(60)
        data = f.read(4)
        require(len(data) == 4, "artifact")
        f.seek(struct.unpack("<I", data)[0])
        require(f.read(6) == b"PE\0\0\x64\x86", "artifact")


def validate(files, meta):
    require(
        set(files) == NAMES == set(meta["sha256"])
        and meta["target"] == TARGET
        and re.fullmatch("[a-f0-9]{40}", meta["revision"]),
        "artifact",
    )
    for name, path in files.items():
        verify(path, meta["sha256"][name], "artifact")
        if name.endswith(".exe"):
            machine(path)


def build(repo):
    env = dict(os.environ)
    env.setdefault("CARGO_BUILD_JOBS", "1")
    env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")

    def command(*args):
        return subprocess.run(
            args,
            env=env,
            cwd=repo,
            capture_output=True,
            check=True,
            text=True,
            timeout=3600,
        ).stdout

    try:
        revision = command("git", "rev-parse", "HEAD").strip()
        command("sh", "tools/build.sh", "windows")
        messages = command(
            "cargo",
            "test",
            "--locked",
            "--target",
            TARGET,
            "--test",
            "conpty",
            "--no-run",
            "--message-format=json",
        )
        (test,) = [
            Path(m["executable"])
            for m in map(json.loads, messages.splitlines())
            if m.get("executable") and m["target"]["name"] == "conpty"
        ]
        files = {
            "aconsole.exe": test.parents[2] / "release/aconsole.exe",
            "conpty.exe": test,
            "aconsole.toml": repo / "examples/aconsole.toml",
            "windows-copy.ps1": repo / "tools/windows-copy.ps1",
        }
        meta = dict(
            target=TARGET,
            revision=revision,
            sha256={name: digest(path) for name, path in files.items()},
        )
        validate(files, meta)
        return files, meta
    except (ValueError, OSError, subprocess.SubprocessError):
        raise LabError("artifact") from None
