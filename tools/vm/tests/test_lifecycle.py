import tempfile
import unittest
from pathlib import Path

from common import LabError
from lifecycle import Run, lock


class Lifecycle(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.r = Run(self.root, "f" * 32)

    def test_repeat(self):
        sibling = self.root / "neighbor"
        sibling.mkdir()
        self.r.begin()
        (self.r.path / "link").symlink_to(sibling)
        with self.assertRaises(LabError):
            Run(self.root, "b" * 32).begin()
        for _ in range(2):
            Run(self.root, "f" * 32).cleanup()
        self.assertTrue(sibling.is_dir())

    def test_substitution(self):
        self.r.begin()
        self.r.path.rename(self.root / "saved")
        self.r.path.symlink_to(self.root / "saved")
        with self.assertRaises(LabError):
            self.r.cleanup()

    def test_foreign_unit(self):
        self.r.state["slots"]["windows"] = {"service": "other"}
        with self.assertRaises(LabError):
            self.r.active("windows")

    def test_lock(self):
        with lock(self.root / "lock"):
            with self.assertRaisesRegex(LabError, "busy"), lock(self.root / "lock"):
                pass

    def test_no_manifest(self):
        self.r.path.mkdir()
        with self.assertRaises(LabError):
            self.r.cleanup()

    def test_cleanup_is_independent(self):
        from unittest.mock import patch

        import worker

        req = dict(case="smoke", run="e" * 32, config={"root": str(self.root)})
        with (
            patch("worker.lock", return_value=lock(self.root / "guard")),
            patch("worker.check"),
            patch("worker.workload", side_effect=LabError("failed")),
            patch.object(Run, "cleanup", side_effect=OSError),
        ):
            row = worker.dispatch(req)
        self.assertEqual((row["reason"], row["cleanup"]), ("failed", "failed"))
