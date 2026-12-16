import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from provision.guest import wait_guest
from provision.linux import seed


class LinuxGuest(unittest.TestCase):
    def test_key_separation(self):
        with (
            tempfile.TemporaryDirectory() as d,
            patch("provision.linux.call") as call,
            patch("provision.linux.keypair") as keys,
            patch("os.chown"),
        ):
            root = Path(d)
            (root / "seed.iso").touch()
            folder = root / "cd"
            folder.mkdir()
            for name in ("server", "client"):
                (root / name).write_text("synthetic " + name)
            keys.side_effect = [
                (root / "server", "server public"),
                (root / "client", "client public"),
            ]
            seed(root, folder, "a" * 32)
            cfg = json.loads((root / "user-data").read_text().split("\n", 1)[1])
            self.assertFalse(cfg["ssh_pwauth"])
            self.assertEqual(cfg["users"][0]["ssh_authorized_keys"], ["client public"])
            self.assertNotIn("synthetic client", str(cfg))
            self.assertEqual(
                (folder / "known_hosts").read_text(), "[192.0.2.2]:2222 server public\n"
            )
            self.assertEqual((folder / "clientkey").read_text(), "synthetic client")
            call.assert_called_once()

    def test_cut_only_guest_interface(self):
        with tempfile.TemporaryDirectory() as d, patch("provision.guest.qmp") as qmp:
            slot = Path(d)
            run = Mock(run="a" * 32)
            (slot / "status").write_text("ready\ndisconnect\n" + run.run + " ok\n")
            self.assertEqual(wait_guest(run, slot, float("inf")), "ok")
            qmp.assert_called_once_with(slot, "set_link", name="lab", up=False)
