import unittest

from budgets import FIELDS, LIMITS, MIB, validate
from common import LabError
from drivers.series import Series, active_tab, saturated, shape
from provision.measure import decode, progress
from report import public, render


def checkpoints(case, quick):
    pages = 1 if case == "steady" else 10
    for seq in range(1, 2 * pages + (2 if quick else 4)):
        n = min((seq + 1) // 2, pages)
        yield [
            seq,
            n,
            n,
            1000,
            1000,
            MIB,
            n * MIB,
            1234,
            1234,
            32,
            0,
            8,
            64,
            0,
            0,
            12000,
            0,
        ] + [4000, 0] * n


def stream(case="steady", quick=False, growth=False):
    blocks, length, keep = shape(case, quick)
    samples = list(checkpoints(case, quick))
    yield "env Vulkan Cpu 1600 1200 2404"
    for sample in samples[:-1]:
        yield "budget " + " ".join(map(str, sample))
    yield "saturated " + ("10" if case == "rotate" else "1")
    for i in range(1, blocks + 1):
        yield f"block {i * length} {10 + i if growth else 10} 3" + f" {100 + i}" * keep
    yield "budget " + " ".join(map(str, samples[-1]))
    yield f"complete {blocks * length}"


class Soak(unittest.TestCase):
    def test_interruption_stage_does_not_certify_partial_runs(self):
        lines = list(stream("rotate"))
        self.assertEqual(progress(lines[:2], "rotate", False), "warmup")
        end = lines.index("saturated 10") + 1
        self.assertEqual(progress(lines[:end], "rotate", False), "saturated")
        self.assertEqual(
            progress(lines[: end + 5] + lines[end + 6 :], "rotate", False), "block5"
        )
        data = dict(case="rotate", reason="incomplete", stage="block5")
        self.assertEqual(public(data)["stage"], "block5")
        self.assertNotIn("metrics", public(data))
        self.assertNotIn("stage", public(dict(data, stage="private")))

    def test_interrupted_windows_run_reports_only_license_flag(self):
        row = public(dict(case="steady", reason="incomplete", licensed=False))
        self.assertIn("未確認", render([row]))
        self.assertNotIn("licensed", public(dict(row, licensed="private")))

    def test_watermarks_per_tab_and_direction(self):
        for pos in range(20):
            samples = list(checkpoints("rotate", False))
            samples[-1][-pos - 1] = MIB
            self.assertTrue(validate(samples, "rotate", False))
            samples[-1][-pos - 1] += 1
            self.assertFalse(validate(samples, "rotate", False))
        for name, limit in LIMITS.items():
            samples = list(checkpoints("steady", False))
            samples[-1][FIELDS.index(name)] = limit + 1
            self.assertFalse(validate(samples, "steady", False), name)

    def test_budget_failures_and_missing_records(self):
        lines = list(stream())
        for change in ([], [lines[-3], lines[-2]], ["budget 1 private"]):
            with self.assertRaises(LabError):
                decode(lines[:-2] + change + lines[-1:], "steady", "linux", False, True)
        row = decode(lines, "steady", "linux", False, True)
        row["budgets"][0][15] = 8 * MIB + 1
        self.assertEqual(public(row)["spec"], "失敗")
        self.assertIn("copy=8388609", render([public(row)]))
        for pos, value in [(3, 999), (7, 32), (17, 0), (18, False)]:
            samples = list(checkpoints("steady", False))
            samples[-2][pos] = value
            with self.assertRaises(LabError):
                validate(samples, "steady", False)

    def test_saturation(self):
        self.assertTrue(saturated((1039, 100), (1040, 101)))
        for before, after in [
            ((1039, 1), (1039, 101)),
            ((1020, 100), (1039, 101)),
            ((1039, 100), (1039, 100)),
        ]:
            self.assertFalse(saturated(before, after))

    def test_missing_second_or_interruption(self):
        for t in (0, 2, 1.9):
            s = Series("steady", True)
            s.add(0, 100, 10, 4)
            with self.assertRaises(ValueError):
                s.add(t, 100, 10, 4)
            self.assertFalse(s.complete(12))
        s = Series("rotate", True)
        rows = [s.add(i, 100 + i, 10, 4) for i in range(24)]
        self.assertEqual(rows[11], (12, 10, 4, 110, 111))
        self.assertTrue(s.complete(24))
        self.assertFalse(s.complete(26))
        self.assertEqual(
            [active_tab(i, True) for i in range(12)], [*range(1, 11), 0, 0]
        )
        self.assertEqual(active_tab(3599, False), 0)

    def test_reject_restarted_or_partial(self):
        lines = list(stream())
        start = lines.index("saturated 1") + 1
        for bad in (
            lines[: start - 1] + lines[start:],
            lines[:-1],
            lines[:start] + lines[start - 1 :],
            lines[:start] + lines[:start] + lines[start:],
            lines[: start + 2] + ["block 900 1 1 10"] + lines[start + 3 :],
        ):
            with self.assertRaisesRegex(LabError, "samples"):
                decode(bad, "steady", "linux", False, True)

    def test_comparison_windows(self):
        for case, expected in [
            ("steady", (101, 106, "通過")),
            ("rotate", (103.5, 169.5, "失敗")),
        ]:
            row = public(decode(stream(case), case, "linux", False, True))
            m = row["metrics"][0]
            self.assertEqual((m["start"], m["value"], row["spec"]), expected)
            self.assertIn("執行緒", render([row]))
            self.assertEqual(
                public(decode(stream(case, True), case, "linux", True, True))["spec"],
                "無法判定",
            )
        self.assertEqual(
            public(decode(stream(growth=True), "steady", "linux", False, True))["spec"],
            "失敗",
        )

    def test_insufficient_time(self):
        from provision.measure import measure

        with self.assertRaisesRegex(LabError, "config"):
            measure(
                dict(
                    case="rotate",
                    metadata={},
                    config=dict(platform="windows", timeout=7200),
                ),
                None,
            )

    def test_nonfinite_and_wrong_phase(self):
        lines = list(stream("rotate", True))
        start = lines.index("saturated 10")
        for pos, value in [
            (start, "saturated 1"),
            (start + 1, "block 12 1 2 nan 10"),
            (start + 2, "block 23 1 2 10 10"),
        ]:
            with self.assertRaisesRegex(LabError, "samples"):
                decode(
                    lines[:pos] + [value] + lines[pos + 1 :],
                    "rotate",
                    "windows",
                    True,
                    True,
                )
