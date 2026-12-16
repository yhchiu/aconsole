"""A per-run cloud-init seed and SSH endpoint inside the private network namespace."""

import base64
import json
import os
import shutil
from pathlib import Path

from common import RAM, require
from lifecycle import call

from provision.guest import overlay


def keypair(root, name):
    path = root / name
    call("ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "qa", "-f", path)
    return path, path.with_suffix(".pub").read_text().strip()


def seed(root, folder, run_id):
    host, pub = keypair(root, "server")
    client, authorized = keypair(root, "clientkey")
    shutil.copyfile(client, folder / "clientkey")
    (folder / "known_hosts").write_text("[192.0.2.2]:2222 " + pub + "\n")
    cfg = dict(
        users=[
            dict(
                name="tester",
                shell="/bin/bash",
                lock_passwd=True,
                ssh_authorized_keys=[authorized],
            )
        ],
        ssh_pwauth=False,
        disable_root=True,
        ssh_keys=dict(ed25519_private=host.read_text(), ed25519_public=pub),
        write_files=[
            dict(
                path="/usr/local/bin/lab",
                permissions="0755",
                encoding="b64",
                content=base64.b64encode(
                    Path(__file__).with_name("remote.sh").read_bytes()
                ).decode(),
            )
        ],
        runcmd=[["sh", "-c", "echo LABREADY >/dev/ttyS0"]],
    )
    (root / "user-data").write_text("#cloud-config\n" + json.dumps(cfg))
    (root / "meta-data").write_text("instance-id: " + run_id + "\nlocal-hostname: qa\n")
    call("cloud-localds", root / "seed.iso", root / "user-data", root / "meta-data")
    os.chown(root / "seed.iso", -1, root.stat().st_gid)
    (root / "seed.iso").chmod(0o640)


def start(run, c, folder):
    slot = overlay(run, "linux", c["linux"]["disk"])
    call("qemu-img", "resize", "-q", slot / "disk", "10G")
    seed(run.path, folder, run.run)
    run.launch(
        "linux",
        f"""qemu-system-x86_64 -accel kvm -cpu host -smp 2 -m {RAM["linux"]} -display none -qmp unix:qmp,server=on,wait=off -serial file:status
        -drive file=disk,if=virtio,format=qcow2 -drive file=../seed.iso,media=cdrom,format=raw,readonly=on
        -netdev user,id=lab,restrict=on,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=lab""".split(),
    )
    require(run.active("linux") > 0, "guest")
