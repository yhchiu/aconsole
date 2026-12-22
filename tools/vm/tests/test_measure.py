from pathlib import Path
from unittest import TestCase
from unittest.mock import patch

from artifacts import LINUX
from common import LabError
from lab import arguments, matrix
from provision.measure import check_load, decode, exclusive
from report import public, render


class Measure(TestCase):
    def test_single_desktop_keeps_only_complete_isolated_measurements(self):
        for platform, extra in (("linux", "swap"), ("windows", "working_set")):
            adapter = "X11" if platform == "linux" else "Gdi"
            lines = [
                f"env {adapter} Cpu 1600 1200 2404",
                "stat private 300 70",
                "stat cpu 300 0.5",
                f"stat {extra} 300 4",
                "stat echo 1000 12.3",
            ]
            editor = "editor 10 30 68 69 110 178 180"
            for probe in ("settings", "settings-bar", "idle", "idle-bar"):
                arguments(
                    [
                        "test",
                        "benchmark",
                        "--platform",
                        platform,
                        "--probe",
                        probe,
                        "--dry-run",
                    ]
                )
                records = lines + ([editor] if probe.startswith("settings") else [])
                row = decode(records, "benchmark", platform, False, True, probe)
                out = public(row)
                self.assertEqual(out["reason"], "samples")
                self.assertEqual(out["idle"]["metrics"][1]["spec"], "失敗")
                self.assertNotIn("metrics", out)
                self.assertIn(probe, render([out]))
                for quick, isolated in ((True, True), (False, False)):
                    with self.assertRaises(LabError):
                        decode(records, "benchmark", platform, quick, isolated, probe)
            for bad in (
                lines,
                lines[:-1] + [editor],
                lines + [editor, editor],
                lines + [editor.replace("30", "29")],
                lines + [editor.replace("180", "170")],
                lines + [editor.replace("178", "nan")],
                lines[:-1] + ["stat echo 999 15", editor],
            ):
                with self.assertRaises(LabError):
                    decode(bad, "benchmark", platform, False, True, "settings")

    def test_kiosk_preserves_120_columns_and_40_rows_on_both_revisions(self):
        from linux_desktop import kiosk_size

        self.assertEqual(kiosk_size(False, False), (1340, 1088))
        self.assertEqual(kiosk_size(True, False), (1340, 1122))
        self.assertEqual(kiosk_size(False, True), (1460, 1006))
        self.assertEqual(kiosk_size(True, True), (1460, 1038))

    def test_benchmark_geometry_is_independent_of_user_defaults(self):
        import sys
        import tomllib

        drivers = Path(__file__).resolve().parents[1] / "drivers"
        with patch.object(sys, "path", [str(drivers), *sys.path]):
            from drivers.linux import SOAK_CONFIG, benchmark_config

        windows = (drivers / "benchmark.ps1").read_text().split('$config=@"', 1)[1]
        windows = "[window]" + windows.split("[window]", 1)[1].split('"@', 1)[0]
        soak = (drivers / "soak.ps1").read_text().split("[window]", 1)[1].split("'@)", 1)[0]
        for config in (benchmark_config(), windows, SOAK_CONFIG, "[window]" + soak):
            table = tomllib.loads(config)
            self.assertEqual(table["font"]["size"], 14.0)
            self.assertIs(table["cursor"]["blink"], False)
            self.assertEqual(table["window"]["initial_columns"], 120)
            self.assertEqual(table["window"]["initial_rows"], 40)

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

    def test_viewer_motion_is_outside_the_terminal(self):
        from drivers.watch import measure_session
        from subprocess import TimeoutExpired
        from unittest.mock import Mock, call

        viewer = Mock()
        viewer.wait.side_effect = [
            TimeoutExpired("test", 10),
            TimeoutExpired("test", 60),
            17,
        ]
        with patch("subprocess.run") as move, patch.object(Path, "write_text") as write:
            measure_session(viewer)
            self.assertEqual(
                viewer.wait.call_args_list,
                [call(timeout=10), call(timeout=60), call(timeout=60)],
            )
            self.assertEqual(
                [c.args[0] for c in move.call_args_list],
                [["xdotool", "mousemove", x, "900"] for x in ("1580", "1581")],
            )
            write.assert_called_once_with("17")

    def test_menu_viewer_never_moves_the_guest_pointer(self):
        from drivers.watch import measure_session
        from unittest.mock import Mock

        viewer = Mock()
        viewer.wait.return_value = 0
        with patch("subprocess.run") as move, patch.object(Path, "write_text") as write:
            measure_session(viewer, pointer=False)
            move.assert_not_called()
            write.assert_called_once_with("0")

    def test_viewer_exit(self):
        row = {"case": "benchmark", "reason": "incomplete", "viewer_exit": 32}
        self.assertIn("結束碼 32", render([public(row)]))
        with self.assertRaisesRegex(LabError, "samples"):
            public(dict(row, viewer_exit="sensitive"))
        self.assertNotIn("viewer_status", public(dict(row, viewer_status="arbitrary")))
        self.assertIn("idle", render([public(dict(row, viewer_status="idle"))]))
        self.assertNotIn("foreground", public(dict(row, foreground="untrusted")))
        self.assertEqual(public(dict(row, foreground="exited"))["foreground"], "exited")

    def test_viewer_reports_only_disconnect_category(self):
        from drivers.watch import disconnect
        from io import BytesIO

        for message, category in [
            (b"text ERRINFO_IDLE_TIMEOUT extra\nBIO_read", "idle"),
            (b"extended ERRINFO_RPC_INITIATED_DISCONNECT suffix", "server"),
            (b"unclassified\n" * 4000, "unknown"),
        ]:
            with patch.object(Path, "write_text") as write:
                disconnect(BytesIO(message))
                write.assert_called_once_with(category)

    def test_failed_step(self):
        row = {
            "case": "benchmark",
            "reason": "timeout",
            "stage": "menu",
            "failure": ["after_menu", 532, 56],
        }
        self.assertIn("532", render([public(row)]))
        for bad in (["unknown", 2, 3], ["menu", 1001, 3], ["tabs", 2, "other"]):
            with self.assertRaisesRegex(LabError, "samples"):
                public(dict(row, failure=bad))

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
            *(f"cycle {i} 120 21 18" for i in range(11)),
        ]
        row = decode(lines, "benchmark", "linux", False, True)
        self.assertEqual(row["spec"], "失敗")
        row["build"] = dict(
            target=LINUX, revision="a" * 40, sha256={"aconsole": "b" * 64}
        )
        self.assertIn("b" * 64, render([public(row)]))
        self.assertEqual(public(dict(row, reason="ok"))["spec"], "失敗")
        batches = row["batches"]
        self.assertEqual(len(public(row)["batches"]), 11)
        for bad in (
            batches[:-1],
            batches[::-1],
            batches + batches,
            batches[:10] + [dict(batches[-1], private=131)],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                public(dict(row, batches=bad))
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
