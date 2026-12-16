import tempfile
import unittest
from copy import deepcopy
from pathlib import Path

from common import REASONS, LabError, result
from lab import save
from report import clean_metrics, compare, cpu, metric, summarize


def sample(value):
    return dict(
        case="benchmark",
        metrics=[metric("private", 300, value)],
        build="v1",
        environment=dict(exclusive=True),
        cleanup="done",
        comparison="無法比較",
    )


class Report(unittest.TestCase):
    def test_stats(self):
        self.assertEqual(summarize([1, 4, 2, 6]), 3)
        self.assertEqual(summarize(list(range(1, 1001)), "p95"), 950)
        self.assertEqual(cpu(1.5, 1), 150)
        with self.assertRaises(LabError):
            cpu(1, 0)
        with self.assertRaises(LabError):
            summarize([float("nan")])
        self.assertEqual(metric("cpu", 300, 0.5)["spec"], "失敗")
        self.assertEqual(metric("private", 300, 80)["spec"], "通過")
        self.assertEqual(metric("echo", 999, 12)["spec"], "無法判定")
        with self.assertRaises(LabError):
            clean_metrics([dict(metric("menu", 1000, 4), unit="us")])

    def test_baseline(self):
        refs = [sample(90), sample(92)]
        for v, label in [(92, "既有超標"), (94, "新增退化")]:
            row = sample(v)
            row["build"] = "v2"
            compare(row, refs)
            self.assertEqual(row["comparison"], label)
            self.assertEqual(row["metrics"][0]["baseline_spec"], "失敗")
        for key, value in [
            ("build", "v2"),
            ("environment", {}),
            ("cleanup", "failed"),
            ("metrics", []),
        ]:
            wrong = deepcopy(refs)
            wrong[0][key] = value
            row = sample(100)
            compare(row, wrong)
            self.assertEqual(row["comparison"], "無法比較")

    def test_redaction(self):
        with tempfile.TemporaryDirectory() as d:
            for reason in [*REASONS, "sensitive"]:
                row = dict(
                    result("desktop", reason),
                    log="sensitive",
                    extra="sensitive",
                    metrics=[dict(metric("private", 299, 0), raw="sensitive")],
                )
                save(Path(d), [row])
                for path in Path(d).iterdir():
                    self.assertNotIn("sensitive", path.read_text())
