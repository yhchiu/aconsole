import unittest
from unittest.mock import patch

from common import LabError
from provision.measure import check_load
from settings_memory import identity, series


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

    def test_interference(self):
        with self.assertRaises(LabError):
            check_load({}, {(1, 2): 10000}, 3)
