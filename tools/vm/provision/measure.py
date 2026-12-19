"""Run one measurement workload under the same host lock as interactive suites."""

import json
import os
import re
import shutil
import time
from pathlib import Path

from common import RAM, LabError, require, result
from drivers.series import shape
from lifecycle import call
from probes import IDLE_PROBES, RECLAIM, TIMING, timing
from report import (
    RULES,
    assessment,
    cycle_samples,
    finite,
    idle_result,
    metric,
    summarize,
)

from provision.guest import HERE, boot, login, make_iso, overlay
from provision.media import verify
from provision.rdp import events
from provision.viewer import dependencies, launch


def exclusive(owned=(), *, local_pid=None, editor=None):
    outside = {}
    # Also refuse competing jobs outside the lab registry.
    for item in Path("/proc").glob("[0-9]*/comm"):
        try:
            if local_pid is not None and item.parent.name == str(local_pid):
                continue
            if editor and item.parent.name == editor[0]:
                fields = (item.parent / "stat").read_text().rsplit(")", 1)[1].split()
                require(fields[19] == editor[1] and fields[1] == str(local_pid), "busy")
                continue
            if owned and (item.parent / "cgroup").read_text() in owned:
                continue
            command = item.read_text().strip()
        except (FileNotFoundError, ProcessLookupError):
            continue
        require(
            not command.startswith(
                (
                    "qemu-system",
                    "qemu-kvm",
                    "cargo",
                    "rustc",
                    "aconsole",
                    "cc1",
                    "ld.lld",
                )
            ),
            "busy",
        )
        try:
            # Account for other userspace jobs even if their names are unknown.
            fields = (item.parent / "stat").read_text().rsplit(")", 1)[1].split()
            if not int(fields[6]) & 0x200000:  # PF_KTHREAD
                outside[(item.parent.name, fields[19])] = int(fields[11]) + int(
                    fields[12]
                )
        except (FileNotFoundError, ProcessLookupError):
            continue
    return outside


def check_load(before, after, elapsed):
    # Ignore small amounts of system service activity. 100% is one core.
    ticks = sum(max(0, value - before.get(key, 0)) for key, value in after.items())
    require(ticks <= 0.1 * elapsed * os.sysconf("SC_CLK_TCK"), "busy")


def runtime(run, data):
    # Copy only distribution binaries, their shared libraries and public XKB/fonts.
    deps = run.path / "packages"
    for url, sha in dependencies():
        if any(
            name in url
            for name in (
                "xvfb_",
                "x11-xkb-utils_",
                "xdotool_",
                "xclip_",
                "libxdo",
                "libxkbfile",
                "libxfont",
                "libfontenc",
                "libxmu",
                "libxt6",
                "libxpm",
                "libxaw",
            )
        ):
            call(
                "dpkg-deb",
                "-x",
                verify(run.root / "cache/viewer" / (sha + ".deb"), sha),
                deps,
            )
    extra = deps / "usr/lib/x86_64-linux-gnu"
    lib = Path("/usr/lib/x86_64-linux-gnu")
    libs = data / "libs"
    libs.mkdir()
    env = dict(os.environ, LD_LIBRARY_PATH=str(extra))
    files = []
    for app in ("Xvfb", "xkbcomp", "xdotool", "xclip"):
        path = deps / "usr/bin" / app
        if not path.is_file():
            path = Path(shutil.which(app))
        shutil.copyfile(path, data / app)
        files.append(path)
    for pattern in (
        "libX*.so.?",
        "libxcb*.so.?",
        "libxkbcommon*.so.?",
        "libfontconfig.so.1",
        "libvulkan.so.1",
        "libvulkan_lvp.so",
    ):
        for path in lib.glob(pattern):
            shutil.copyfile(path, libs / path.name)
            files.append(path)
    out = call("ldd", *files, env=env).decode()
    require("not found" not in out, "tools")
    for path in set(re.findall(r"=> (/\S+) \(", out)):
        name = Path(path).name
        if name not in {
            "libc.so.6",
            "libm.so.6",
            "libpthread.so.0",
            "libdl.so.2",
            "librt.so.1",
        }:
            shutil.copyfile(path, libs / name)
    shutil.copytree("/usr/share/X11/xkb", data / "xkb")
    shutil.copytree("/usr/share/fonts/truetype/dejavu", data / "fonts")
    shutil.copyfile("/usr/share/vulkan/icd.d/lvp_icd.json", data / "vulkan.json")


def linux(run, c, case, quick):
    slot = overlay(run, "linux", c["linux"]["disk"])
    call("qemu-img", "resize", "-q", slot / "disk", "10G")
    data = run.path / "data"
    data.mkdir()
    runtime(run, data)
    shutil.copyfile(HERE / "payload/aconsole", data / "aconsole")
    shutil.copyfile(HERE / "drivers/linux.py", data / "linux.py")
    for script in ("series.py", "produce.py", "replies.py"):
        shutil.copyfile(HERE / "drivers" / script, data / script)
    script = (HERE / "drivers/linux.sh").read_text()
    cfg = dict(
        users=[],
        write_files=[dict(path="/opt/start", permissions="0755", content=script)],
        runcmd=[
            [
                "/opt/start",
                case,
                c.get("probe") or ("quick" if quick else "full"),
                run.run,
            ]
        ],
    )
    (run.path / "seed").write_text("#cloud-config\n" + json.dumps(cfg))
    call("cloud-localds", run.path / "seed.iso", run.path / "seed")
    call("genisoimage", "-quiet", "-R", "-o", run.path / "data.iso", data)
    for p in (run.path / "seed.iso", run.path / "data.iso"):
        os.chown(p, -1, run.path.stat().st_gid)
        p.chmod(0o640)
    run.launch(
        "linux",
        f"""qemu-system-x86_64 -accel kvm -cpu host -smp 4 -m {RAM["linux"]} -display none -qmp unix:qmp,server=on,wait=off -serial file:console -serial file:status -nic user,restrict=on,model=virtio
      -drive file=disk,if=virtio,format=qcow2 -drive file=../seed.iso,if=virtio,format=raw,readonly=on -drive file=../data.iso,media=cdrom,format=raw,readonly=on""".split(),
    )
    return slot


def soak_blocks(lines, case, quick, eligible):
    blocks, length, keep = shape(case, quick)
    duration = blocks * length
    tabs = 1 if case == "steady" else 10
    records = [
        line.split()
        for line in lines
        if line.startswith(("saturated ", "block ", "complete "))
    ]
    require(
        len(records) == blocks + 2
        and records[0] == ["saturated", str(tabs)]
        and records[-1] == ["complete", str(duration)],
        "samples",
    )
    windows = []
    segments = []
    for i, record in enumerate(records[1:-1], 1):
        require(
            len(record) == keep + 4 and record[:2] == ["block", str(i * length)],
            "samples",
        )
        try:
            handles, threads = map(int, record[2:4])
            samples = list(map(float, record[4:]))
        except ValueError:
            raise LabError("samples") from None
        require(
            0 < handles <= 1000000
            and 0 < threads <= 1000000
            and all(finite(v) and v > 0 for v in samples),
            "samples",
        )
        windows.append(samples)
        segments.append(
            dict(
                end=i * length,
                n=keep,
                private=summarize(samples),
                handles=handles,
                threads=threads,
            )
        )
    width = 6 if case == "rotate" and not quick else 1
    first = summarize([v for w in windows[:width] for v in w])
    last = summarize([v for w in windows[-width:] for v in w])
    return metric(case, duration, last, eligible, first), segments


def progress(lines, case, quick):
    """Last whole interval received. Never infer samples for an interruption."""
    blocks, length, _ = shape(case, quick)
    expected = 1
    stage = "boot"
    for line in lines:
        if line.startswith("budget ") and stage == "boot":
            stage = "warmup"
        if line == ("saturated 1" if case == "steady" else "saturated 10"):
            stage = "saturated"
        if line.startswith("block "):
            if expected > blocks or not line.startswith(f"block {expected * length} "):
                break
            stage = f"block{expected}"
            expected += 1
    return stage


def decode(lines, case, platform, quick, exclusive_run, probe=None):
    lines = list(lines)
    metrics = []
    env = None
    for line in lines:
        if line.startswith("env "):
            _, backend, device, width, height, build = line.split()
            env = dict(
                backend=backend,
                device=device,
                width=int(width),
                height=int(height),
                os_build=int(build),
                desktop="x11" if platform == "linux" else "rdp",
                scale=100,
                vcpus=4,
                memory_mib=RAM[platform],
                refresh=0,
                system=platform,
                exclusive=exclusive_run,
                target="x86_64-unknown-linux-gnu"
                if platform == "linux"
                else "x86_64-pc-windows-gnu",
            )
        if line.startswith("stat "):
            _, name, count, value, *other = line.split()
            require(
                name in RULES and name not in {m["name"] for m in metrics}, "samples"
            )
            metrics.append(
                metric(
                    name,
                    int(count),
                    float(value),
                    not quick and exclusive_run,
                    float(other[0]) if other else None,
                )
            )
    if probe == "rebuild":
        from probes import clean_rebuild

        require(
            case == "benchmark"
            and platform == "windows"
            and exclusive_run
            and not quick
            and not metrics
            and env
            and (env["backend"], env["device"]) == ("Dx12", "Cpu"),
            "samples",
        )
        samples = [
            [mode, *map(int, values)]
            for _, mode, *values in (
                line.split() for line in lines if line.startswith("rebuild ")
            )
        ]
        return dict(
            result(case, "samples"), environment=env, rebuild=clean_rebuild(samples)
        )
    if probe in RECLAIM:
        from probes import clean_reclaim

        require(
            case == "benchmark"
            and platform == "windows"
            and exclusive_run
            and not quick
            and not metrics
            and env
            and (env["backend"], env["device"])
            == (("unknown", "unknown") if probe == "reclaim-pty" else ("Gdi", "Cpu")),
            "samples",
        )
        samples = [
            list(map(int, line.split()[1:]))
            for line in lines
            if line.startswith("retired ")
        ]
        return dict(
            result(case, "samples"),
            environment=env,
            probe=probe,
            reclaim=clean_reclaim(samples, probe),
        )
    if probe in TIMING:
        console = probe.startswith("console")
        require(
            case == "benchmark"
            and platform == "windows"
            and not metrics
            and env
            and (env["width"], env["height"])
            == ((1280, 800) if console else (1600, 1200)),
            "environment",
        )
        if console:
            env["desktop"] = "console"
        return dict(
            result(case, "samples"), environment=env, probe=probe, timing=timing(lines)
        )
    require(env and env["width"] >= 1500 and env["height"] >= 1050, "environment")
    if probe in IDLE_PROBES:
        require(case == "benchmark" and exclusive_run and not quick, "samples")
        editor = [line.split()[1:] for line in lines if line.startswith("editor ")]
        require(len(editor) == int(probe.startswith("settings")), "samples")
        values = [float(v) for v in editor[0]] if editor else []
        return dict(
            result(case, "samples"),
            environment=env,
            probe=probe,
            idle=idle_result(probe, env, metrics, values),
        )
    if probe == "cost":
        from probes import output_cost

        require(
            case == "benchmark"
            and not metrics
            and not quick
            and exclusive_run
            and platform == "windows",
            "samples",
        )
        return dict(result(case, "samples"), environment=env, cost=output_cost(lines))
    if probe == "menu-cycles":
        from probes import menu_cycles

        require(
            case == "benchmark" and not metrics and not quick and exclusive_run,
            "samples",
        )
        return dict(
            result(case, "samples"), environment=env, menu_cycles=menu_cycles(lines)
        )
    if probe in ("menus", "menu-idle"):
        from probes import menu_samples

        require(case == "benchmark" and not metrics and not quick, "samples")
        return dict(
            result(case, "samples"),
            environment=env,
            probe=probe,
            menus=menu_samples(lines, probe),
        )
    if probe == "startup":
        from probes import startup

        require(
            case == "benchmark" and platform == "windows" and not metrics, "samples"
        )
        return dict(result(case, "samples"), environment=env, startup=startup(lines))
    if probe == "footprint":
        from probes import footprint

        require(
            case == "benchmark" and platform == "windows" and not metrics, "samples"
        )
        return dict(
            result(case, "samples"), environment=env, footprint=footprint(lines)
        )
    if probe == "background":
        from probes import background

        require(
            case == "benchmark" and platform == "windows" and not metrics, "samples"
        )
        return dict(
            result(case, "samples"), environment=env, background=background(lines)
        )
    extra = {}
    if case == "benchmark":
        extra["batches"] = [
            {
                "index": int(i),
                "private": float(size),
                "handles": int(h),
                "threads": int(t),
            }
            for _, i, size, h, t in (
                line.split() for line in lines if line.startswith("cycle ")
            )
        ]
    if quick and case == "benchmark":
        extra["cross"] = [
            dict(
                phase=phase,
                private=float(size),
                independent=float(other),
                cpu=float(cpu),
                independent_cpu=float(second),
            )
            for _, phase, size, other, cpu, second in (
                line.split() for line in lines if line.startswith("cross ")
            )
        ]
    if case in ("steady", "rotate"):
        require(not metrics, "samples")
        extra["budgets"] = []
        for line in lines:
            if line.startswith("budget"):
                require(re.fullmatch(r"budget( [0-9]{1,10}){19,37}", line), "samples")
                extra["budgets"].append(list(map(int, line.split()[1:])))
        tabs = 1 if case == "steady" else 10
        phases = [
            line.split()[0]
            for line in lines
            if line.startswith(("budget ", "saturated ", "block ", "complete "))
        ]
        require(
            phases
            == ["budget"] * (2 * tabs + (0 if quick else 2))
            + ["saturated"]
            + ["block"] * shape(case, quick)[0]
            + ["budget", "complete"],
            "samples",
        )
        item, extra["segments"] = soak_blocks(
            lines, case, quick, not quick and exclusive_run
        )
        metrics.append(item)
    reason = assessment(
        case, platform, metrics, extra.get("segments"), extra.get("budgets")
    )
    if case == "benchmark":
        cycle_samples(
            extra["batches"], next(m for m in metrics if m["name"] == "cycles")
        )
    return dict(result(case, reason), metrics=metrics, environment=env, **extra)


def measure(req, run):
    c, case, meta = req["config"], req["case"], req["metadata"]
    quick = c.get("quick", False)
    platform = c["platform"]
    rdp = platform == "windows" and not (c.get("probe") or "").startswith("console")
    if case in ("steady", "rotate"):
        blocks, length, _ = shape(case, quick)
        require(c["timeout"] >= blocks * length + (30 if quick else 180), "config")
    before = exclusive()
    start = time.monotonic()
    time.sleep(3)
    check_load(before, exclusive(), time.monotonic() - start)
    deadline = time.monotonic() + c["timeout"]
    if platform == "linux":
        from provision.guest import image

        image(Path(c["linux"]["disk"]), c["linux"]["sha256"])
        verify(HERE / "payload/aconsole", meta["sha256"]["aconsole"], "artifact")
        slot = linux(run, c, case, quick)
    else:
        from provision.guest import check_base

        check_base(c)
        w = c["windows"]
        iso = make_iso(run, case, w["account"], meta, c)
        slot = boot(run, w, iso, rdp=rdp)
        login(slot, w, min(deadline, time.monotonic() + 180))
        if rdp:
            launch(
                run,
                w,
                benchmark=True,
                pointer=c.get("probe") not in ("menus", "menu-cycles"),
            )
    owned = [run.active(slot.name)]
    if rdp:
        owned.append(run.active("viewer"))
    owned = {(Path("/proc") / str(pid) / "cgroup").read_text() for pid in owned}
    before = exclusive(owned)
    start = time.monotonic()
    stage = "boot"
    while time.monotonic() < deadline:
        now = time.monotonic()
        if now - start >= 3:
            try:
                after = exclusive(owned)
                check_load(before, after, now - start)
            except LabError as error:
                if error.reason == "busy" and case in ("steady", "rotate"):
                    return dict(result(case, "busy"), stage=stage)
                raise
            before, start = after, now
        lines = events(slot)
        if case in ("steady", "rotate"):
            stage = progress(lines, case, quick)
        for line in lines:
            if case == "benchmark" and line.startswith(("stat ", "cycle ")):
                stage = (
                    line.split()[1]
                    if line.startswith("stat ")
                    else "batch" + line.split()[1]
                )
            if line.startswith(run.run + " "):
                if line[33:] != "ok":
                    row = dict(result(case, LabError(line[33:]).reason), stage=stage)
                    for event in lines:
                        if event.startswith("foreground "):
                            row["foreground"] = event[11:]
                        if case == "benchmark" and re.fullmatch(
                            r"failure [a-z_]+ [0-9]{1,4} [0-9]{1,3}", event
                        ):
                            _, step, position, source = event.split()
                            row["failure"] = [step, int(position), int(source)]
                    break
                row = decode(
                    lines,
                    case,
                    platform,
                    quick,
                    c.get("exclusive", False) is True,
                    c.get("probe"),
                )
                break
        else:
            row = None
        if row is None and (
            run.active(slot.name) <= 0 or (rdp and run.active("viewer") <= 0)
        ):
            row = dict(result(case, "incomplete"), stage=stage)
        if row:
            if case in ("steady", "rotate") and platform == "windows":
                states = [s for s in lines if s.startswith("licensed ")]
                if states in (["licensed 0"], ["licensed 1"]):
                    row["licensed"] = states == ["licensed 1"]
            if rdp and row["reason"] != "ok":
                path = run.path / "viewer" / "viewer-exit"
                if path.exists():
                    with os.fdopen(
                        os.open(path, os.O_NOFOLLOW | os.O_RDONLY), "rb"
                    ) as f:
                        code = f.read(5)
                    if re.fullmatch(rb"-?[0-9]{1,3}", code):
                        row["viewer_exit"] = int(code)
                path = path.with_name("viewer-status")
                if path.exists():
                    with os.fdopen(
                        os.open(path, os.O_NOFOLLOW | os.O_RDONLY), "rb"
                    ) as f:
                        row["viewer_status"] = f.read(16).decode("ascii", "replace")
            return row
        time.sleep(3)
    return dict(result(case, "timeout"), stage=stage)
