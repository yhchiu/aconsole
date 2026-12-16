"""One uninterrupted stream. Only fixed phase samples leave the guest."""

import math
import statistics


def shape(case, quick):
    # blocks, seconds per block, seconds retained at the end of each block
    if case == "steady":
        return (4, 3, 3) if quick else (6, 300, 300)
    if case == "rotate":
        return (2, 12, 2) if quick else (72, 3600, 60)
    raise ValueError("case")


def active_tab(index, quick):
    # Ten output phases followed by idle. Exact divisor of an hour.
    phase = index % 12 if quick else (index % 360) // 30
    return phase + 1 if phase < 10 else 0


def saturated(before, after):
    # Count retained numbered lines, excluding the blank cursor row.
    return (
        1039 <= before[0] <= 1040
        and 1039 <= after[0] <= 1040
        and before[1] > 1
        and after[1] > before[1]
    )


class Series:
    def __init__(self, case, quick):
        self.blocks, self.length, self.keep = shape(case, quick)
        self.count = 0
        self.samples = []

    def add(self, elapsed, private, handles, threads):
        if not (
            self.count <= elapsed < self.count + 0.85
            and math.isfinite(private)
            and private > 0
            and handles > 0
            and threads > 0
        ):
            raise ValueError("samples")
        if self.count % self.length >= self.length - self.keep:
            self.samples.append((round(private, 3), handles, threads))
        self.count += 1
        if self.count % self.length == 0:
            sizes, files, tasks = zip(*self.samples)
            self.samples.clear()
            return (
                self.count,
                int(statistics.median(files)),
                int(statistics.median(tasks)),
                *sizes,
            )

    def complete(self, elapsed):
        return (
            self.count == self.length * self.blocks
            and self.count <= elapsed < self.count + 1
        )
