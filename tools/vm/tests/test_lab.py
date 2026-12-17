import subprocess
import unittest
from unittest.mock import patch

import lab
import worker
from common import LabError, exit_code, resources, result


class Controller(unittest.TestCase):
    def test_dry(self):
        with (
            patch("subprocess.run") as ssh,
            patch("lab.save") as save,
            patch("builtins.print") as out,
        ):
            self.assertEqual(lab.main(["test", "all", "--dry-run"]), 0)
            self.assertEqual(out.call_count, 6)
            ssh.assert_not_called()
            save.assert_not_called()

    def test_invalid(self):
        for cmd in (
            "test soak",
            "test benchmark --probe background",
            "test benchmark --platform windows --probe background --quick",
            "test desktop --platform windows --probe background",
            "cleanup --run ../",
            "test all --duration 72h",
            "prepare smoke",
        ):
            with self.assertRaises(SystemExit), patch("sys.stderr"):
                lab.arguments((cmd + " --dry-run").split())

    def test_host(self):
        with self.assertRaisesRegex(LabError, "resources"):
            worker.capacity(resources("rdp"), 9999, 99999)
        with (
            patch("os.access", return_value=True),
            patch("shutil.which", return_value="bin"),
            patch("subprocess.check_output", return_value="QEMU emulator version 6.1"),
        ):
            with self.assertRaisesRegex(LabError, "version"):
                worker.check({"minimum_qemu": 8}, "smoke")

    def test_ssh(self):
        for failure, reason in (
            (subprocess.TimeoutExpired("test", 1), "timeout"),
            (OSError(), "ssh"),
        ):
            with patch("subprocess.run", side_effect=failure):
                with self.assertRaisesRegex(LabError, reason):
                    lab.remote(lab.load(None, True), "prepare", "a" * 32)

    def test_exit(self):
        for i, r in enumerate(
            (
                result("test"),
                result("test", "failed"),
                result("test", "ssh"),
                result("test", "failed", "failed"),
            )
        ):
            self.assertEqual(exit_code([r]), i)
