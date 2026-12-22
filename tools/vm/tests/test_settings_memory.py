import unittest
from unittest.mock import patch

from common import LabError
from provision.measure import check_load
from settings_memory import identity, phases, ranks, series, shown


class SettingsMemory(unittest.TestCase):
    def setUp(self):
        self.samples = [
            (2, (1, 2), (3, 4), 90, 20, 1),
            (3, (1, 2), (3, 4), 10, 70, 3),
        ]

    def test_aligned_peak(self):
        self.assertEqual(series(self.samples, 2, 1), (95, 110, 3))
        self.assertEqual(series([(1, (1, 2), None, 40, 0, 0)], 1, 1), (40, 40, 0))

    def test_reject_gap_exit_and_reused_pid(self):
        for field, value in [(0, 4), (1, (1, 3)), (2, (3, 5)), (2, None), (4, 0)]:
            row = list(self.samples[1])
            row[field] = value
            with self.assertRaises(LabError):
                series([self.samples[0], row], 2, 1)
        with self.assertRaises(LabError):
            series(self.samples, 3, 1)
        with patch("pathlib.Path.read_text", return_value="123 (x) Z"):
            with self.assertRaises(LabError):
                identity(123)

    def trace(self):
        """Ten samples a second: open at 0.3 s, close at 0.7 s."""
        rows = []
        for i in range(12):
            editor = ("7", "70") if 4 <= i <= 7 else None
            extra = {4: 500, 5: 30, 6: 40, 7: 20}.get(i, 0)
            rows.append((i / 10, (1, 2), editor, 100, extra, 0, i * 10,
                         (i - 3) * 20 if editor else 0))
        marks = [(.05, "idle"), (.35, "start"), (.55, "page"), (.75, "after"), (1.05, "end")]
        return rows, marks

    def test_stages_align_with_marks_and_keep_a_short_peak(self):
        rows, marks = self.trace()
        self.assertEqual(phases(rows, marks, .1), [
            ("idle", 3, 300, 100, 100, 30, 0),
            ("start", 2, 200, 365, 600, 20, 40),
            ("page", 2, 200, 130, 140, 20, 40),
            ("after", 3, 300, 100, 100, 30, 0),
        ])

    def test_stages_reject_gaps_exits_and_replaced_processes(self):
        rows, marks = self.trace()
        for broken in (
            rows[:2] + rows[9:],                                   # samples missing
            rows[1:],                                              # nothing before the first mark
            rows[:-2],                                             # stopped before the last mark
            [(*row[:3], 0, *row[4:]) for row in rows],             # terminal gone
            [(row[0], (1, i // 6), *row[2:]) for i, row in enumerate(rows)],
            [(*row[:2], ("7", str(i)), *row[3:]) if row[2] else row for i, row in enumerate(rows)],
            [(*row[:4], 0, *row[5:]) for row in rows],             # settings without memory
            [(*row[:6], 0 if i == 5 else row[6], row[7]) for i, row in enumerate(rows)],
            rows[:3] + [rows[2]] + rows[3:],                       # time did not advance
        ):
            with self.assertRaises(LabError):
                phases(broken, marks, .1)
        for broken in (marks[:1], marks[::-1], []):
            with self.assertRaises(LabError):
                phases(rows, broken, .1)

    def test_list_times(self):
        self.assertEqual(ranks([5]), (5, 5, 5))
        self.assertEqual(ranks(list(range(100, 0, -1))), (50, 95, 100))
        self.assertEqual(shown("font_list open 900 58 1", "open"), (900, 58))
        for line in ("font_list search 900 58 1", "font_list open 900 58 2",
                     "font_list open 0 58 1", "font_list open 900", "settings_frame", ""):
            with self.assertRaises(LabError):
                shown(line, "open")
        with self.assertRaises(LabError):
            ranks([])

    def test_interference(self):
        with self.assertRaises(LabError):
            check_load({}, {(1, 2): 10000}, 3)

    def test_guard_exempts_only_original_child_of_terminal(self):
        from pathlib import Path
        from provision.measure import exclusive

        stat = "10 (aconsole) S 9 " + "0 " * 17 + "234"
        with (
            patch.object(Path, "glob", return_value=[Path("10/comm")]),
            patch.object(Path, "read_text", return_value=stat),
        ):
            self.assertEqual(exclusive(local_pid=9, editor=("10", "234")), {})
            for parent, start in [(8, "234"), (9, "235")]:
                with self.assertRaises(LabError):
                    exclusive(local_pid=parent, editor=("10", start))
