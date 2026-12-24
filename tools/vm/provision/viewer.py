"""Resolve a private FreeRDP distribution from signed Debian APT metadata."""

import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import unquote, urlsplit

from common import require
from lifecycle import call

from provision.media import fetch


def dependencies():
    packages = ["freerdp3-x11", "xvfb", "xclip", "xdotool", "x11-xkb-utils"]
    plan = call(
        "apt-get", "--print-uris", "-y", "--no-install-recommends", "install", *packages
    ).decode()
    uris = [line.split("'")[1] for line in plan.splitlines() if line.startswith("'")]
    wanted = {unquote(urlsplit(url).path).split("/pool/")[1]: url for url in uris}
    names = [p.split("/")[-1].split("_")[0] for p in wanted]
    if not names:
        return []
    records = call("apt-cache", "show", *names).decode().split("\n\n")
    result = []
    for record in records:
        info = dict(
            line.split(": ", 1)
            for line in record.splitlines()
            if ": " in line and not line.startswith(" ")
        )
        key = info.get("Filename", "").removeprefix("pool/")
        if key in wanted:
            url = urlsplit(wanted.pop(key))
            base = (
                "debian-security"
                if url.path.startswith("/debian-security/")
                else "debian"
            )
            result.append(
                ("https://deb.debian.org/" + base + "/pool/" + key, info["SHA256"])
            )
    require(not wanted, "source")
    return result


def prepare(cache):
    directory = cache / "viewer"
    directory.mkdir(exist_ok=True)

    def download(pair):
        url, sha = pair
        return fetch(directory / (sha + ".deb"), url, sha, {"deb.debian.org"})

    with ThreadPoolExecutor(4) as pool:
        return list(pool.map(download, dependencies()))


def launch(run, w, benchmark=False, pointer=True, between=False):
    import shutil

    from provision.media import verify

    slot = run.slot("viewer")
    for url, sha in dependencies():
        path = verify(run.root / "cache/viewer" / (sha + ".deb"), sha)
        call("dpkg-deb", "-x", path, slot / "deps")
    binary = slot / "deps/usr/bin"
    binary.mkdir(exist_ok=True, parents=True)
    for name in (
        "python3",
        "sh",
        "cat",
        "xkbcomp",
        "xdotool",
        "Xvfb",
        "xclip",
        "xfreerdp3",
    ):
        if not (binary / name).exists():
            require(shutil.which(name), "tools")
            shutil.copyfile(shutil.which(name), binary / name)
        (binary / name).chmod(0o755)
    for d in slot.rglob("*"):
        if d.is_dir() and not d.is_symlink():
            d.chmod(0o755)
    script = slot / "watch.py"
    shutil.copyfile(Path(__file__).parents[1] / "drivers/watch.py", script)
    script.chmod(0o644)
    password = slot / "login"
    shutil.copyfile(w["secret_file"], password)
    os.chown(password, slot.stat().st_uid, slot.stat().st_gid)
    password.chmod(0o600)
    run.launch(
        "viewer",
        [
            "/usr/bin/python3",
            "-I",
            "watch.py",
            w["account"],
            run.run,
            "measure" if benchmark else "test",
            "between" if between else "move" if pointer else "still",
        ],
        "windows" if benchmark else "linux",
    )
    return slot
