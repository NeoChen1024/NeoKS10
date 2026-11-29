"""Tests of gen_capi.py (python3 -m unittest)."""

import tempfile
import unittest
from pathlib import Path

import gen_capi as gc

SMALL = """
prefix = "ks10"
[[status]]
name = "OK"
value = 0
doc = "ok"
[[status]]
name = "NULL"
value = -1
doc = "null"
[[record]]
name = "count"
doc = "n"
[[record]]
name = "ac"
count = 16
doc = "acs"
[[function]]
name = "uop_examine"
returns = "int"
args = [["const ks10_uop *", "m"], ["uint32_t", "address"], ["uint64_t *", "word"]]
doc = "read"
"""


def load(text):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "capi.toml"
        p.write_text(text)
        return gc.load(p)


class Render(unittest.TestCase):
    def test_header(self):
        h = gc.render_h(load(SMALL))
        self.assertIn("#define KS10_NULL (-1)", h)
        self.assertIn("    uint64_t ac[16];", h)
        self.assertIn("int ks10_uop_examine(const ks10_uop *m, uint32_t address, uint64_t *word);", h)

    def test_rust(self):
        rs = gc.render_rs(load(SMALL))
        self.assertIn("pub const KS10_NULL: c_int = -1;", rs)
        self.assertIn("    pub ac: [u64; 16],", rs)
        self.assertIn(
            'pub type UopExamine = unsafe extern "C" fn(*const Ks10Uop, u32, *mut u64) -> c_int;', rs
        )

    def test_a_constant_word_array(self):
        text = SMALL + ('[[function]]\nname = "uop_new_cram"\nreturns = "ks10_uop *"\n'
                        'args = [["uint64_t", "fill"], ["const uint64_t *", "words"], '
                        '["size_t", "count"]]\ndoc = "new"\n')
        data = load(text)
        self.assertIn("ks10_uop *ks10_uop_new_cram(uint64_t fill, const uint64_t *words, size_t count);",
                      gc.render_h(data))
        self.assertIn('pub type UopNewCram = unsafe extern "C" fn(u64, *const u64, usize) -> *mut Ks10Uop;',
                      gc.render_rs(data))

    def test_the_microcycle_record(self):
        text = SMALL + '[[ucycle]]\nname = "r"\ncount = 16\ndoc = "regs"\n'
        data = load(text)
        h = gc.render_h(data)
        self.assertIn("typedef struct ks10_ucycle {\n    /* regs */\n    uint64_t r[16];\n} ks10_ucycle;", h)
        rs = gc.render_rs(data)
        self.assertIn("pub struct Ks10Ucycle {\n    /// regs\n    pub r: [u64; 16],\n}", rs)
        # Without [[ucycle]], no structure.
        self.assertNotIn("ks10_ucycle {", gc.render_h(load(SMALL)))
        with self.assertRaisesRegex(gc.CapiError, "ucycle field"):
            load(text + '[[ucycle]]\nname = "r"\ndoc = "again"\n')

    def test_rejects(self):
        cases = [
            (SMALL.replace('"uint32_t", "address"', '"long", "address"'), "type"),
            (SMALL.replace("value = -1", "value = 0"), "must differ"),
            (SMALL.replace('name = "ac"', 'name = "count"'), "record field"),
        ]
        for text, msg in cases:
            with self.subTest(msg=msg):
                with self.assertRaisesRegex(gc.CapiError, msg):
                    load(text)


if __name__ == "__main__":
    unittest.main()
