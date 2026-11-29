"""Tests of gen_ecc.py (python3 -m unittest)."""

import tempfile
import unittest
from pathlib import Path

import gen_ecc as ge

ROOT = Path(__file__).resolve().parent.parent
KSDEFS = ROOT / "3rdparty/its/src/system/ksdefs.194"

# EK-OKS10-TM-002 Table 5-5, Correction Codes (page 5-67): the check bit
# value of each corrected data bit, as printed. A different presentation
# of the code than Figure 5-29, the source of spec/ecc.toml.
TABLE_5_5 = [
    0o111, 0o112, 0o013, 0o114, 0o015, 0o016, 0o121, 0o122, 0o023,
    0o124, 0o025, 0o026, 0o031, 0o032, 0o133, 0o034, 0o135, 0o136,
    0o141, 0o142, 0o043, 0o144, 0o045, 0o046, 0o051, 0o052, 0o153,
    0o054, 0o155, 0o056, 0o061, 0o062, 0o163, 0o064, 0o165, 0o166,
]


def load_text(text):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "ecc.toml"
        p.write_text(text)
        return ge.load(p)


SPEC = (ROOT / ge.SOURCE).read_text()


class TestTable(unittest.TestCase):
    def test_table_5_5_agrees_except_bit_29(self):
        # docs/discrepancies.md, "The correction code of data bit 29".
        codes = ge.load(ROOT / ge.SOURCE)["codes"]
        for n, (have, printed) in enumerate(zip(codes, TABLE_5_5)):
            if n == 29:
                self.assertEqual((have, printed), (0o156, 0o056))
            else:
                self.assertEqual(have, printed, f"data bit {n}")

    def test_ksdefs_agrees(self):
        data = ge.load(ROOT / ge.SOURCE)
        self.assertEqual(ge.compare_ksdefs(data, KSDEFS), [])
        self.assertEqual(len(ge.ksdefs_codes(KSDEFS)), 36 + 6)

    def test_ksdefs_finds_a_changed_row(self):
        data = ge.load(ROOT / ge.SOURCE)
        data["codes"][3], data["codes"][4] = data["codes"][4], data["codes"][3]
        self.assertEqual(len(ge.compare_ksdefs(data, KSDEFS)), 2)

    def test_each_check_bit_has_18_data_bits(self):
        for m in ge.masks(ge.load(ROOT / ge.SOURCE)):
            self.assertEqual(bin(m).count("1"), 18)

    def test_the_files_of_the_repository_are_current(self):
        self.assertEqual(ge.main(["--check", "--root", str(ROOT), "--its", "3rdparty/its"]), 0)


class TestLoad(unittest.TestCase):
    def test_refuses_an_even_row(self):
        with self.assertRaises(ge.EccError):
            load_text(SPEC.replace('"CP C10 C1",', '"C10 C1",', 1))

    def test_refuses_a_row_of_one_check_bit_only(self):
        with self.assertRaises(ge.EccError):
            load_text(SPEC.replace('"CP C10 C1",', '"C1",', 1))

    def test_refuses_a_second_row_with_the_same_code(self):
        with self.assertRaises(ge.EccError):
            load_text(SPEC.replace('"CP C10 C2",', '"CP C10 C1",', 1))

    def test_refuses_a_missing_row(self):
        with self.assertRaises(ge.EccError):
            load_text(SPEC.replace('    "CP C40 C20 C4 C2",       # 35\n', ""))

    def test_refuses_an_unknown_check_bit(self):
        with self.assertRaises(ge.EccError):
            load_text(SPEC.replace('"CP C10 C1",', '"CP C10 C8",', 1))


class TestRender(unittest.TestCase):
    def test_rust_and_sv(self):
        data = ge.load(ROOT / ge.SOURCE)
        rs, sv = ge.render_rs(data), ge.render_sv(data)
        self.assertIn("0o111, // 00", rs)
        self.assertIn("0o156, // 29", rs)
        self.assertIn("check_bits[6] = ^(d & MASK_CP);", sv)
        # C1 covers the even DEC bits: bit 35 - n of the mask for even n.
        self.assertEqual(ge.masks(data)[0], int("10" * 18, 2))


if __name__ == "__main__":
    unittest.main()
