import tempfile
import unittest
from pathlib import Path

from common import LabError, result
from provision.rdp import events, test


class Rdp(unittest.TestCase):
    def test_session_process_and_redirection(self):
        from unittest.mock import Mock, patch

        run = Mock(run="a" * 32)
        with (
            tempfile.TemporaryDirectory() as d,
            patch("provision.rdp.launch", return_value=Path(d)),
        ):
            for reason, spec in [
                ("session", "無法判定"),
                ("process", "失敗"),
                ("clipboard", "失敗"),
            ]:
                (Path(d) / "status").write_text(
                    "cert " + "F" * 64 + "\n" + run.run + " " + reason + "\n"
                )
                with self.assertRaisesRegex(LabError, reason) as failure:
                    test(run, {}, Path(d), float("inf"))
                self.assertEqual(result("rdp", failure.exception.reason)["spec"], spec)

    def test_bounded_serial(self):
        with tempfile.TemporaryDirectory() as d:
            slot = Path(d)
            self.assertEqual(events(slot), [])
            (slot / "status").write_bytes(b"\xff\nphase0\nphase1")
            self.assertIn("phase0", events(slot))
            self.assertNotIn("phase1", events(slot))
            (slot / "status").write_bytes(b"A" * 65537)
            with self.assertRaises(LabError):
                events(slot)

    def test_distinct_desktops_and_order(self):
        from provision.rdp import confirm

        events = [
            "connected0",
            "size 118 32",
            "phase0",
            "connected1",
            "size 84 23",
            "phase1",
            "connected2",
            "size 105 28",
            "phase2",
        ]
        self.assertEqual(confirm(events), "ok")
        for bad in [events[:-1], events[::-1], events[:4] + [events[1]] + events[5:]]:
            with self.assertRaisesRegex(LabError, "incomplete"):
                confirm(bad)
