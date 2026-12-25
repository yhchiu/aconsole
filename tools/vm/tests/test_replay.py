import json
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import Mock, patch

from common import LabError
from replay.fixture import read_copy, response, row, summary, validate
from replay.windows import results


class Replay(TestCase):
    def test_real_reply_and_chunks_match_the_numbered_fixture(self):
        lines = [row(i) for i in range(5000)]
        self.assertEqual(len(set(lines)), 5000)
        self.assertIn("中文", lines[2500])
        events = [json.loads(s.split("data: ")[1]) for s in response(lines)]
        actual = "".join(e.get("delta", "") for e in events)
        self.assertEqual(actual, "```text\n" + "\n".join(lines) + "\n```")
        self.assertEqual(events[-1]["response"]["output"][0]["content"][0]["text"], actual)

    def test_full_payload_and_both_endpoints(self):
        lines = [row(i) for i in range(5000)]
        data = lines[19:4999]
        self.assertEqual(validate("  " + "\r\n  ".join(data), lines, 4998, 4980), 4980)
        for bad in [data[:99]+data[100:], data[:101]+data[100:], data[:-1],
                    [data[1]]+data[1:], data[1:]+lines[-1:], [], ["sentinel"]]:
            with self.assertRaises(ValueError):
                validate("\n".join(bad), lines, 4998, 4980)

    def test_nearest_rank(self):
        self.assertEqual(summary([3, 4, 1, 2]), (4, 2.5, 4))
        self.assertEqual(summary(list(range(20, 0, -1))), (20, 10.5, 19))
        for bad in [[], [0], [-1], [float("nan")], [float("inf")]]:
            with self.assertRaises(ValueError):
                summary(bad)

    @patch("replay.fixture.time.sleep")
    @patch("replay.fixture.subprocess.run")
    def test_stale_clipboard_focus_and_deadline(self, run, sleep):
        trigger = Mock()
        with self.assertRaisesRegex(ValueError, "focus"):
            read_copy(trigger, lambda: False)
        trigger.assert_not_called()
        with self.assertRaisesRegex(ValueError, "focus"):
            read_copy(trigger, Mock(side_effect=[True, False]))
        for data, times in [(b"sentinel", [0, .1, .2, 2]), (b"late", [0, .1, 2, 2])]:
            run.return_value = SimpleNamespace(returncode=0, stdout=data)
            with patch("replay.fixture.time.monotonic", side_effect=times):
                with self.assertRaisesRegex(ValueError, "timeout"):
                    read_copy(trigger, lambda: True, timeout=1)
        run.side_effect = [SimpleNamespace(returncode=0, stdout=s) for s in (b"sentinel", b"fresh")]
        self.assertEqual(read_copy(trigger, lambda: True)[1], "fresh")

    def test_incomplete_guest_output_is_rejected(self):
        names = ("AutoShort", "AutoShortRead", "AutoJump", "AutoJumpRead", "ShortRows", "JumpRows")
        lines = [f"metric a7 {key} 2,3" for key in names] + ["ok a7", "done"]
        self.assertEqual(len(results(lines, ["a7"], True, True)), 1)
        for bad in (lines[:-1], lines[1:], lines[:1]+lines,
                    [lines[0].replace("a7", "ab")]+lines[1:],
                    [lines[0][:-2]]+lines[1:]):
            with self.assertRaises(LabError):
                results(bad, ["a7"], True, True)

    def test_editing_requires_each_character_and_each_pixel_transition(self):
        counts = {"Type": 48, "TypeRead": 48, "Paste": 10, "Newline": 10,
                  "Delete": 10, "Clear": 10, "EditRead": 40}
        lines = [f"metric ab {key} " + ",".join(["1.5"] * count)
                 for key, count in counts.items()] + ["ok ab", "done"]
        self.assertEqual(len(results(lines, ["ab"], False, False, True)), 1)
        for bad in (lines[1:], lines[:3]+lines[4:], [lines[0]+",1"]+lines[1:],
                    [lines[0][:-4]]+lines[1:]):
            with self.assertRaises(LabError):
                results(bad, ["ab"], False, False, True)
