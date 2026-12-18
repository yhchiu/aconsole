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


class MenuProbes(TestCase):
    def test_menu_matrix_requires_all_real_grids_and_one_backend(self):
        from probes import MENUS
        from provision.measure import decode

        lines = []
        for kind in MENUS:
            lines += [
                "env Gdi Cpu 1600 1200 26100",
                f"menus {kind} 120 40 1460 1006 5875040 1 2 30000 12000 13500 0",
            ]
        row = decode(lines, "benchmark", "windows", False, True, "menus")
        self.assertEqual(public(row)["spec"], "無法判定")
        for bad in (
            lines[:-1],
            lines[::-1],
            [lines[0].replace("Gdi", "Dx12"), *lines[1:]],
            [s.replace("120 40", "120 39") for s in lines],
            [s.replace("5875040", "50000") for s in lines],
        ):
            with self.assertRaises(LabError):
                decode(bad, "benchmark", "windows", False, True, "menus")

    def test_fixed_pixels_require_same_height_and_complete_window(self):
        from probes import IDLE, menu_samples

        lines = []
        for kind in IDLE:
            rows = 39 if kind == "fixedbar" else 40
            lines += [
                "env Vulkan Cpu 1600 1200 2404",
                f"idle {kind} 120 {rows} 1460 1006 5875040 24688 300 130000 15 0",
            ]
        self.assertEqual(len(menu_samples(lines, "menu-idle")), 4)
        for bad in (
            lines[:-2],
            [s.replace("300 ", "299 ") for s in lines],
            [*lines[:-1], lines[-1].replace("1006", "1005")],
        ):
            with self.assertRaises(LabError):
                menu_samples(bad, "menu-idle")


class MenuCycles(TestCase):
    def test_every_closed_batch_and_echo_must_be_present(self):
        from probes import MENUS
        from provision.measure import decode
        from report import render

        lines = []
        for mode in MENUS:
            lines.append("env Vulkan Cpu 1600 1200 2404")
            lines.extend(
                f"menu_point {mode} {i * 100} 24000 65000 20 13" for i in range(11)
            )
            lines.append(f"menu_check {mode} 1000 13000 1000 17000 0")

        def parse(records, exclusive=True):
            return public(
                decode(records, "benchmark", "linux", False, exclusive, "menu-cycles")
            )

        self.assertIn("17000", render([parse(lines)]))
        for bad in (
            lines[:-1],
            lines[:-2] + [lines[-1]],
            [line.replace(" 900 ", " 800 ") for line in lines],
            [line.replace("1000 17000", "999 17000") for line in lines],
            [line.replace("1000 13000", "999 13000") for line in lines],
        ):
            with self.assertRaises(LabError):
                parse(bad)
        with self.assertRaises(LabError):
            parse(lines, False)


class Cost(TestCase):
    def test_require_independent_line_counts_and_one_window_per_second(self):
        from probes import COST, cost_summary
        from provision.measure import decode

        lines = ["env Gdi Cpu 1600 1200 26100"]
        for mode in COST:
            n = 0 if mode == "idle" else 20 if mode == "slow" else 100
            history = 0 if mode == "idle" else 1 if mode == "short" else 1000
            echo = 9000 if mode == "background" else 0
            for i in range(1, 16):
                lines.append(
                    f"cost {mode} {i} 1000 {n} {n} 50 100 2000000 0 0 0 0 256 {history} 100 {echo}"
                )

        def parse(records):
            return public(decode(records, "benchmark", "windows", False, True, "cost"))

        rows = parse(lines)["cost"]
        self.assertEqual(list(cost_summary(rows))[2][5:7], [20.0, 2.0])
        for bad in (
            lines[:-1],
            lines + [lines[-1]],
            [s.replace(" 100 100 50", " 100 0 50") for s in lines],
            [s.replace(" 256 ", " 1048577 ") for s in lines],
            [s.replace(" 9000", " 0") for s in lines],
        ):
            with self.assertRaises(LabError):
                parse(bad)


class Reclaim(TestCase):
    def test_only_complete_exclusive_diagnostic_batches(self):
        from probes import RECLAIM
        from provision.measure import decode

        batches = [
            f"retired {i} {100 * i} 200 300 1 100 0 1000 2000 60 4000 3000 80 4 1"
            for i in range(11)
        ]
        for probe in RECLAIM:
            adapter = "unknown unknown" if probe == "reclaim-pty" else "Gdi Cpu"
            lines = [f"env {adapter} 1600 1200 26100", *batches]
            if probe == "reclaim-long":
                for i, n in enumerate([2000, 3000, 4000, 5000, 5000, 5000, 6000], 11):
                    lines.append(
                        batches[-1].replace("retired 10 1000", f"retired {i} {n}")
                    )

            def parse(records, exclusive=True):
                return public(
                    decode(records, "benchmark", "windows", False, exclusive, probe)
                )

            row = parse(lines)
            self.assertEqual(row["spec"], "無法判定")
            self.assertEqual(row["reclaim"][10][1], 1000)
            with self.assertRaises(LabError):
                parse(lines, False)
            for bad in (
                lines[:-1],
                lines[::-1],
                lines + lines,
                lines[:-1] + [lines[-1].replace(" 60 ", " 59 ")],
            ):
                with self.assertRaises(LabError):
                    parse(bad)
            with self.assertRaises(LabError):
                public(dict(row, metrics=[]))


class Rebuild(TestCase):
    def test_require_both_variants_and_every_checkpoint(self):
        from provision.measure import decode

        lines = ["env Dx12 Cpu 1600 1200 26100"]
        for mode in ("minimal", "app"):
            lines.extend(
                f"rebuild {mode} {i} 0 0 {int(mode == 'app')} 2 0 0 0 42 43 0 123 4 235 28 8"
                for i in range(10, 501, 10)
            )

        def parse(samples):
            return public(
                decode(samples, "benchmark", "windows", False, True, "rebuild")
            )

        self.assertEqual(len(parse(lines)["rebuild"]), 100)
        for bad in (
            lines[:-1],
            lines[::-1],
            lines[1:],
            lines[:-1] + [lines[-1].replace("500 0 0", "500 1 0")],
        ):
            with self.assertRaises(LabError):
                parse(bad)
