"""Validate fixed workload checkpoints without transporting terminal content."""

from common import require

MIB = 1 << 20
# Order matches src/soak.rs. The remaining pairs are individual PTY read/write peaks.
FIELDS = (
    "serial",
    "tabs",
    "active",
    "saturated",
    "rows",
    "history",
    "shared",
    "glyphs",
    "glyph_peak",
    "entries",
    "evictions",
    "control",
    "title",
    "links",
    "link_count",
    "copy",
    "unexpected",
)
LIMITS = {
    "rows": 1000,
    "history": 32 * MIB,
    "shared": 128 * MIB,
    "glyph_peak": 64 * MIB,
    "entries": 8192,
    "control": 2 * MIB,
    "title": 1024,
    "links": MIB,
    "link_count": 256,
    "copy": 8 * MIB,
    "unexpected": 0,
}


def validate(samples, case, quick):
    tabs = 10 if case == "rotate" else 1
    # Two copies per new tab, one after each warm window and one at completion.
    require(
        type(samples) is list and len(samples) == tabs * 2 + (1 if quick else 3),
        "samples",
    )
    previous = {}
    pipes = []
    passed = True
    for seq, sample in enumerate(samples, 1):
        n = min(tabs, (seq + 1) // 2)
        require(
            type(sample) is list
            and len(sample) == len(FIELDS) + 2 * n
            and all(type(v) is int and 0 <= v < 2**32 for v in sample),
            "samples",
        )
        row = dict(zip(FIELDS, sample))
        current = sample[len(FIELDS) :]
        require(
            sample[:3] == [seq, n, n]
            and row["saturated"] == 1000
            and row["rows"] >= 1000
            and row["history"]
            and row["shared"]
            and 0 < row["glyphs"] <= row["glyph_peak"]
            and row["entries"]
            and row["copy"]
            and all(current[::2]),
            "samples",
        )
        require(
            all(
                row[k] >= previous.get(k, 0)
                for k in (*LIMITS, "evictions")
                if k != "copy"
            )
            and all(b >= a for a, b in zip(pipes, current)),
            "samples",
        )
        passed &= max(current) <= MIB and all(
            row[k] <= limit for k, limit in LIMITS.items()
        )
        previous, pipes = row, current
    if not quick:
        require(samples[-3][7:11] == samples[-2][7:11], "samples")
    return passed


def describe(samples):
    row = dict(zip(FIELDS, samples[-1]))
    row["copy"] = max(s[15] for s in samples)
    pipes = samples[-1][len(FIELDS) :]
    return row, list(zip(pipes[::2], pipes[1::2]))
