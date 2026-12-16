"""Validate each HTTPS hop before making a request, including cache hits by hash."""

import hashlib
import os
import tempfile
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, build_opener

from common import DIGEST, LabError, require

MS = {
    "go.microsoft.com",
    "download.microsoft.com",
    "software-download.microsoft.com",
    "software.download.prss.microsoft.com",
}
GH = {"github.com", "release-assets.githubusercontent.com"}
LTSC_TW = "f4769b71e7caa991d21baf841277b065b310c8c5e9374f650c446400492abca4"
TOOLS = {
    "nvim.zip": (
        "https://github.com/neovim/neovim/releases/download/v0.13.0/nvim-win64.zip",
        "9d740f043722c2c400d36d8ca3fd2e56b8b4438c2dc52e4070111a91194537b8",
        GH,
    ),
    "codex.tar.gz": (
        "https://github.com/openai/codex/releases/download/rust-v0.178.0/codex-x86_64-pc-windows-msvc.exe.tar.gz",
        "52cc3086f23ad3e4fa07caf1cd7a2611f1909989c98aa2a98196e8d7c88d7b66",
        GH,
    ),
    "vc.exe": (
        "https://aka.ms/vs/17/release/vc_redist.x64.exe",
        "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b",
        {"aka.ms", "download.visualstudio.microsoft.com"},
    ),
    "pwsh.zip": (
        "https://github.com/PowerShell/PowerShell/releases/download/v7.7.1/PowerShell-7.7.1-win-x64.zip",
        "8f4c3878c8da9a5a599c23294fd585ab3c4269a4ec140cf18b7904cdca132a48",
        GH,
    ),
    "git.exe": (
        "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/PortableGit-2.56.1.2-64-bit.7z.exe",
        "61c3b2828a05e801c8b0f70abfd6df3d8af8c25dfd117d96aadb28f6f326f391",
        GH,
    ),
    "7zip.deb": (
        "https://deb.debian.org/debian/pool/main/7/7zip/7zip_25.01+dfsg-1~deb13u2_amd64.deb",
        "b2cb210bee3be6a10230b38b8645d71846d19364b157f44fd08e1a54cae1652f",
        {"deb.debian.org"},
    ),
}


def digest(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def verify(path, sha, reason="source"):
    require(
        DIGEST.fullmatch(sha)
        and path.is_file()
        and not path.is_symlink()
        and digest(path) == sha,
        reason,
    )
    return path


class Redirect(HTTPRedirectHandler):
    def __init__(self, hosts):
        self.hosts = hosts

    def check(self, url):
        u = urlsplit(url)
        require(u.scheme == "https" and u.netloc.lower() in self.hosts, "source")

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        self.check(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(dest, url, sha, hosts=MS):
    policy = Redirect(hosts)
    policy.check(url)
    if dest.exists():
        return verify(dest, sha)
    with tempfile.TemporaryDirectory(dir=dest.parent) as d:
        part = Path(d) / "part"
        try:
            with (
                build_opener(policy).open(url, timeout=45) as src,
                part.open("xb") as out,
            ):
                policy.check(src.geturl())
                while chunk := src.read(1 << 20):
                    out.write(chunk)
                    require(out.tell() <= 8 << 30, "source")
        except Exception:
            raise LabError("source") from None
        os.replace(verify(part, sha), dest)
    return dest


def tools(root, download=False):
    cache = root / "cache"
    if download:
        cache.mkdir(exist_ok=True, mode=0o700)
    require(
        cache.resolve() == cache
        and cache.is_dir()
        and cache.stat().st_uid == os.geteuid()
        and not cache.stat().st_mode & 0o022,
        "source",
    )
    for name, (url, sha, hosts) in TOOLS.items():
        if download:
            fetch(cache / name, url, sha, hosts)
        else:
            verify(cache / name, sha)
    return cache
