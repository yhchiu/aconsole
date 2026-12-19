"""Cold boot an imported, shut down UEFI image. Never mount its filesystem."""

import hashlib
import json
import os
import pwd
import re
import shlex
import shutil
import time
from pathlib import Path

from common import DIGEST, RAM, LabError, require, valid_path
from lifecycle import call, qmp

from provision.media import LTSC_TW, fetch, tools, verify

FILES = ("system.qcow2", "vars.fd", "tpm/tpm2-00.permall")
HERE = Path(__file__).resolve().parents[1]


def image(path, sha):
    verify(path, sha, "base")
    info = json.loads(call("qemu-img", "info", "--output=json", path))
    require(
        info["format"] == "qcow2"
        and "backing-filename" not in info
        and not info.get("dirty-flag"),
        "base",
    )


def check_base(c, linux=False):
    w = c["windows"]
    for k in ["base", "firmware", "swtpm", "secret_file"]:
        require(valid_path(w[k]), "config")
    require(
        all(Path(w[k]).is_file() for k in ("firmware", "swtpm"))
        and re.fullmatch("[a-zA-Z0-9_-]+", w["account"])
        and DIGEST.fullmatch(w["login_shape"]),
        "config",
    )
    base = Path(w["base"])
    require(len(w["digests"]) == 3, "config")
    for i, (file, sha) in enumerate(zip(FILES, w["digests"], strict=True)):
        if i == 0:
            image(base / file, sha)
        else:
            verify(base / file, sha, "base")
    if linux:
        require(valid_path(c["linux"]["disk"]), "config")
        image(Path(c["linux"]["disk"]), c["linux"]["sha256"])


def media(w, root):
    if w.get("iso"):
        verify(Path(w["iso"]), LTSC_TW)
    if w.get("url"):
        fetch(root / "cache" / "windows.iso", w["url"], LTSC_TW)


def overlay(run, role, base):
    slot = run.slot(role)
    disk = slot / "disk"
    call("qemu-img", "create", "-q", "-f", "qcow2", "-F", "qcow2", "-b", base, disk)
    os.chown(disk, slot.stat().st_uid, slot.stat().st_gid)
    return slot


def boot(run, w, iso, role="windows", network=None, rdp=False):
    base = Path(w["base"])
    slot = overlay(run, role, base / FILES[0])
    (slot / "tpm").mkdir()
    for name in FILES[1:]:
        shutil.copyfile(base / name, slot / name)
    for name in ("tpm", *FILES[1:]):
        os.chown(slot / name, slot.stat().st_uid, slot.stat().st_gid)
    lib = w.get("library")
    require(not lib or valid_path(lib), "config")
    tpm = [
        "env",
        *([f"LD_LIBRARY_PATH={lib}:{lib}/swtpm"] if lib else []),
        w["swtpm"],
        *f"socket --tpm2 --tpmstate dir={slot}/tpm --ctrl type=unixio,path=tpm.sock --terminate --daemon".split(),
    ]
    forward = ",hostfwd=tcp:127.0.0.1:3389-:3389" if rdp else ""
    qemu = f"""qemu-system-x86_64 -machine q35,accel=kvm,smm=on -cpu host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff,hv_time -smp 4,sockets=1,cores=4,threads=1 -m {RAM[role]}
    -rtc base=localtime -vga std -display none -device qemu-xhci -device usb-tablet
    -drive if=pflash,unit=0,format=raw,readonly=on,file={w["firmware"]}
    -drive if=pflash,unit=1,format=raw,file=vars.fd -global driver=cfi.pflash01,property=secure,value=on
    -chardev socket,id=tpmchr,path=tpm.sock -tpmdev emulator,id=tpmlab,chardev=tpmchr -device tpm-crb,tpmdev=tpmlab
    -netdev user,id=lab,net=192.0.2.0/24{forward if network or rdp else ",restrict=on"} -device e1000e,netdev=lab
    -qmp unix:qmp,server=on,wait=off -serial file:status
    -drive file=disk,format=qcow2,if=none,id=system,discard=unmap -device ide-hd,drive=system,bus=ide.0,bootindex=1
    -drive if=none,id=data,media=cdrom,format=raw,readonly=on,file={iso} -device ide-cd,drive=data,bus=ide.1""".split()

    run.launch(
        role,
        ["/bin/sh", "-ec", shlex.join(tpm) + " && exec " + shlex.join(qemu)],
        network,
    )
    return slot


def frame(slot):
    p = slot / "frame.ppm"
    qmp(slot, "screendump", filename=p.name)
    try:
        with os.fdopen(os.open(p, os.O_RDONLY | os.O_NOFOLLOW), "rb") as f:
            if (
                f.readline(20) == b"P6\n"
                and f.readline(30) == b"1280 800\n"
                and f.readline(10) == b"255\n"
            ):
                data = f.read(1280 * 800 * 3)
                if len(data) == 1280 * 800 * 3:
                    return data
    finally:
        p.unlink()


def shape(data):
    return hashlib.sha256(
        bytes(
            data[(y * 1280 + x) * 3] > 180
            for y in range(380, 480)
            for x in range(490, 790)
        )
    ).hexdigest()


def key(slot, *keys):
    qmp(
        slot,
        "send-key",
        keys=[dict(type="qcode", data=k) for k in keys],
        **{"hold-time": 35},
    )
    time.sleep(0.08)


def type_text(slot, s):
    codes = {
        "!": "shift+1",
        ":": "shift+semicolon",
        "\\": "backslash",
        ".": "dot",
        " ": "spc",
        "-": "minus",
    }
    for ch in s:
        key(
            slot,
            *codes.get(ch, ("shift+" if ch.isupper() else "") + ch.lower()).split("+"),
        )


def login(slot, w, deadline):
    secret = Path(w["secret_file"])
    require(
        secret.resolve() == secret
        and secret.stat().st_uid == 0
        and not secret.stat().st_mode & 0o077,
        "config",
    )
    password = secret.read_text().rstrip("\r\n")
    require(re.fullmatch("[a-zA-Z0-9!.-]{12,100}", password), "config")
    while time.monotonic() < deadline:
        if (slot / "qmp").exists():
            try:
                data = frame(slot)
            except (ConnectionRefusedError, FileNotFoundError):
                raise LabError("guest")
            if (
                data
                and shape(data) == w["login_shape"]
                and (again := frame(slot))
                and shape(again) == w["login_shape"]
            ):
                break
            if (
                data
                and data[100000:200000].count(0) < 50000
                and data[(460 * 1280 + 500) * 3 + 2] > 100
            ):
                key(slot, "backspace")
        time.sleep(0.37)
    else:
        raise LabError("focus")
    type_text(slot, password)
    key(slot, "ret")
    # Wait for the blue Start button at the bottom of the local desktop.
    while time.monotonic() < deadline:
        time.sleep(0.37)
        data = frame(slot)
        if (
            data
            and sum(
                data[i + 2] > 210 and data[i] < 70 and data[i + 1] > 90
                for i in range((760 * 1280 + 380) * 3, (795 * 1280) * 3, 3)
            )
            > 200
        ):
            break
    else:
        raise LabError("focus")
    time.sleep(3)
    key(slot, "meta_l", "r")
    time.sleep(1)
    type_text(slot, "d:\\start.cmd")
    key(slot, "ret")


def install_tools(cache, folder):
    tmp = folder.parent / "unpack"
    call("dpkg-deb", "-x", cache / "7zip.deb", tmp)
    for src, name in [("pwsh.zip", "PS Tools"), ("git.exe", "Git Tools")]:
        call(tmp / "usr/lib/7zip/7z", "x", "-o" + str(folder / name), cache / src)
    require(
        (folder / "PS Tools/pwsh.exe").is_file()
        and (folder / "Git Tools/bin/bash.exe").is_file(),
        "artifact",
    )


def make_iso(run, case, account, meta, c):
    folder = run.path / "data"
    folder.mkdir()
    if case != "prepare":
        from artifacts import NAMES, validate

        files = {name: HERE / "payload" / name for name in NAMES}
        validate(files, meta)
        for name, path in files.items():
            shutil.copyfile(path, folder / name)
    if case in ("ssh", "rdp"):
        from provision.linux import start

        start(run, c, folder)
    cache = tools(run.root)
    if case not in ("rdp", "benchmark", "steady", "rotate"):
        install_tools(cache, folder)
    if case == "desktop":
        from provision.tui import stage

        stage(cache, folder)
    for src in HERE.glob("drivers/*.ps1"):
        (folder / src.name).write_text(src.read_text(), encoding="utf-8-sig")
    (folder / "start.cmd").write_bytes(
        b"@powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:\\run.ps1\r\n"
    )
    (folder / "case").write_text(case)
    from probes import IDLE_PROBES, RECLAIM, TIMING

    if c.get("probe") in IDLE_PROBES:
        (folder / "idle").write_text(c["probe"])

    if c.get("probe") in RECLAIM:
        (folder / "reclaim").write_text(c["probe"])

    if case == "benchmark" and c.get("probe") in TIMING:
        (folder / "timing").write_text(c["probe"])
    if c.get("probe") == "menu-cycles":
        (folder / "menus").write_text("cycles")
    if c.get("probe") in (
        "background",
        "footprint",
        "startup",
        "menus",
        "cost",
        "rebuild",
    ):
        (folder / c["probe"]).touch()
    if c.get("quick"):
        (folder / "quick").touch()
    (folder / "nonce").write_text(run.run)
    (folder / "account").write_text(account)
    iso = run.path / "data.iso"
    call("genisoimage", "-quiet", "-J", "-joliet-long", "-R", "-o", iso, folder)
    os.chown(iso, -1, pwd.getpwnam("libvirt-qemu").pw_gid)
    iso.chmod(0o640)
    return iso


def wait_guest(run, slot, deadline):
    disconnected = False
    while time.monotonic() < deadline:
        if (slot / "status").exists():
            with os.fdopen(
                os.open(slot / "status", os.O_RDONLY | os.O_NOFOLLOW), "rb"
            ) as f:
                lines = f.read(65537)
            require(len(lines) <= 65536, "guest")
            if not disconnected and b"\ndisconnect\n" in lines:
                qmp(slot, "set_link", name="lab", up=False)
                disconnected = True
            for line in lines.split(b"\n")[:-1]:
                if line.startswith(run.run.encode() + b" "):
                    require(b"ready\n" in lines, "incomplete")
                    return LabError(line[33:].strip().decode("ascii")).reason
        require(run.active(slot.name) > 0, "incomplete")
        time.sleep(2)
    raise LabError("timeout")


def execute(req, run):
    c, case = req["config"], req["case"]
    deadline = time.monotonic() + c["timeout"]
    check_base(c, case in ("prepare", "ssh", "rdp"))
    if case == "prepare":
        tools(run.root, True)
        media(c["windows"], run.root)
        from provision.viewer import prepare

        prepare(run.root / "cache")
    iso = make_iso(run, case, c["windows"]["account"], req["metadata"], c)
    slot = boot(
        run,
        c["windows"],
        iso,
        network="linux" if case in ("ssh", "rdp") else None,
        rdp=case == "rdp",
    )
    try:
        require(run.active(slot.name) > 0, "guest")
    except OSError:
        raise LabError("guest")
    login(slot, c["windows"], min(deadline, time.monotonic() + 150))
    if case == "rdp":
        from provision.rdp import test

        return test(run, c["windows"], slot, deadline)
    return wait_guest(run, slot, deadline)
