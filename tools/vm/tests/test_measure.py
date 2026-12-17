from pathlib import Path
from unittest import TestCase
from unittest.mock import patch

from artifacts import LINUX
from common import LabError
from lab import arguments, matrix
from provision.measure import check_load, decode, exclusive
from report import public, render


class Measure(TestCase):
    def test_interleave(self):
        args = arguments("test benchmark --dry-run".split())
        self.assertEqual(
            [v for _, v in matrix(args, dict(reference=True))],
            ["repeat", "repeat", "reference", "candidate", "candidate", "reference"],
        )

    def test_conflict(self):
        with (
            patch.object(Path, "glob", return_value=[Path("fake")]),
            patch.object(Path, "read_text", return_value="rustc"),
        ):
            with self.assertRaisesRegex(LabError, "busy"):
                exclusive()

    @patch("os.sysconf", return_value=100)
    def test_external_load(self, _):
        check_load({1: 300}, {1: 330}, 3)
        for end in ({1: 331}, {1: 305, 2: 26}):
            with self.assertRaisesRegex(LabError, "busy"):
                check_load({1: 300}, end, 3)

    def test_cross_check(self):
        checks = [
            dict(
                phase=phase,
                private=50,
                independent=51,
                cpu=0,
                independent_cpu=0,
                unrelated="extra",
            )
            for phase in ("off", "on", "closed")
        ]
        row = dict(case="benchmark", reason="samples", cross=checks)
        self.assertNotIn("extra", str(public(row)))
        self.assertIn("closed", render([public(row)]))
        for bad in (checks[:-1], checks[::-1], checks + checks):
            with self.assertRaisesRegex(LabError, "samples"):
                public(dict(row, cross=bad))

    def test_samples(self):
        lines = [
            "env Vulkan Cpu 1600 1200 2404",
            "stat private 300 128",
            "stat visible_private 300 128",
            "stat cpu 300 .3",
            "stat visible_cpu 300 .3",
            "stat swap 300 0",
            "stat echo 1000 5",
            "stat after_menu 1000 6",
            "stat menu 1000 7",
            "stat background 1000 10",
            "stat tab_delta 60 3",
            "stat cycles 10 0",
        ]
        row = decode(lines, "benchmark", "linux", False, True)
        self.assertEqual(row["spec"], "失敗")
        row["build"] = dict(
            target=LINUX, revision="a" * 40, sha256={"aconsole": "b" * 64}
        )
        self.assertIn("b" * 64, render([public(row)]))
        self.assertEqual(public(dict(row, reason="ok"))["spec"], "失敗")
        with self.assertRaisesRegex(LabError, "samples"):
            public(dict(row, reason="ok", metrics=[]))
        for quick, alone in ((True, True), (False, False)):
            self.assertEqual(
                decode(lines, "benchmark", "linux", quick, alone)["spec"], "無法判定"
            )
        for bad in (lines[:-1], lines + lines[-1:]):
            with self.assertRaisesRegex(LabError, "samples"):
                decode(bad, "benchmark", "linux", False, True)

    def test_reference_binding(self):
        import tempfile

        from artifacts import reference
        from provision.media import digest

        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "app"
            path.write_bytes(b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0")
            bundle = ({"aconsole": None}, dict(target=LINUX, sha256={}))
            config = dict(
                path=str(path), revision="1" * 40, sha256=digest(path), target=LINUX
            )
            files, meta = reference(bundle, config)
            self.assertEqual(files["aconsole"], path)
            self.assertEqual(meta["sha256"]["aconsole"], digest(path))
            for key, value in (
                ("sha256", "f" * 64),
                ("revision", "bad"),
                ("target", "wrong"),
            ):
                with self.assertRaisesRegex(LabError, "artifact"):
                    reference(bundle, {**config, key: value})
