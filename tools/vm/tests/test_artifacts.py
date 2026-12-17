import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from artifacts import NAMES, TARGET, validate
from common import LabError
from provision.guest import wait_guest
from provision.media import digest


class Payload(unittest.TestCase):
    def test_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            paths = {k: Path(d) / k for k in NAMES}
            for p in paths.values():
                p.write_bytes(b"MZ" + bytes(58) + b"\x40\0\0\0PE\0\0\x64\x86")
            meta = dict(
                target=TARGET,
                revision="a" * 40,
                sha256={k: digest(p) for k, p in paths.items()},
            )
            validate(paths, meta)
            with self.assertRaises(LabError):
                validate({k: p for k, p in paths.items() if k != "aconsole.toml"}, meta)
            exe = paths["conpty.exe"]
            exe.write_bytes(b"wrong")
            with self.assertRaises(LabError):
                validate(paths, meta)
            meta["sha256"]["conpty.exe"] = digest(exe)
            with self.assertRaises(LabError):
                validate(paths, meta)

    def test_boot_or_no_report(self):
        run = Mock(run="a" * 32)
        run.active.return_value = 0
        with (
            tempfile.TemporaryDirectory() as d,
            patch("time.monotonic", return_value=10),
        ):
            slot = Path(d)
            with self.assertRaisesRegex(LabError, "incomplete"):
                wait_guest(run, slot, 11)
            run.active.return_value = 12
            with self.assertRaisesRegex(LabError, "timeout"):
                wait_guest(run, slot, 10)
            log = slot / "status"
            log.write_text("b" * 32 + " ok\n" + run.run + " ok")
            run.active.return_value = 0
            with self.assertRaisesRegex(LabError, "incomplete"):
                wait_guest(run, slot, 11)
            log.write_text("ready\n" + run.run + " ok\n")
            self.assertEqual(wait_guest(run, slot, 11), "ok")

    def test_desktop_progress(self):
        from common import DESKTOP, result
        from report import public
        from worker import desktop_result

        for lines in (DESKTOP[:-1], DESKTOP[:10] + DESKTOP[11:], DESKTOP[::-1]):
            row = desktop_result(result("desktop"), lines)
            self.assertEqual(row["reason"], "incomplete")
        good = desktop_result(result("desktop"), [*DESKTOP, "private text"])
        self.assertEqual(public(good)["stage"], "tui2")
        self.assertEqual(good["spec"], "通過")
        bad = desktop_result(
            result("desktop", "artifact"), ["ready", "tools", "private text"]
        )
        self.assertEqual(public(bad)["stage"], "tools")
        self.assertEqual(bad["reason"], "artifact")
        self.assertNotIn("stage", public(dict(bad, stage="private text")))
