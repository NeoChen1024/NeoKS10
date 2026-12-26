"""Tests of gen_panel.py (python3 -m unittest)."""

import copy
import tomllib
import unittest
from pathlib import Path

import gen_panel as gp

ROOT = Path(__file__).resolve().parent.parent
DATA = tomllib.loads((ROOT / gp.SOURCE).read_text())
FONTS = gp.load_fonts((ROOT / gp.FONT).read_text())


class TestPanel(unittest.TestCase):
    def setUp(self):
        self.data = copy.deepcopy(DATA)

    def group(self, signal):
        return next(g for g in self.data["group"] if g["signal"] == signal)

    def fails(self, text):
        with self.assertRaisesRegex(gp.PanelError, text):
            gp.build(self.data, FONTS)

    def test_the_bits_of_a_word_are_in_one_column(self):
        # As on the KI10: PC, ADDRESS and MEMORY DATA have bit n below bit n.
        b = gp.build(self.data, FONTS)
        at = {}
        for g in b["groups"]:
            at[g["signal"]] = [x for x, _ in b["lamps"][g["first"] : g["first"] + g["count"]]]
        self.assertEqual(at["memory_data"], [8 * (8 + 4 * n + 1) for n in range(36)])
        self.assertEqual(at["pc"], at["memory_data"][18:])
        self.assertEqual(at["address"], at["memory_data"][18:])
        word = ["instruction", "accumulator", "indirect", "index"]
        self.assertEqual(sum((at[s] for s in word), []), at["memory_data"][:18])

    def test_each_lamp_is_in_two_cells_of_the_map(self):
        b = gp.build(self.data, FONTS)
        cols = b["grid"][0]
        for n, (x, y) in enumerate(b["lamps"]):
            k = y // 16 * cols + x // 8
            self.assertEqual(b["cells"][k : k + 2], [0x8000 | n, 0xC000 | n])
        self.assertEqual(sum(c >> 15 for c in b["cells"]), 2 * len(b["lamps"]))

    def test_a_tile_has_the_pixels_of_the_text(self):
        b = gp.build(self.data, FONTS)
        # The label "18" of PC: 5 + 1 + 5 pixels in the middle of the 31
        # pixels after the line, so "1" starts at pixel 11 of the column.
        x, y = 8 * (8 + 4 * 18) + 11, 23 * 16 + 4
        cols = b["grid"][0]

        def pixel(px, py):
            c = b["cells"][py // 16 * cols + px // 8]
            return b["tiles"][c & 0x1FF][py % 16] >> (7 - px % 8) & 1

        got = ["".join(".#"[pixel(x + dx, y + dy)] for dx in range(5)) for dy in range(7)]
        self.assertEqual(got, FONTS["label"]["1"])

    def test_errors(self):
        self.group("pc")["row"] = 17
        self.fails("lamp|text")
        self.setUp()
        self.group("run")["labels"] = ["RUNNING"]
        self.fails("RUNNING.*pixels")
        self.setUp()
        self.group("run")["title"] = "R?N"
        self.fails("no glyph")
        self.setUp()
        self.group("run")["signal"] = "pc"
        self.fails("the group pc")
        self.setUp()
        self.data["area"][0]["size"] = [161, 45]
        self.fails("outside")

    def test_the_filter_of_the_pl(self):
        lamps = len(gp.build(self.data, FONTS)["lamps"])
        for tau in (15, 30, 60, 100):
            sweep, shift = gp.pl_filter(tau, lamps)
            self.assertGreaterEqual(sweep, lamps + gp.SWEEP_MORE)
            self.assertFalse(any(sweep % k == 0 for k in range(2, 20)), "no short loop runs in step")
            self.assertAlmostEqual(sweep * 2**shift * 10e-6, tau, delta=0.04 * tau)
        with self.assertRaises(gp.PanelError):
            gp.pl_filter(0.001, lamps)

    def test_the_levels_are_those_of_srgb(self):
        # IEC 61966-2-1: linear 0.5 is 188 of 255, linear 0.2140 is 128.
        v = gp.levels()
        self.assertEqual((v[0], v[55], v[128], v[255]), (0, 128, 188, 255))


if __name__ == "__main__":
    unittest.main()
