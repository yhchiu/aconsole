"""Fail closed on the first broken verified timing record."""

import re
import select
import time


class InvalidSample(Exception):
    pass


def read_line(stream, timeout=5, limit=96):
    # A partial pipe write must not leave readline blocked past the deadline.
    deadline = time.monotonic() + timeout
    data = bytearray()
    while len(data) < limit:
        left = deadline - time.monotonic()
        if left <= 0 or not select.select([stream], [], [], left)[0]:
            raise InvalidSample("timeout")
        b = stream.read(1)
        if not b:
            raise InvalidSample("missing")
        if b == b"\n":
            return data.decode("ascii", errors="replace")
        data.extend(b)
    raise InvalidSample("missing")


def verified(record, expected):
    invalid = re.fullmatch("sample_invalid (tab_change|overlap|redraw|timeout)", record)
    if invalid:
        raise InvalidSample(invalid[1])
    match = re.fullmatch(r"verified_us ([0-9]+) ([0-9]+)", record)
    if not match or int(match[1]) > expected:
        raise InvalidSample("missing")
    if int(match[1]) < expected:
        raise InvalidSample("duplicate")
    if int(match[2]) >= 5000000:
        raise InvalidSample("timeout")
    return int(match[2]) / 1000
