"""Linux controller. Send the runner and its request over a verified SSH channel."""

import argparse
import io
import json
import re
import secrets
import shlex
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

from common import (
    CASES,
    RUN,
    LabError,
    exit_code,
    require,
    resources,
    result,
    valid_path,
)
from report import compare, public, render
from probes import IDLE_PROBES, RECLAIM, TIMING

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
BOOT = """import os,sys,tempfile,zipfile,io,runpy
os.umask(0o077)
with tempfile.TemporaryDirectory() as d:
    with zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read())) as package:
        package.extractall(d)
    sys.path.insert(0,d)
    runpy.run_path(d+'/worker.py',run_name='__main__')
"""


def arguments(argv):
    p = argparse.ArgumentParser()
    p.add_argument("--config", type=Path)
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--output", type=Path, default=REPO / "target/vm/results")
    p.add_argument("--baseline", type=Path, action="append", default=[])
    p.add_argument("--run")
    p.add_argument("--platform", choices=("windows", "linux"), default="linux")
    p.add_argument(
        "--probe",
        choices=(
            "background",
            "footprint",
            "startup",
            "cost",
            "menus",
            "menu-idle",
            "menu-cycles",
            "rebuild",
            *IDLE_PROBES,
            *RECLAIM,
            *TIMING,
        ),
    )
    p.add_argument("--quick", action="store_true")
    p.add_argument("--duration", choices=["30m", "72h"])
    p.add_argument("action", choices=["prepare", "test", "cleanup"])
    p.add_argument(
        "suite",
        nargs="?",
        choices=["smoke", "desktop", "ssh", "rdp", "benchmark", "soak", "all"],
    )
    a = p.parse_args(argv)
    if (a.action == "test") != bool(a.suite) or (a.suite == "soak") != bool(a.duration):
        p.error("test requires a suite. Only soak requires --duration")
    if (
        (a.action == "cleanup") != (a.run is not None)
        or a.run
        and not RUN.fullmatch(a.run)
    ):
        p.error("cleanup requires --run followed by 32 lowercase hexadecimal digits")
    if a.probe and (
        a.suite != "benchmark"
        or a.baseline
        or a.quick
        or (a.probe == "menu-idle" and a.platform != "linux")
        or (
            a.probe not in ("menus", "menu-idle", "menu-cycles", *IDLE_PROBES)
            and a.platform != "windows"
        )
    ):
        p.error(
            "--probe requires a supported benchmark platform without --quick or --baseline"
        )
    if not a.dry_run and not a.config:
        p.error("--config is required")
    return a


def load(path, dry):
    path = (path or HERE / "config.example.toml").resolve()
    require(dry or not path.is_relative_to(REPO), "config")
    c = tomllib.loads(path.read_text())
    require(
        re.fullmatch(r"(?:[a-zA-Z_][\w.-]*@)?[a-zA-Z0-9][\w.-]*", c["host"])
        and valid_path(c["root"]),
        "config",
    )
    require(
        type(c["timeout"]) is int
        and 60 <= c["timeout"] <= 360000
        and type(c["minimum_qemu"]) is int,
        "config",
    )
    return c


def cases(a):
    if a.suite == "all":
        return CASES[:-1]
    if a.suite == "soak":
        return ("rotate" if a.duration == "72h" else "steady",)
    return (a.suite or a.action,)


def package(request, extra):
    buf = io.BytesIO()
    with zipfile.ZipFile(
        buf, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=1
    ) as z:
        for path in HERE.rglob("*"):
            if (
                path.suffix in (".py", ".ps1", ".cmd", ".xml", ".sh")
                and path.is_file()
                and not path.is_symlink()
                and "tests" not in path.relative_to(HERE).parts
            ):
                z.write(path, path.relative_to(HERE))
        for name, path in extra.items():
            z.write(path, "payload/" + name)
        z.writestr("request.json", json.dumps(request))
    return buf.getvalue()


def remote(c, case, run, extra=None, metadata=None):
    cmd = [
        "ssh",
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oConnectTimeout=12",
        "-oServerAliveInterval=15",
        "-oServerAliveCountMax=3",
        c["host"],
        "python3 -I -c " + shlex.quote(BOOT),
    ]
    req = dict(config=c, case=case, run=run, metadata=metadata or {})
    try:
        proc = subprocess.run(
            cmd,
            input=package(req, extra or {}),
            capture_output=True,
            timeout=c["timeout"] + 150,
        )
        require(proc.returncode == 0, "ssh")
        data = json.loads(proc.stdout)
        require(isinstance(data, dict) and data.get("case") == case, "incomplete")
        require(
            data.get("reason") != "ok" or data.get("cleanup") in ("done", "failed"),
            "incomplete",
        )
        return public({k: v for k, v in data.items() if k != "build"})
    except subprocess.TimeoutExpired:
        raise LabError("timeout") from None
    except (ValueError, KeyError, TypeError, OSError):
        raise LabError("ssh") from None


def save(directory, rows, reference=()):
    directory.mkdir(parents=True, exist_ok=True)
    clean = [public(r) for r in rows]
    interleaved = [r.get("version") for r in clean if r["case"] == "benchmark"] == list(
        SCHEDULE
    )
    for row in clean:
        if row.get("version") == "candidate" and interleaved:
            compare(
                row, [r for r in clean if r.get("version") in ("repeat", "reference")]
            )
        elif row.get("version") == "single":
            compare(row, [r for r in reference if r["case"] == row["case"]])
    (directory / "result.json").write_text(
        json.dumps(clean, ensure_ascii=False, indent=2) + "\n"
    )
    (directory / "result.md").write_text(render(clean))


SCHEDULE = (
    "repeat",
    "repeat",
    "reference",
    "candidate",
    "candidate",
    "reference",
)


def matrix(a, c):
    for case in cases(a):
        if case == "benchmark" and c.get("reference"):
            for version in SCHEDULE:
                yield case, version
        else:
            yield case, "single"


def execute(a, c, case, run, version):
    if case not in CASES:
        return remote(c, case, run)
    from artifacts import build, build_linux, reference

    linux = case in ("benchmark", "steady", "rotate") and c["platform"] == "linux"
    attr = "linux_bundle" if linux else "bundle"
    try:
        if not hasattr(a, attr):
            if c.get("probe") in (*RECLAIM, "rebuild"):
                a.bundle = build(REPO, heap=True)
            elif c.get("probe") in ("footprint", "startup", "cost"):
                a.bundle = build(REPO, diagnostic=True)
            else:
                setattr(a, attr, (build_linux if linux else build)(REPO))
        bundle = getattr(a, attr)
        if version in ("repeat", "reference"):
            bundle = reference(bundle, c["reference"])
    except (LabError, OSError, KeyError, TypeError):
        return result(case, "artifact")
    files, meta = bundle
    row = remote(c, case, run, files, meta)
    row["build"] = meta
    row["version"] = version
    return row


def main(argv=None):
    a = arguments(argv)
    rows = []
    group = a.run or secrets.token_hex(16)
    directory = a.output / group
    try:
        c = load(a.config, a.dry_run)
        c.update(platform=a.platform, quick=a.quick, probe=a.probe)
        require(not a.probe or not c.get("reference"), "config")
        reference = [
            public(r) for path in a.baseline for r in json.loads(path.read_text())
        ]
        for case, version in matrix(a, c):
            run = a.run or secrets.token_hex(16)
            if a.dry_run:
                print(
                    json.dumps(
                        {
                            "case": case,
                            "version": version,
                            **resources(case, a.platform),
                            "cleanup": "run only" if case != "cleanup" else "journal",
                        }
                    )
                )
                continue
            print(f"{case} --run {run}", file=sys.stderr, flush=True)
            try:
                row = execute(a, c, case, run, version)
            except (LabError, KeyboardInterrupt) as e:
                row = result(
                    case,
                    getattr(e, "reason", "interrupted"),
                    "unknown" if case in CASES or case == "prepare" else "none",
                )
            rows.append(row)
            save(directory, rows, reference)
            if (
                row["cleanup"] in ("failed", "unknown")
                or row["reason"] == "interrupted"
            ):
                break
    except (OSError, KeyError, ValueError, TypeError, LabError) as e:
        rows.append(result("controller", getattr(e, "reason", "config")))
        if not a.dry_run:
            try:
                save(directory, rows)
            except OSError:
                pass
        return 2
    if a.dry_run:
        return 0
    print("report", group, file=sys.stderr)
    return exit_code(rows)


if __name__ == "__main__":
    sys.exit(main())
