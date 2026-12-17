import os
from unittest import TestCase

from drivers.replies import InvalidSample, read_line, verified


class Replies(TestCase):
    def test_records(self):
        self.assertEqual(verified("verified_us 3 16699", 3), 16.699)
        for record, why in [
            ("verified_us 1 7000", "duplicate"),
            ("verified_us 4 7000", "missing"),
            ("verified_us 3 5000000", "timeout"),
            ("verified_us 3", "missing"),
            ("sample_invalid redraw", "redraw"),
            ("sample_invalid overlap", "overlap"),
            ("sample_invalid tab_change", "tab_change"),
            ("sample_invalid arbitrary", "missing"),
        ]:
            with self.assertRaisesRegex(InvalidSample, why):
                verified(record, 3)

    def test_partial_timeout_and_eof(self):
        r, w = os.pipe()
        with os.fdopen(r, "rb", buffering=0) as stream:
            with os.fdopen(w, "wb", buffering=0) as writer:
                writer.write(b"verified_us 1 12\nverified_us 2")
                self.assertEqual(verified(read_line(stream), 1), 0.012)
                with self.assertRaisesRegex(InvalidSample, "timeout"):
                    read_line(stream, 0.02)
            with self.assertRaisesRegex(InvalidSample, "missing"):
                read_line(stream)
