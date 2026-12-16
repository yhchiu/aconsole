"""Run one measurement workload under the same host lock as interactive suites."""

import json
import os
import re
import shutil
import time
from pathlib import Path

from common import RAM, LabError, require, result
from lifecycle import call
from report import RULES, assessment, metric

from provision.guest import HERE, boot, login, make_iso, overlay
from provision.media import verify
from provision.rdp import events
from provision.viewer import dependencies, launch


def exclusive():
    # Also refuse competing jobs outside the lab registry.
    for item in Path("/proc").glob("[0-9]*/comm"):
        try:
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
    for app in ("Xvfb", "xkbcomp", "xdotool"):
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
    script = (HERE / "drivers/linux.sh").read_text()
    cfg = dict(
        users=[],
        write_files=[dict(path="/opt/start", permissions="0755", content=script)],
        runcmd=[["/opt/start", case, "quick" if quick else "full", run.run]],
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


def decode(lines, case, platform, quick, exclusive_run):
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
    require(env and env["width"] >= 1500 and env["height"] >= 1050, "environment")
    reason = assessment(case, platform, metrics)
    return dict(result(case, reason), metrics=metrics, environment=env)


def measure(req, run):
    c, case, meta = req["config"], req["case"], req["metadata"]
    quick = c.get("quick", False)
    platform = c["platform"]
    exclusive()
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
        slot = boot(run, w, iso, rdp=True)
        login(slot, w, min(deadline, time.monotonic() + 180))
        launch(run, w, benchmark=True)
    while time.monotonic() < deadline:
        lines = events(slot)
        for line in lines:
            if line.startswith(run.run + " "):
                require(line[33:] == "ok", LabError(line[33:]).reason)
                return decode(
                    lines, case, platform, quick, c.get("exclusive", False) is True
                )
        require(run.active(slot.name) > 0, "incomplete")
        time.sleep(3)
    raise LabError("timeout")
