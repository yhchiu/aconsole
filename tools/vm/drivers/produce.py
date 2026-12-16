"""Fixed ASCII workload, one helper in each PTY."""

import sys
import time
from pathlib import Path

for number in range(1, 11):
    try:
        Path("tab-" + str(number)).touch(exist_ok=False)
        break
    except FileExistsError:
        pass
else:
    raise RuntimeError("tabs")
phase = Path("phase")
counter = 0
heartbeat = Path("beat-" + str(number))


def send(n):
    global counter
    sys.stdout.write(
        "".join(
            f"{number:02d}-{i:010d}-" + "abcdef0123456789" * 3 + "\n"
            for i in range(counter + 1, counter + n + 1)
        )
    )
    sys.stdout.flush()
    counter += n
    heartbeat.touch()


send(2500)
while True:
    if int(phase.read_text()) in (-1, number):
        send(10)
    time.sleep(0.1)
