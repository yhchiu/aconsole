"""Check the palette images that screenshots.py writes. Needs no display."""
from collections import Counter
import struct
import sys
import unittest
import zlib

sys.dont_write_bytecode = True
from screenshots import palette, png


def decode(data):
    """Read back an image from png(), which uses one IDAT chunk and no row filters."""
    chunks, at = {}, 8
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        chunks[kind] = data[at + 8:at + 8 + size]
        assert struct.unpack(">I", data[at + 8 + size:at + 12 + size])[0] == zlib.crc32(kind + chunks[kind])
        at += 12 + size
    width, height, depth, kind = struct.unpack(">IIBB", chunks[b"IHDR"][:10])
    assert (depth, kind) == (8, 3)
    colors = [int.from_bytes(chunks[b"PLTE"][i:i + 3], "big") for i in range(0, len(chunks[b"PLTE"]), 3)]
    raw = zlib.decompress(chunks[b"IDAT"])
    assert len(raw) == (width + 1) * height
    return width, height, [colors[i] for y in range(height)
                           for i in raw[y * (width + 1) + 1:(y + 1) * (width + 1)]]


class Images(unittest.TestCase):
    def test_up_to_256_colors_are_exact(self):
        for count in (1, 2, 255, 256):
            with self.subTest(count=count):
                pixels = [i % count * 0x010001 for i in range(32 * 16)]
                self.assertEqual(decode(png(pixels, 32, 16)), (32, 16, pixels))

    def test_common_colors_stay_exact_and_rare_ones_stay_close(self):
        common = [0x131820, 0xffffff, 0xe85d66]
        rare = [i << 16 | (i * 7 & 255) << 8 | i * 3 & 255 for i in range(256)] + [i << 8 for i in range(256)]
        pixels = common * 1000 + rare
        width, height, shown = decode(png(pixels, len(pixels), 1))
        self.assertEqual((width, height), (len(pixels), 1))
        self.assertEqual(shown[:3000], pixels[:3000])
        self.assertLessEqual(len(set(shown)), 256)
        for before, after in zip(rare, shown[3000:]):
            for shift in (0, 8, 16):
                self.assertLessEqual(abs((before >> shift & 255) - (after >> shift & 255)), 32)

    def test_every_color_has_an_entry(self):
        colors = Counter({i * 0x000101: 1 + i % 5 for i in range(256)}) + Counter({0xff0000 + i: 1 for i in range(40)})
        index, entries = palette(colors)
        self.assertEqual(index.keys(), colors.keys())
        self.assertEqual(len(entries), 256)
        self.assertEqual(set(index.values()), set(range(256)))


if __name__ == "__main__":
    unittest.main()
