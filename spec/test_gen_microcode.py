"""Tests of gen_microcode.py (python3 -m unittest)."""

import unittest
from pathlib import Path

import gen_microcode as gm
import micro

ROOT = Path(__file__).resolve().parent.parent
ITS = ROOT / "3rdparty" / "its"

# A made-up word for the layout tests. The RAM file has 3 words (108 bits).
FIELDS = """\
.WIDTH/108
A/=<0:11>
B/=<12:35>
"""


def items(ramfile):
    a = micro.Assembler([("test", FIELDS + ".RAMFILE/" + ramfile + "\n")])
    a.assemble()
    return gm.ramfile_items(a)


class RamFile(unittest.TestCase):
    def test_items_are_packed_from_the_left(self):
        got = items("A, B, ODD PARITY<0:11,12:35>, 71/0")
        self.assertEqual(got[0], ("field", "A", 0, 12, 0))
        self.assertEqual(got[1], ("field", "B", 12, 24, 12))
        self.assertEqual(got[2], ("parity", True, ((0, 11), (12, 35)), 36))
        self.assertEqual(got[3], ("pad", 71, 37))

    def test_even_parity_and_a_one_bit_pad(self):
        got = items("A, 0, EVEN PARITY<0:10>, 94/0")
        self.assertEqual(got[1], ("pad", 1, 12))
        self.assertEqual(got[2], ("parity", False, ((0, 10),), 13))

    def test_the_source_lines(self):
        a = micro.Assembler([("test", FIELDS + ".RAMFILE/A, B, 72/0\n")])
        a.assemble()
        self.assertEqual(a.ramfile_source, "test:4")
        self.assertEqual(gm.fields(a, micro.UCODE), [("A", 0, 11, "test:2"), ("B", 12, 35, "test:3")])

    def test_rejects(self):
        cases = [
            ("A, B, ODD PARITY<0:1>, 35/0", gm.MicrocodeError, "72 bits, expected 108"),
            ("A, D, 96/0", micro.MicroError, "NOT DEFINED"),
            ("A, A, 0, B, 59/0", micro.MicroError, "CROSSES WORD BOUNDARY"),
        ]
        for text, error, msg in cases:
            with self.subTest(text=text):
                with self.assertRaisesRegex(error, msg):
                    items(text)


class Names(unittest.TestCase):
    def test_rust_names(self):
        self.assertEqual(gm.rs_ident("#"), "NUM")
        self.assertEqual(gm.rs_ident("# HIGH"), "NUM_HIGH")
        self.assertEqual(gm.rs_ident("S#"), "S_NUM")
        self.assertEqual(gm.rs_ident("FL-B"), "FL_B")
        self.assertEqual(gm.rs_ident("I.CO3"), "I_CO3")


@unittest.skipUnless((ITS / "src" / "kshack").is_dir(), "the submodule 3rdparty/its is not checked out")
class Sources(unittest.TestCase):
    def test_the_its_microcode(self):
        a = micro.assemble(ITS)
        got = gm.ramfile_items(a)
        fields = {i[1]: i for i in got if i[0] == "field"}
        # J is the next address, bits 0 to 11 (ks10, "MICROCODE FIELDS"),
        # in the third word of the RAM file.
        self.assertEqual(fields["J"][2:], (0, 12, 84))
        self.assertEqual(sum(1 for i in got if i[0] == "parity"), 2)
        ufields = gm.fields(a, micro.UCODE)
        self.assertIn(("J", 0, 11, "ks10.47:563"), ufields)
        # The dispatch ROM word has its own J, bits 12 to 23.
        self.assertIn(("J", 12, 23), [f[:3] for f in gm.fields(a, micro.DISP)])

    def test_the_package_and_the_memory_files_of_the_logic(self):
        a = micro.assemble(ITS)
        sv = gm.render_sv(a)
        # The ranges from the field definitions of ks10.47 by hand: bit b of
        # MICRO is bit 107-b; J/=<0:11>, AD/=<12:17>, DBM/=<42:44>, and the
        # J of the dispatch ROM word, <12:23> of 36 bits.
        for ident, width, rng in (("u_j", 107, "[107:96]"), ("u_ad", 107, "[95:90]"),
                                  ("u_dbm", 107, "[65:63]"), ("d_j", 35, "[23:12]")):
            with self.subTest(ident=ident):
                self.assertIn(f"{ident}(input logic [{width}:0] w);\n    return w{rng};", sv)
        # Symbols from ks10.47 by hand: DBM/MEM=6, DISP/NICOND=64.
        self.assertIn("localparam logic [2:0] U_DBM_MEM = 3'o6;", sv)
        self.assertIn("localparam logic [5:0] U_DISP_NICOND = 6'o64;", sv)
        self.assertIn("U_AD_A_MINUS_B_MINUS_25 = 6'o21;", sv)
        # The used values. No line of the sources names DBM/BYTES (value
        # 1), and the macros []_EXP and []_TIME of ks10.47 name DBM/EXP
        # (value 2).
        text = "".join(p.read_text(errors="replace") for p in (ITS / "src" / "kshack").iterdir() if p.is_file())
        self.assertNotIn("DBM/BYTES", text)
        self.assertIn("DBM/EXP", text)
        used = {name: u for name, _, _, u in gm.used_fields(a)}
        self.assertNotIn(1, used["DBM"])
        self.assertIn(2, used["DBM"])
        self.assertNotIn("J", used)
        self.assertNotIn("SCAD", used)  # in the bits of "#"
        # The memory files. D 0001 of the ITS microcode is 0001,,174002100
        # (as in emu/ks10-core-uop/src/drom.rs); the line of an address
        # with no word is 0.
        drom = gm.render_drom_mem(a).splitlines()
        self.assertEqual(len(drom), 512)
        self.assertEqual(int(drom[1], 16), 0o0001_1740_2100)
        cram = gm.render_cram_mem(a).splitlines()
        self.assertEqual(len(cram), 0o4000)
        self.assertTrue(all(len(x) == 27 for x in cram))
        empty = next(pc for pc in range(0o4000) if pc not in a.cram)
        self.assertEqual(int(cram[empty], 16), 0)
        pc = min(a.cram)
        self.assertEqual(int(cram[pc], 16), a.cram[pc])

    def test_the_header_of_the_testbenches(self):
        a = micro.assemble(ITS)
        h = gm.render_h(a)
        # From the field definitions of ks10.47 by hand: J/=<0:11>,
        # DBM/=<42:44>, #/=<90:107>.
        for ident, first, last in (("J", 0, 11), ("DBM", 42, 44), ("NUM", 90, 107)):
            with self.subTest(ident=ident):
                self.assertIn(f"#define KS10_U_{ident}_FIRST {first}\n#define KS10_U_{ident}_LAST {last}\n", h)
        self.assertIn("#define KS10_CRAM_WORDS 2048\n", h)
        # The carried bits are those of the package of the logic.
        mask = gm.ram_mask(a)
        self.assertIn(f"CRAM_CARRIED = 108'o{mask:o};", gm.render_sv(a))
        self.assertIn(f"#define KS10_CRAM_CARRIED_HIGH 0x{mask >> 64:x}ull", h)
        # J is carried; bit 81 of MICRO (between CALL and #) is not.
        self.assertTrue(mask >> (107 - 0) & 1)
        self.assertFalse(mask >> (107 - 81) & 1)
        # A field of the assembler only (AD PARITY OK, bit 108) has no line.
        self.assertNotIn("PARITY_OK", h)


class Logic(unittest.TestCase):
    def test_systemverilog_names(self):
        self.assertEqual(gm.sv_ident("A-B-.25"), "A_MINUS_B_MINUS_25")
        self.assertEqual(gm.sv_ident("-1 MS"), "MINUS_1_MS")
        self.assertEqual(gm.sv_ident("Q_Q*.5"), "Q_Q_TIMES_5")
        self.assertEqual(gm.sv_ident("AC*#"), "AC_TIMES_NUM")
        self.assertEqual(gm.sv_ident(".NOT.D.AND.A"), "NOT_D_AND_A")

    def test_ranges(self):
        self.assertEqual(gm.sv_range(0, 11, 108), "[107:96]")
        self.assertEqual(gm.sv_range(45, 45, 108), "[62]")
        self.assertEqual(gm.sv_range(0, 35, 36), "[35:0]")

    def test_used_values_of_a_made_up_microcode(self):
        src = """\
.WIDTH/108
J/=<0:11>
X/=<12:14>
W/=<15:21>
Z/=<22:23>
#/=<90:107>
Y/=<104:107>
.RAMFILE/J, X, W, 14/0, #, 54/0
.UCODE
1: J/2, X/3, Z/1
2: J/1, X/5, Y/7
"""
        a = micro.Assembler([("test", src)])
        a.assemble()
        got = {name: u for name, _, _, u in gm.used_fields(a)}
        # J and W are wider than 6 bits; Y is in the bits of "#"; the RAM
        # file does not carry Z.
        self.assertEqual(got, {"X": {3, 5}})


if __name__ == "__main__":
    unittest.main()
