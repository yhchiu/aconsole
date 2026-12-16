"""Stage verified standalone TUI tools and their local VC runtime."""

import re
import shutil
import struct

from common import require
from lifecycle import call


def stage(cache, folder):
    root = folder.parent
    exe = root / "unpack/usr/lib/7zip/7z"
    call(exe, "x", "-o" + str(folder), cache / "nvim.zip")
    name = "codex-x86_64-pc-windows-msvc.exe"
    call("tar", "xzf", cache / "codex.tar.gz", "-C", folder, name)
    (folder / name).rename(folder / "codex.exe")
    # The pinned redistributable contains two CABs. The second carries the x64 payload.
    data = (cache / "vc.exe").read_bytes()
    matches = list(re.finditer(rb"MSCF\0\0\0\0", data))
    require(len(matches) == 2, "artifact")
    i = matches[1].start()
    size = struct.unpack_from("<I", data, i + 8)[0]
    require(1000000 < size <= len(data) - i, "artifact")
    cab = root / "vc.cab"
    cab.write_bytes(data[i : i + size])
    call(exe, "x", "-o" + str(root / "vc"), cab)
    call(exe, "x", "-o" + str(root / "dll"), root / "vc/a12")
    for dll in (root / "dll").iterdir():
        if re.fullmatch(r"(msvcp|vcruntime)140\w*\.dll_amd64", dll.name, re.I):
            shutil.copyfile(dll, folder / dll.name.removesuffix("_amd64"))
    require(
        (folder / "nvim-win64/bin/nvim.exe").is_file()
        and any(folder.glob("msvcp140*.dll")),
        "artifact",
    )
