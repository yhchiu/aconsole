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
                (Path(d) / "go0").unlink()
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

    def test_interruptions_release_in_order(self):
        from unittest.mock import patch

        import worker
        from lifecycle import Run, identity, lock
        from provision.rdp import test as exercise

        for fault in ("disconnect", "reconnect", "collect"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as d:
                root = Path(d)
                outside = root / "base"
                outside.touch()
                stopped = []

                def workload(req, run):
                    for role in ("linux", "viewer", "windows", "client"):
                        path = run.path / role
                        path.mkdir()
                        run.state["slots"][role] = dict(identity=identity(path))
                    (run.path / "key").touch()
                    viewer = run.path / "viewer"
                    if fault != "disconnect":
                        (viewer / "left0").touch()
                    server = run.path / "windows"
                    client = run.path / "client"
                    (client / "status").write_text("left1\n")
                    (server / "status").write_text(
                        "cert " + "F" * 64 + "\nphase0\nphase1\nphase2\n"
                    )

                    def now():
                        return 1000 if run.state["phase"] == fault else 1

                    with (
                        patch("provision.rdp.launch", return_value=viewer),
                        patch("provision.rdp.client", return_value=client),
                        patch("provision.rdp.time.monotonic", side_effect=now),
                    ):
                        exercise(run, {}, server, 200)
                    self.fail("timeout missing")

                req = dict(case="rdp", config=dict(root=d), run="e" * 32)
                with (
                    patch("worker.lock", return_value=lock(root / "guard")),
                    patch("worker.check"),
                    patch("worker.workload", side_effect=workload),
                    patch.object(Run, "stop", side_effect=stopped.append),
                ):
                    row = worker.dispatch(req)
                self.assertEqual((row["reason"], row["cleanup"]), ("timeout", "done"))
                from report import public, render

                self.assertEqual(public(row)["stage"], fault)
                self.assertIn(fault, render([public(row)]))
                self.assertNotIn("stage", public(dict(row, stage="sensitive")))
                self.assertEqual(stopped, ["viewer", "client", "windows", "linux"])
                self.assertEqual(set(root.iterdir()), {outside, root / "guard"})
                Run(d, req["run"]).cleanup()
