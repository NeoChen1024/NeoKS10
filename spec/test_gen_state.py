"""Tests of gen_state.py (python3 -m unittest)."""

import tempfile
import unittest
from pathlib import Path

import gen_state as gs

SMALL = """
[hash]
algorithm = "fnv-1a-64"
offset_basis = 0xcbf29ce484222325
prime = 0x00000100000001b3
[[field]]
name = "ac"
kind = "word"
count = 16
doc = "acs"
source = "[microcode] x"
[[field]]
name = "level"
kind = "bits"
width = 3
doc = "a level"
source = "[microcode] y"
"""


def load(text):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "state.toml"
        p.write_text(text)
        return gs.load(p)


class TestLoad(unittest.TestCase):
    def test_small_file(self):
        d = load(SMALL)
        self.assertEqual([f["name"] for f in d["field"]], ["ac", "level"])

    def test_refuses_a_second_name(self):
        with self.assertRaises(gs.StateError):
            load(SMALL + SMALL[SMALL.index("[[field]]"):])

    def test_refuses_a_width_out_of_range(self):
        with self.assertRaises(gs.StateError):
            load(SMALL.replace("width = 3", "width = 17"))

    def test_refuses_a_width_of_a_word(self):
        with self.assertRaises(gs.StateError):
            load(SMALL.replace('count = 16', 'count = 16\nwidth = 3'))

    def test_refuses_a_source_without_a_mark(self):
        with self.assertRaises(gs.StateError):
            load(SMALL.replace('"[microcode] y"', '"ks10.47"'))

    def test_fields_of_an_implementation_come_last(self):
        imp = SMALL + """
[[field]]
name = "latch"
kind = "flag"
implementation = "ks10-core-uop"
doc = "a latch"
source = "[manual] z"
"""
        d = load(imp)
        self.assertEqual(d["field"][-1]["implementation"], "ks10-core-uop")
        rs = gs.render_rs(d, "ab" * 32)
        self.assertIn('("latch", "ks10-core-uop"),', rs)
        self.assertIn("            latch: false,", rs)
        with self.assertRaises(gs.StateError):
            load(imp.replace("ks10-core-uop", "ks10-core-soft"))
        with self.assertRaises(gs.StateError):
            load(imp + SMALL[SMALL.index("[[field]]"):].replace('"ac"', '"ac2"'))

    def test_refuses_another_hash(self):
        with self.assertRaises(gs.StateError):
            load(SMALL.replace("fnv-1a-64", "crc32"))


class TestRender(unittest.TestCase):
    def test_types_and_ranges(self):
        rs = gs.render_rs(load(SMALL), "ab" * 32)
        self.assertIn("pub ac: Vec<W36>,", rs)
        self.assertIn("pub level: u8,", rs)
        self.assertIn('("ac", 16),', rs)
        self.assertIn("u64::from(x) > 7", rs)
        self.assertIn('#[serde(with = "guest::words")]', rs)
        self.assertIn('SOURCE_SHA256: &str = "' + "ab" * 32, rs)

    def test_the_file_of_the_repository_is_current(self):
        root = Path(__file__).resolve().parent.parent
        self.assertEqual(gs.main(["--check", "--root", str(root)]), 0)


if __name__ == "__main__":
    unittest.main()
