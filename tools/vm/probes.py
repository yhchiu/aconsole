"""Short diagnostic workloads have no acceptance metrics."""

from common import require

IDLE_PROBES = ("idle", "idle-bar", "settings", "settings-bar")

# Name, number of background pages, lines per second per page.
BACKGROUND = {
    "single": (0, 0),
    "idle": (9, 0),
    "one": (1, 20),
    "three": (3, 20),
    "five": (5, 20),
    "nine": (9, 20),
    "total1": (1, 180),
    "total3": (3, 60),
    "total5": (5, 36),
    "total9": (9, 20),
    "immediate": (9, 20),
    "legacy": (9, 0),
    "ordered": (9, 0),
}


def readiness(pages, rate, evidence):
    # Milliseconds from launch to first write, maximum gap and final age.
    # Each completed one-second window reports cumulative min/max counts.
    if len(evidence) != pages or any(first > 5000 for first, *_ in evidence):
        return "late"
    for _, gap, age, windows, low, high in evidence:
        if gap > 500 or age > 500 or windows < 3:
            return "stopped"
        if 10 * low < 9 * rate or 10 * high > 11 * rate:
            return "rate"
    return "ready"


def background(lines):
    rows = []
    evidence = []
    for line in lines:
        if line.startswith("rate "):
            parts = line.split()
            require(len(parts) == 8 and int(parts[1]) == len(evidence) + 1, "samples")
            values = list(map(int, parts[2:]))
            require(all(0 <= v < 1000000 for v in values), "samples")
            evidence.append(values)
        elif line.startswith("probe "):
            _, name, first, p95 = line.split()
            require(name in BACKGROUND, "samples")
            pages, rate = BACKGROUND[name]
            status = "unchecked"
            if rate and name != "immediate":
                status = readiness(pages, rate, evidence)
            else:
                require(not evidence, "samples")
            rows.append(
                [
                    name,
                    status,
                    int(first),
                    int(p95),
                    min((e[4] for e in evidence), default=0),
                    max((e[5] for e in evidence), default=0),
                ]
            )
            evidence = []
    require(not evidence, "samples")
    return clean_background(rows)


def clean_background(rows):
    require([row[0] for row in rows] == list(BACKGROUND), "samples")
    for row in rows:
        require(
            len(row) == 6
            and row[1] in ("late", "stopped", "rate", "ready", "unchecked")
            and all(type(v) is int and 0 <= v < 5000000 for v in row[2:]),
            "samples",
        )
    return rows


TIMING = ("timing", "minimal", "console", "console-minimal")
GROUPS = ("echo", "menu", "after_menu", "control", "after_idle", "background")


def timing(lines):
    return clean_timing(
        [
            [label, *map(int, values)]
            for _, label, *values in (
                line.split() for line in lines if line.startswith("timing ")
            )
        ]
    )


def clean_timing(rows):
    require([row[0] for row in rows] == list(GROUPS), "samples")
    for row in rows:
        require(
            len(row) == 31
            and all(type(v) is int and -10000000 <= v <= 100000000 for v in row[1:]),
            "samples",
        )
        require(
            0 <= row[2] < 5000000
            and all(0 <= v <= row[2] for v in row[3:13])
            and 0 <= row[18] <= row[17] <= 1000
            and row[19] > 0
            and all(0 <= n <= 1000 for n in row[27:]),
            "samples",
        )
    return rows


FOOTPRINT = {
    "base": (1460, 1006),
    "repeat": (1460, 1006),
    "larger": (1510, 1100),
    "font": (1460, 1006),
}
# Stage, live device count, live PTY count, CPU frame present.
POINTS = (
    ("empty", 0, 0, False),
    ("window", 0, 0, False),
    ("device", 1, 0, False),
    ("dropped", 0, 0, False),
    ("blank", 1, 0, True),
    ("font", 1, 0, True),
    ("terminal", 1, 0, True),
    ("pty", 1, 1, True),
    ("released", 0, 0, False),
)


def footprint(lines):
    return clean_footprint(
        [
            [mode, stage, *map(int, values)]
            for _, mode, stage, *values in (
                line.split() for line in lines if line.startswith("footprint ")
            )
        ]
    )


def clean_footprint(rows):
    require(len(rows) == len(FOOTPRINT) * len(POINTS), "samples")
    it = iter(rows)
    for mode, (w, h) in FOOTPRINT.items():
        for stage, devices, sessions, frame in POINTS:
            row = next(it)
            require(
                len(row) == 15
                and row[:2] == [mode, stage]
                and all(type(x) is int and 0 <= x < 2**38 for x in row[2:])
                and row[2] == (4 * w * h if frame else 0)
                and row[4:6] == [devices, sessions]
                and all(row[k] > 0 for k in (7, 8, 11, 12, 13, 14)),
                "samples",
            )
    return rows


STARTUP = ("pixels", "legacy", "native", "native", "legacy", "pixels", "gl", "vulkan")


def startup(lines):
    return clean_startup(
        [
            [mode, backend, *map(int, values)]
            for _, mode, backend, *values in (
                line.split() for line in lines if line.startswith("startup ")
            )
        ]
    )


def clean_startup(rows):
    require([r[0] for r in rows] == list(STARTUP), "samples")
    for row in rows:
        mode, backend = row[:2]
        require(
            len(row) == 7 and all(type(x) is int and 0 <= x < 2**32 for x in row[2:]),
            "samples",
        )
        if backend == "unavailable":
            require(mode in ("gl", "vulkan") and not any(row[2:]), "samples")
        else:
            expected = {"pixels": "Dx12", "gl": "Gl", "vulkan": "Vulkan"}.get(
                mode, "Gdi"
            )
            require(backend == expected and all(row[2:]), "samples")
    return rows


MENUS = ("panel", "bar", "terminal", "tab", "profile")
IDLE = ("hidden", "visible", "fixedbar", "fixed")


def menu_samples(lines, probe):
    prefix = "idle " if probe == "menu-idle" else "menus "
    adapters = [line for line in lines if line.startswith("env ")]
    require(
        len(set(adapters)) == 1 and len(adapters) == (4 if probe == "menu-idle" else 5),
        "environment",
    )
    return clean_menus(
        [
            [mode, *map(int, values)]
            for _, mode, *values in (
                line.split() for line in lines if line.startswith(prefix)
            )
        ],
        probe,
    )


def clean_menus(rows, probe):
    require(probe in ("menu-idle", "menus"), "samples")
    idle = probe == "menu-idle"
    require([r[0] for r in rows] == list(IDLE if idle else MENUS), "samples")
    for row in rows:
        require(
            len(row) == (11 if idle else 12)
            and all(type(x) is int and 0 <= x < 2**32 for x in row[1:])
            and row[5] >= row[3] * row[4] * 4 > 0
            and (
                row[1:3] == [120, 40]
                or (row[0] == "fixedbar" and row[1] == 120 and 0 < row[2] < 40)
            ),
            "samples",
        )
        if idle:
            require(row[7] == 300 and row[8] > 0, "samples")
            if row[0].startswith("fixed"):
                require(row[3:5] == rows[0][3:5], "samples")
        else:
            require(all(0 < x < 5000000 for x in row[8:11]), "samples")
    return rows


def menu_cycles(lines):
    adapters = [line for line in lines if line.startswith("env ")]
    require(len(set(adapters)) == 1 and len(adapters) == len(MENUS), "environment")
    rows = []
    points = []
    for line in lines:
        if line.startswith("menu_point "):
            _, mode, *values = line.split()
            require(len(rows) < len(MENUS) and mode == MENUS[len(rows)], "samples")
            points.append(list(map(int, values)))
        elif line.startswith("menu_check "):
            _, mode, *values = line.split()
            rows.append([mode, *map(int, values), points])
            points = []
    require(not points, "samples")
    return clean_cycles(rows)


def clean_cycles(rows):
    require([r[0] for r in rows] == list(MENUS), "samples")
    for row in rows:
        require(
            len(row) == 7
            and all(type(v) is int for v in row[1:6])
            and row[1] == row[3] == 1000
            and 0 < row[2] < 5000000
            and 0 < row[4] < 5000000
            and 0 <= row[5] < 100000
            and len(row[6]) == 11,
            "samples",
        )
        for i, point in enumerate(row[6]):
            require(
                len(point) == 5
                and all(type(v) is int for v in point)
                and point[0] == i * 100
                and all(0 < v < 2**32 for v in point[1:]),
                "samples",
            )
    return rows


COST = ("idle", "slow", "full", "background", "minimized", "parse", "static", "short")


def output_cost(lines):
    return clean_cost(
        [
            [mode, *map(int, values)]
            for _, mode, *values in (
                line.split() for line in lines if line.startswith("cost ")
            )
        ]
    )


def clean_cost(rows):
    require(len(rows) == 15 * len(COST), "samples")
    for i, row in enumerate(rows):
        mode = COST[i // 15]
        require(
            len(row) == 16
            and row[0] == mode
            and row[1] == 1 + i % 15
            and all(type(v) is int and 0 <= v < 2**32 for v in row[1:])
            and 750 <= row[2] <= 1250
            and 0 <= row[11] <= row[12] <= 1048576
            and row[13] == (0 if mode == "idle" else 1 if mode == "short" else 1000)
            and (0 < row[15] < 5000000 if mode == "background" else row[15] == 0),
            "samples",
        )
        rate = 0 if mode == "idle" else 20 if mode == "slow" else 100
        require(all(abs(v - rate) <= max(rate // 5, 1) for v in row[3:5]), "samples")
    return rows


def cost_summary(rows):
    for mode in COST:
        data = [r for r in rows if r[0] == mode]
        ms, produced, parsed, frames, wakes, ticks = (
            sum(r[k] for r in data) for k in range(2, 8)
        )
        yield [
            mode,
            produced,
            parsed,
            frames,
            wakes,
            round(ticks / 100 / ms, 3),
            round(ticks / 10000 / parsed, 3) if parsed else "—",
            max(r[12] for r in data),
            max(r[15] for r in data) or "—",
        ]


RECLAIM = (
    "reclaim-pty",
    "reclaim-blank",
    "reclaim-shell",
    "reclaim-grid",
    "reclaim-paint",
    "reclaim-long",
    "reclaim-ime",
    "reclaim-noime",
)


def clean_reclaim(rows, probe):
    counts = list(range(0, 1100, 100))
    if probe == "reclaim-long":
        counts.extend([2000, 3000, 4000, 5000, 5000, 5000, 6000])
    require(probe in RECLAIM and len(rows) == len(counts), "samples")
    for i, row in enumerate(rows):
        require(
            len(row) == 15
            and all(type(n) is int and 0 <= n < 2**40 for n in row)
            and row[:2] == [i, counts[i]]
            and row[2] > 0
            and row[3] > 0
            and row[4] == 1
            and row[5] <= 64 * 1024**2
            and row[9] == 60
            and min(row[10:]) > 0,
            "samples",
        )
    return rows


def clean_rebuild(rows):
    require(len(rows) == 100, "samples")
    for i, row in enumerate(rows):
        mode = "minimal" if i < 50 else "app"
        require(
            len(row) == 17
            and row[0] == mode
            and all(type(n) is int and 0 <= n < 2**48 for n in row[1:])
            and row[1:5] == [(i % 50 + 1) * 10, 0, 0, int(mode == "app")]
            and row[5] > 0
            and row[6] in (0, 1)
            and (row[6] or (row[7] == row[8] == 0))
            and row[12] > 0
            and min(row[14:]) > 0,
            "samples",
        )
    return rows
