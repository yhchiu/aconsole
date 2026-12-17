from unittest import TestCase

from common import LabError, result
from probes import BACKGROUND, background, readiness
from report import public


class Background(TestCase):
    def test_each_producer_must_span_the_sample(self):
        good = [5000, 55, 48, 4, 18, 22]
        self.assertEqual(readiness(2, 20, [good, good]), "ready")
        self.assertEqual(readiness(2, 20, [good]), "late")
        for field, value, status in (
            (0, 5001, "late"),
            (1, 501, "stopped"),
            (2, 501, "stopped"),
            (3, 2, "stopped"),
            (4, 17, "rate"),
            (5, 23, "rate"),
        ):
            bad = good.copy()
            bad[field] = value
            self.assertEqual(readiness(2, 20, [good, bad]), status)

    def test_incomplete_or_unordered_matrix(self):
        lines = []
        for name, (pages, hz) in BACKGROUND.items():
            if hz and name != "immediate":
                for i in range(1, pages + 1):
                    lines.append(f"rate {i} 1000 120 20 4 {hz} {hz}")
            lines.append(f"probe {name} 9000 8000")
        matrix = background(lines)
        row = dict(result("benchmark", "samples", "done"), background=matrix)
        self.assertEqual(public(row)["spec"], "無法判定")
        for bad in (
            lines[:-1],
            lines[::-1],
            lines + lines,
            lines + ["rate 2 0 0 0 0 0 0"],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                background(bad)
        for wrong in (dict(row, metrics=[]), dict(row, reason="ok")):
            with self.assertRaisesRegex(LabError, "samples"):
                public(wrong)


class Timing(TestCase):
    def test_only_complete_correlated_samples(self):
        from probes import GROUPS, timing

        # The 10 stage timestamps are offsets from one key, not percentiles.
        parts = [950, 20000, *range(10), 32, 42, 1, 15, 80, 0, 10000, *range(11)]
        lines = ["timing " + name + " " + " ".join(map(str, parts)) for name in GROUPS]
        rows = timing(lines)
        row = dict(result("benchmark", "samples", "done"), probe="timing", timing=rows)
        self.assertEqual(public(row)["timing"][0][1:], parts)
        for bad in (
            lines[:-1],
            lines + lines,
            lines[::-1],
            [lines[0].replace("20000", "4"), *lines[1:]],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                timing(bad)
        with self.assertRaisesRegex(LabError, "samples"):
            public(dict(row, probe="other"))


class Footprint(TestCase):
    def test_complete_ordered_and_checked_snapshots_only(self):
        from probes import FOOTPRINT, POINTS, footprint
        from provision.measure import decode
        from report import render

        lines = ["env Dx12 Cpu 1600 1200 26100"]
        for mode, (width, height) in FOOTPRINT.items():
            for stage, devices, sessions, frame in POINTS:
                size = width * height * 4 if frame else 0
                lines.append(
                    f"footprint {mode} {stage} {size} 0 {devices} {sessions} 10 12 4 0 1 9 8 20 3"
                )
        row = public(decode(lines, "benchmark", "windows", False, True, "footprint"))
        self.assertEqual(row["spec"], "無法判定")
        self.assertIn("私有駐留", render([row]))
        for bad in (
            lines[:-1],
            lines[::-1],
            lines + lines,
            [s.replace("base", "other") for s in lines],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                footprint(bad)
        for column in (2, 4, 5, 8, 12):
            other = footprint(lines)
            other[0][column] = 1 if column < 6 else 0
            with self.assertRaisesRegex(LabError, "samples"):
                public(dict(row, footprint=other))
        with self.assertRaisesRegex(LabError, "samples"):
            public(dict(row, metrics=[]))


class Startup(TestCase):
    def test_missing_renderer_is_distinct_from_success(self):
        from probes import STARTUP, startup
        from provision.measure import decode

        lines = ["env Dx12 Cpu 1600 1200 26100"]
        for mode in STARTUP:
            backend = {"pixels": "Dx12", "gl": "Gl"}.get(mode, "Gdi")
            lines.append(
                "startup vulkan unavailable 0 0 0 0 0"
                if mode == "vulkan"
                else f"startup {mode} {backend} 30 10 12 15 12"
            )
        row = public(decode(lines, "benchmark", "windows", False, True, "startup"))
        self.assertEqual(row["spec"], "無法判定")
        for bad in (
            lines[:-1],
            lines[::-1],
            [s.replace("Gdi", "Dx12") for s in lines],
            [s.replace("unavailable 0", "unavailable 1") for s in lines],
            [s.replace("Dx12 30 10 12 15 12", "unavailable 0 0 0 0 0") for s in lines],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                startup(bad)
