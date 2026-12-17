"""Short diagnostic workloads have no acceptance metrics."""

from common import require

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
