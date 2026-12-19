from pathlib import Path
from unittest import TestCase
from unittest.mock import patch

from common import LabError
from linux_memory import mappings
from provision.measure import exclusive


class Memory(TestCase):
    def test_mapping_subsets_do_not_double_count(self):
        rows = """1000-2000 rw-p 0 00:00 0 [heap]
Private_Clean: 1 kB
Private_Dirty: 2 kB
Swap: 4 kB
2000-3000 rwxp 0 00:00 0
Private_Dirty: 8 kB
3000-4000 r-xp 0 00:00 1 /lib/libvulkan.so
Private_Clean: 16 kB
Anonymous: 1 kB
4000-5000 r--p 0 00:00 2 /lib/other.so
Private_Clean: 32 kB"""
        self.assertEqual(mappings(rows.splitlines()), (59, 11, 48, 16, 8, 4))
        for bad in ([], ["Private_Clean: 1 kB"]):
            with self.assertRaises(LabError):
                mappings(bad)

    def test_display_must_match_both_private_arguments(self):
        from linux_memory import test_display

        args = ["Xvfb", ":80", "-auth", "sample"]
        self.assertTrue(test_display(args, ":80", "sample"))
        self.assertFalse(test_display(args, ":81", "sample"))
        self.assertFalse(test_display(args, ":80", "other"))
        self.assertFalse(test_display(["other", *args[1:]], ":80", "sample"))

    def test_local_exemption_is_one_process_only(self):
        with (
            patch.object(Path, "glob", return_value=[Path("10/comm")]),
            patch.object(Path, "read_text", return_value="aconsole"),
        ):
            self.assertEqual(exclusive(local_pid=10), {})
            with self.assertRaisesRegex(LabError, "busy"):
                exclusive(local_pid=11)

    def test_idle_rejects_focus_change_even_during_warmup(self):
        from unittest.mock import Mock
        from linux_memory import idle

        app = Mock()
        app.poll.return_value = None
        with self.assertRaisesRegex(LabError, "focus"):
            idle(app, Mock(), "before", adapter=["adapter", "X11", "Cpu"], focus=lambda: False)

    def test_settings_idle_keeps_the_same_terminal_and_validates_both_phases(self):
        import os
        from unittest.mock import Mock
        import linux_desktop as desktop

        with (
            patch.dict(os.environ),
            patch.object(desktop, "linux") as driver,
            patch.object(desktop, "idle") as idle,
            patch.object(desktop.time, "sleep"),
            patch.object(desktop, "read_line", return_value="settings_frame"),
            patch("builtins.print") as output,
        ):
            driver.start.return_value = ("X11", "Cpu")
            driver.benchmark_config.return_value = ""
            driver.check.side_effect = self.assertTrue
            driver.children.side_effect = [{"shell"}, {"shell"}, {"shell", "editor"}, {"shell"}]
            driver.xdo.return_value = "window"
            driver.echo.side_effect = [0, *range(1, 1001)] * 2
            desktop.settings_idle(None, "bar", Mock())
            driver.start.assert_called_once()
            driver.key.assert_called_once_with("F9")
            self.assertEqual([c.args[2] for c in idle.call_args_list], ["bar-before", "bar-after"])
            self.assertTrue(all(c.args[0] is driver.app for c in idle.call_args_list))
            self.assertEqual(driver.echo.call_count, 2002)
            self.assertEqual(output.call_args.args, ("echo_ms", "bar", "after", 1000, 950))
