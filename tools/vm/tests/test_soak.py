import unittest

from common import LabError
from drivers.series import Series, active_tab, saturated, shape
from provision.measure import decode
from report import public, render


def stream(case="steady", quick=False, growth=False):
    blocks, length, keep = shape(case, quick)
    yield "env Vulkan Cpu 1600 1200 2404"
    yield "saturated " + ("10" if case == "rotate" else "1")
    for i in range(1, blocks + 1):
        yield f"block {i * length} {10 + i if growth else 10} 3" + f" {100 + i}" * keep
    yield f"complete {blocks * length}"


class Soak(unittest.TestCase):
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
        for bad in (
            lines[0:1] + lines[2:],
            lines[:-1],
            lines[:4] + lines[3:],
            lines[:4] + lines[:4] + lines[4:],
            lines[:4] + ["block 900 1 1 10"] + lines[5:],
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
        for pos, value in [
            (1, "saturated 1"),
            (2, "block 12 1 2 nan 10"),
            (3, "block 23 1 2 10 10"),
        ]:
            with self.assertRaisesRegex(LabError, "samples"):
                decode(
                    lines[:pos] + [value] + lines[pos + 1 :],
                    "rotate",
                    "windows",
                    True,
                    True,
                )
