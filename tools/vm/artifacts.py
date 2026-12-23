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


def build(repo, diagnostic=False, *, heap=False):
    diagnostic = diagnostic or heap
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
        command(
            "sh",
            "tools/build.sh",
            "probe-heap" if heap else "probe-windows" if diagnostic else "windows",
        )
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
        # Cargo may place test binaries in deps/ or a nested build output.
        target = next((p for p in test.parents if p.name == TARGET), None)
        require(target is not None, "artifact")
        files = {
            "aconsole.exe": target
            / ("diagnostic" if diagnostic else "release")
            / "aconsole.exe",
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


LINUX = "x86_64-unknown-linux-gnu"


def build_linux(repo):
    try:
        subprocess.run(
            ["sh", "tools/build.sh", "release"],
            cwd=repo,
            check=True,
            capture_output=True,
            timeout=3600,
        )
        binary = (
            repo / os.environ.get("CARGO_TARGET_DIR", "target") / "release/aconsole"
        )
        with binary.open("rb") as f:
            header = f.read(20)
        require(
            header.startswith(b"\x7fELF\x02\x01") and header[18:20] == b"\x3e\0",
            "artifact",
        )
        revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=repo, text=True
        ).strip()
        return {"aconsole": binary}, dict(
            revision=revision, target=LINUX, sha256={"aconsole": digest(binary)}
        )
    except (OSError, subprocess.SubprocessError):
        raise LabError("artifact") from None


def reference(bundle, config):
    files, meta = bundle
    binary = Path(config["path"])
    name = "aconsole" if meta["target"] == LINUX else "aconsole.exe"
    require(
        binary.is_absolute()
        and config["target"] == meta["target"]
        and re.fullmatch("[a-f0-9]{40}", config["revision"]),
        "artifact",
    )
    verify(binary, config["sha256"], "artifact")
    if name == "aconsole.exe":
        machine(binary)
    else:
        with binary.open("rb") as f:
            header = f.read(20)
        require(
            header.startswith(b"\x7fELF\x02\x01") and header[18:20] == b"\x3e\0",
            "artifact",
        )
    return {**files, name: binary}, dict(
        meta,
        revision=config["revision"],
        sha256={**meta["sha256"], name: config["sha256"]},
    )
