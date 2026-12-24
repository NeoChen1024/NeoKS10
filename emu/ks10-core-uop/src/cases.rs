//! The single-instruction cases of the ITS microcode on the model: the
//! fixed cases, the random cases from fixed seeds, and the cases with flags
//! set. `tests/instructions.rs` runs them on the model and on
//! `ks10-core-soft`. The co-simulation (`tb/ks10`) and the program
//! `ks10-pl` of the archived core (archive/ucode-core) ran them on the
//! logic. This module is the one list.

use crate::alu::W40;
use crate::ucode;

/// The value of a symbol of a microword field: a register (field `A`) or
/// a workspace address (field `WORK`) of the ITS microcode.
pub fn symbol(field: &str, name: &str) -> usize {
    ucode::symbol(field, name).expect(name) as usize
}

/// The address of a tag of the ITS microcode.
pub fn label(name: &str) -> u16 {
    ucode::tag(name).expect(name)
}

/// The two fills of each test: 0 and a pattern of alternate bits.
pub const FILLS: [W40; 2] = [W40::ZERO, W40::wrap(0xA5_A5A5_A5A5)];

/// The program flags of a case: the flag of PC word bit k (DEC numbering)
/// in bit 17 - k of the left half, the form of `record::flag_half` and of
/// `ks10_uop_set_flags` **[manual]** (PRM 1982, 2.9 "Program Flags", page
/// 2-65). `ks10-core-soft` keeps its flags in the same form;
/// `tests/instructions.rs` checks that the values are equal.
pub mod flag {
    const fn pc_bit(n: u32) -> u32 {
        1 << (17 - n)
    }
    pub const AROV: u32 = pc_bit(0);
    pub const CRY0: u32 = pc_bit(1);
    pub const CRY1: u32 = pc_bit(2);
    pub const FOV: u32 = pc_bit(3);
    pub const FPD: u32 = pc_bit(4);
    pub const USER: u32 = pc_bit(5);
    pub const USERIO: u32 = pc_bit(6);
    /// Bit 8: the ITS one-proceed bit; the KS10 has no flag there.
    pub const OIP: u32 = pc_bit(8);
    pub const TRAP2: u32 = pc_bit(9);
    pub const TRAP1: u32 = pc_bit(10);
    pub const FXU: u32 = pc_bit(11);
    pub const NODIV: u32 = pc_bit(12);
    /// All flags that the KS10 has.
    pub const ALL: u32 =
        AROV | CRY0 | CRY1 | FOV | FPD | USER | USERIO | TRAP2 | TRAP1 | FXU | NODIV;
}

pub const CODE: usize = 0o1000;
pub const E: usize = 0o2000;

/// A case: the instruction word (its E is 2000, 2001 or an AC), the ACs,
/// the words at 2000 and 2001, and the program flags before the
/// instruction (in the form of [`flag`]).
#[derive(Clone)]
pub struct Case {
    pub name: String,
    pub inst: u64,
    pub ac: [u64; 16],
    pub mem: [u64; 2],
    pub flags: u32,
}

/// An instruction word: opcode, AC and E.
pub fn i(op: u64, ac: u64, e: u64) -> u64 {
    (op << 27) | (ac << 23) | e
}

pub fn acs(v: &[(usize, u64)]) -> [u64; 16] {
    let mut a = [0; 16];
    for &(k, w) in v {
        a[k] = w;
    }
    a
}

pub fn cases() -> Vec<Case> {
    const MAX: u64 = 0o377777_777777;
    const MIN: u64 = 0o400000_000000;
    const M1: u64 = 0o777777_777777;
    let e = E as u64;
    vec![
        Case {
            name: "MOVE".into(),
            inst: i(0o200, 1, e),
            ac: acs(&[]),
            mem: [0o123456_654321, 0],
            flags: 0,
        },
        Case {
            name: "MOVEI".into(),
            inst: i(0o201, 2, 0o1234),
            ac: acs(&[]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "MOVEM".into(),
            inst: i(0o202, 3, e),
            ac: acs(&[(3, 0o707070_070707)]),
            mem: [5, 0],
            flags: 0,
        },
        Case {
            name: "MOVE from an AC".into(),
            inst: i(0o200, 1, 4),
            ac: acs(&[(4, 0o4444)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "MOVEM to an AC".into(),
            inst: i(0o202, 5, 6),
            ac: acs(&[(5, 0o5555)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ADD".into(),
            inst: i(0o270, 1, e),
            ac: acs(&[(1, 5)]),
            mem: [7, 0],
            flags: 0,
        },
        Case {
            name: "ADD overflow".into(),
            inst: i(0o270, 1, e),
            ac: acs(&[(1, MAX)]),
            mem: [1, 0],
            flags: 0,
        },
        Case {
            name: "ADD carries".into(),
            inst: i(0o270, 1, e),
            ac: acs(&[(1, M1)]),
            mem: [M1, 0],
            flags: 0,
        },
        Case {
            name: "SUB".into(),
            inst: i(0o274, 1, e),
            ac: acs(&[(1, 5)]),
            mem: [7, 0],
            flags: 0,
        },
        Case {
            name: "SUB overflow".into(),
            inst: i(0o274, 1, e),
            ac: acs(&[(1, MIN)]),
            mem: [1, 0],
            flags: 0,
        },
        Case {
            name: "ADDB".into(),
            inst: i(0o273, 7, e),
            ac: acs(&[(7, 0o100)]),
            mem: [0o23, 0],
            flags: 0,
        },
        Case {
            name: "AND".into(),
            inst: i(0o404, 2, e),
            ac: acs(&[(2, 0o707070_707070)]),
            mem: [0o777000_000777, 0],
            flags: 0,
        },
        Case {
            name: "IOR".into(),
            inst: i(0o434, 2, e),
            ac: acs(&[(2, 0o700000_000007)]),
            mem: [0o000077_770000, 0],
            flags: 0,
        },
        Case {
            name: "SETZM".into(),
            inst: i(0o402, 0, e),
            ac: acs(&[]),
            mem: [M1, 0],
            flags: 0,
        },
        Case {
            name: "AOS".into(),
            inst: i(0o350, 0, e),
            ac: acs(&[]),
            mem: [41, 0],
            flags: 0,
        },
        Case {
            name: "AOS to an AC".into(),
            inst: i(0o350, 2, e),
            ac: acs(&[]),
            mem: [MAX, 0],
            flags: 0,
        },
        Case {
            name: "AOS of an AC".into(),
            inst: i(0o350, 0, 6),
            ac: acs(&[(6, 0o17)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "HRRZ".into(),
            inst: i(0o550, 1, e),
            ac: acs(&[(1, M1)]),
            mem: [0o123456_654321, 0],
            flags: 0,
        },
        Case {
            name: "HLL".into(),
            inst: i(0o500, 1, e),
            ac: acs(&[(1, 0o111111_222222)]),
            mem: [0o333333_444444, 0],
            flags: 0,
        },
        Case {
            name: "CAIE skip".into(),
            inst: i(0o302, 1, 5),
            ac: acs(&[(1, 5)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "CAIE no skip".into(),
            inst: i(0o302, 1, 5),
            ac: acs(&[(1, 6)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "SKIPL".into(),
            inst: i(0o331, 0, e),
            ac: acs(&[]),
            mem: [MIN, 0],
            flags: 0,
        },
        Case {
            name: "MOVE indexed".into(),
            inst: i(0o200, 1, e - 1) | (3 << 18),
            ac: acs(&[(3, 1)]),
            mem: [0o31, 0],
            flags: 0,
        },
        Case {
            name: "MOVE indirect".into(),
            inst: i(0o200, 1, e + 1) | (1 << 22),
            ac: acs(&[]),
            mem: [0o42, e],
            flags: 0,
        },
        Case {
            name: "IMUL".into(),
            inst: i(0o220, 1, e),
            ac: acs(&[(1, M1 - 6)]),
            mem: [9, 0],
            flags: 0,
        },
        Case {
            name: "MUL".into(),
            inst: i(0o224, 1, e),
            ac: acs(&[(1, MAX)]),
            mem: [M1 - 2, 0],
            flags: 0,
        },
        Case {
            name: "IDIV".into(),
            inst: i(0o230, 1, e),
            ac: acs(&[(1, M1 - 99)]),
            mem: [7, 0],
            flags: 0,
        },
        Case {
            name: "DIV".into(),
            inst: i(0o234, 1, e),
            ac: acs(&[(1, 3), (2, 0o12345)]),
            mem: [0o1000, 0],
            flags: 0,
        },
        Case {
            name: "ASH left".into(),
            inst: i(0o240, 1, 3),
            ac: acs(&[(1, M1 - 4)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASH right".into(),
            inst: i(0o240, 1, 0o777775),
            ac: acs(&[(1, M1 - 0o100)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASH overflow".into(),
            inst: i(0o240, 1, 2),
            ac: acs(&[(1, 0o200000_000001)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASH overflow at the last step".into(),
            inst: i(0o240, 1, 2),
            ac: acs(&[(1, 0o100000_000001)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASH overflow by one place".into(),
            inst: i(0o240, 1, 1),
            ac: acs(&[(1, 0o200000_000000)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASH by 0".into(),
            inst: i(0o240, 1, 0),
            ac: acs(&[(1, 0o200000_000001)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASHC left".into(),
            inst: i(0o244, 1, 4),
            ac: acs(&[(1, 0o000001_234567), (2, 0o400000_000123)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "LSH left".into(),
            inst: i(0o242, 1, 3),
            ac: acs(&[(1, 0o700000_000007)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "LSH by 40".into(),
            inst: i(0o242, 1, 0o50),
            ac: acs(&[(1, M1)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "LSH by -40".into(),
            inst: i(0o242, 1, 0o777730),
            ac: acs(&[(1, M1)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ROT right".into(),
            inst: i(0o241, 1, 0o777775),
            ac: acs(&[(1, 0o700000_000001)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ASHC".into(),
            inst: i(0o244, 1, 0o777776),
            ac: acs(&[(1, M1), (2, 0o12)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "LSH".into(),
            inst: i(0o242, 1, 0o777774),
            ac: acs(&[(1, M1)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "ROT".into(),
            inst: i(0o241, 1, 5),
            ac: acs(&[(1, 0o700000_000001)]),
            mem: [0, 0],
            flags: 0,
        },
        // The test instructions dispatch on TXXX (DROM bit 9 and AD=0).
        Case {
            name: "TLNE skip".into(),
            inst: i(0o603, 1, 0o400000),
            ac: acs(&[(1, 0o377777_000000)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "TLNE no skip".into(),
            inst: i(0o603, 1, 0o400000),
            ac: acs(&[(1, MIN)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "TRNN skip".into(),
            inst: i(0o606, 1, 0o17),
            ac: acs(&[(1, 5)]),
            mem: [0, 0],
            flags: 0,
        },
        Case {
            name: "TDZA".into(),
            inst: i(0o634, 1, e),
            ac: acs(&[(1, M1)]),
            mem: [0o707070_070707, 0],
            flags: 0,
        },
        Case {
            name: "TSON".into(),
            inst: i(0o677, 1, e),
            ac: acs(&[(1, 0o000777_000000)]),
            mem: [0o000001_000777, 0],
            flags: 0,
        },
        // Bytes 1 to 4 of five 7-bit bytes: the byte insertion of DBM
        // (SPEC 1 to 4), and a 6-bit byte at P = 1 for the byte dispatch.
        Case {
            name: "DPB of a 7-bit byte 1".into(),
            inst: i(0o137, 1, e),
            ac: acs(&[(1, 0o177)]),
            mem: [0o350700_002001, 0o123456_765432],
            flags: 0,
        },
        Case {
            name: "DPB of a 7-bit byte 2".into(),
            inst: i(0o137, 1, e),
            ac: acs(&[(1, 0o125)]),
            mem: [0o260700_002001, 0o123456_765432],
            flags: 0,
        },
        Case {
            name: "DPB of a 7-bit byte 3".into(),
            inst: i(0o137, 1, e),
            ac: acs(&[(1, 0o152)]),
            mem: [0o170700_002001, 0o123456_765432],
            flags: 0,
        },
        Case {
            name: "DPB of a 7-bit byte 4".into(),
            inst: i(0o137, 1, e),
            ac: acs(&[(1, 0o177)]),
            mem: [0o100700_002001, 0],
            flags: 0,
        },
        Case {
            name: "LDB of a 6-bit byte at P 1".into(),
            inst: i(0o135, 1, e),
            ac: acs(&[]),
            mem: [0o010600_002001, 0o123456_765432],
            flags: 0,
        },
    ]
}

/// Left shifts with ASH and ASHC from a fixed seed: the count and the
/// operands are random, and the top bits of the operand copy the sign for a
/// random number of places, so that the last lost bit varies. Each step of
/// the microcode tests the overflow (simple, `ASH36 LEFT`, `ASHCL`).
pub fn random_shifts() -> Vec<Case> {
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let word = |next: &mut dyn FnMut() -> u64| {
        let w = next() & 0o777777_777777;
        let keep = next() % 36;
        let sign = w >> 35;
        let top = !((1u64 << (35 - keep)) - 1) & 0o777777_777777;
        if sign == 1 { w | top } else { w & !top }
    };
    let mut v = Vec::new();
    for k in 0..48 {
        let ashc = k % 2 == 1;
        let n = 1 + next() % if ashc { 80 } else { 40 };
        let (a, b) = (word(&mut next), next() & 0o777777_777777);
        let op = if ashc { 0o244 } else { 0o240 };
        v.push(Case {
            name: format!(
                "{} {a:012o} {b:012o} by {n}",
                if ashc { "ASHC" } else { "ASH" }
            ),
            inst: i(op, 1, n),
            ac: acs(&[(1, a), (2, b)]),
            mem: [0, 0],
            flags: 0,
        });
    }
    v
}

/// Floating point instructions on random normalized numbers. A third of
/// the exponents are near 0 or 377, so that the results overflow and
/// underflow (`SPEC/EXPTST`: Overflow, Floating Overflow, Floating
/// Underflow, Trap 1).
pub fn random_floats() -> Vec<Case> {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let float = |next: &mut dyn FnMut() -> u64| {
        let exp = match next() % 3 {
            0 => next() % 12,
            1 => 0o377 - next() % 12,
            _ => next() % 0o400,
        };
        let w = exp << 27 | 1 << 26 | (next() & 0o377777777);
        if next() & 1 == 0 {
            w
        } else {
            w.wrapping_neg() & 0o777777_777777
        }
    };
    // Single: FAD, FADR, FSB, FSBR, FMP, FMPR, FDV, FDVR, FIX, FIXR,
    // FSC. Double: DFAD, DFSB, DFMP, DFDV.
    let single = [
        0o140, 0o144, 0o150, 0o154, 0o160, 0o164, 0o170, 0o174, 0o122, 0o126, 0o132,
    ];
    let double = [0o110, 0o111, 0o112, 0o113];
    let mut v = Vec::new();
    for k in 0..120 {
        let (a, b) = (float(&mut next), float(&mut next));
        let (lo_a, lo_b) = (next() & 0o377777_777777, next() & 0o377777_777777);
        let (op, ac, mem, inst) = if k % 3 == 2 {
            let op = double[(next() % 4) as usize];
            (
                (op),
                acs(&[(1, a), (2, lo_a)]),
                [b, lo_b],
                i(op, 1, E as u64),
            )
        } else {
            let op = single[(next() % 11) as usize];
            // FSC: E is the scale, -200 to 177.
            let e = if op == 0o132 {
                (next() % 0o400).wrapping_sub(0o200) & 0o777777
            } else {
                E as u64
            };
            (op, acs(&[(1, a)]), [b, 0], i(op, 1, e))
        };
        v.push(Case {
            name: format!(
                "{op:o} {:012o} {:012o} {:012o} {:012o}",
                ac[1], ac[2], mem[0], mem[1]
            ),
            inst,
            ac,
            mem,
            flags: 0,
        });
    }
    v
}

/// DMUL on random double words, with high words of 0 or -1 now and then:
/// the four calls of QMULT set Overflow, Carry 0 and Carry 1 from their
/// partial products (simple, QMULT). The first two cases are those of
/// docs/unknowns.md.
pub fn random_dmuls() -> Vec<Case> {
    let mut x: u64 = 0xd1b5_4a32_d192_ed03;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x & 0o777777_777777
    };
    let mut ops = vec![
        [0o777777_777777, 2, 0o377777_777777, 0o123456_654321],
        [0o400000_000000, 0, 0o400000_000000, 0],
    ];
    for _ in 0..40 {
        let mut w = [next(), next(), next(), next()];
        for h in [0, 2] {
            if next() % 3 == 0 {
                w[h] = if next() & 1 == 0 { 0 } else { 0o777777_777777 };
            }
        }
        ops.push(w);
    }
    ops.into_iter()
        .map(|w| Case {
            name: format!(
                "DMUL {:012o} {:012o} by {:012o} {:012o}",
                w[0], w[1], w[2], w[3]
            ),
            inst: i(0o116, 1, E as u64),
            ac: acs(&[(1, w[0]), (2, w[1])]),
            mem: [w[2], w[3]],
            flags: 0,
        })
        .collect()
}

/// A case of [`flag_cases`]: name, instruction, ACs, and the words at 2000
/// and 2001.
pub type Base = (&'static str, u64, Vec<(usize, u64)>, [u64; 2]);

/// Instructions that start with flags set. Each word with `SPEC/FLAGS`
/// loads Trap 1 and Trap 2 (DPE9 E60, E78): `AD FLAGS`, `SET AROV`, `SET
/// PDL OV`, `NO DIVIDE` and `JFCL FLAGS` (ks10, "MACROS -- PC FLAGS";
/// simple). The cases start with the two trap flags, and with all flags
/// of executive mode except FPD.
pub fn flag_cases() -> Vec<Case> {
    use flag as F;
    const MAX: u64 = 0o377777_777777;
    const M1: u64 = 0o777777_777777;
    const MIN: u64 = 0o400000_000000;
    let e = E as u64;
    let traps = F::TRAP1 | F::TRAP2;
    let all = F::ALL & !(F::USER | F::USERIO | F::FPD | F::OIP);
    let base: Vec<Base> = vec![
        ("MOVE", i(0o200, 1, e), vec![], [5, 0]),
        ("MOVN", i(0o210, 1, e), vec![], [5, 0]),
        (
            "MOVM of a negative number",
            i(0o214, 1, e),
            vec![],
            [M1 - 4, 0],
        ),
        ("MOVM of a positive number", i(0o214, 1, e), vec![], [5, 0]),
        ("ADD", i(0o270, 1, e), vec![(1, 1)], [1, 0]),
        ("ADD with overflow", i(0o270, 1, e), vec![(1, MAX)], [1, 0]),
        ("SUB", i(0o274, 1, e), vec![(1, 7)], [2, 0]),
        ("AOS", i(0o350, 1, e), vec![], [6, 0]),
        ("AOJ", i(0o340, 1, e), vec![(1, 6)], [0, 0]),
        ("SOJ", i(0o360, 1, e), vec![(1, 6)], [0, 0]),
        ("SOS", i(0o370, 1, e), vec![], [6, 0]),
        ("IMUL", i(0o220, 1, e), vec![(1, 3)], [5, 0]),
        ("IMUL with overflow", i(0o220, 1, e), vec![(1, MAX)], [2, 0]),
        ("MUL", i(0o224, 1, e), vec![(1, 3)], [5, 0]),
        ("IDIV", i(0o230, 1, e), vec![(1, 7)], [2, 0]),
        ("IDIV by 0", i(0o230, 1, e), vec![(1, 7)], [0, 0]),
        (
            "DIV, quotient too big",
            i(0o234, 1, e),
            vec![(1, 1), (2, 0)],
            [1, 0],
        ),
        ("DADD", i(0o114, 1, e), vec![(1, 0), (2, 1)], [0, 1]),
        ("DMOVN, low word not 0", i(0o121, 1, e), vec![], [0, 5]),
        ("DMOVN of 5,,5", i(0o121, 1, e), vec![], [5, 5]),
        ("DMOVN, high word -1", i(0o121, 1, e), vec![], [M1, 5]),
        (
            "DMOVN, high word 400000,,0",
            i(0o121, 1, e),
            vec![],
            [MIN, 5],
        ),
        (
            "DMOVNM, low word not 0",
            i(0o125, 1, e),
            vec![(1, 7), (2, 5)],
            [0, 0],
        ),
        ("DMOVN, low word 0", i(0o121, 1, e), vec![], [5, 0]),
        ("JFCL 0,", i(0o255, 0, e), vec![], [0, 0]),
        ("JFCL 17,", i(0o255, 0o17, e), vec![], [0, 0]),
        ("JFCL 4,", i(0o255, 4, e), vec![], [0, 0]),
        ("PUSH", i(0o261, 1, e), vec![(1, 0o000001_002000)], [0, 0]),
        (
            "PUSH with overflow",
            i(0o261, 1, e),
            vec![(1, 0o777777_002000)],
            [0, 0],
        ),
        (
            "POP with overflow",
            i(0o262, 1, e + 1),
            vec![(1, 0o000000_002000)],
            [3, 0],
        ),
        ("ADJSP with overflow", i(0o105, 1, 1), vec![(1, M1)], [0, 0]),
        ("ASH by 1", i(0o240, 1, 1), vec![(1, 1)], [0, 0]),
        ("ASH by 0", i(0o240, 1, 0), vec![(1, 1)], [0, 0]),
        ("ROT", i(0o241, 1, 5), vec![(1, 1)], [0, 0]),
        ("SETZ", i(0o400, 1, 0), vec![(1, 1)], [0, 0]),
        ("AOBJN", i(0o253, 1, e), vec![(1, M1)], [0, 0]),
        ("DMOVE", i(0o120, 1, e), vec![], [1, 2]),
        ("PUSHJ", i(0o260, 1, e), vec![(1, 0o000001_002000)], [0, 0]),
        // Byte pointers at 2000: P,S,,2001 (bits 0-5, 6-11, 18-35).
        (
            "LDB",
            i(0o135, 1, e),
            vec![],
            [0o220600_002001, 0o123456_765432],
        ),
        (
            "DPB",
            i(0o137, 1, e),
            vec![(1, 0o77)],
            [0o220600_002001, 0o123456_765432],
        ),
        (
            "ILDB",
            i(0o134, 1, e),
            vec![],
            [0o220600_002001, 0o123456_765432],
        ),
        (
            "IDPB",
            i(0o136, 1, e),
            vec![(1, 0o77)],
            [0o220600_002001, 0o123456_765432],
        ),
        (
            "DPB of a 7-bit byte 5, bit 35 set",
            i(0o137, 1, e),
            vec![(1, 0o177)],
            [0o010700_002001, 0o000000_000001],
        ),
        (
            "ILDB of a 7-bit byte",
            i(0o134, 1, e),
            vec![],
            [0o440700_002001, 0o101_102_103_104],
        ),
        (
            "JFFO",
            i(0o243, 1, 0o1777),
            vec![(1, 0o000040_000000)],
            [0, 0],
        ),
        ("JSR", i(0o264, 0, e), vec![], [0, 0]),
        ("JSP", i(0o265, 1, e), vec![], [0, 0]),
        ("DMUL", i(0o116, 1, e), vec![(1, 0), (2, 3)], [0, 5]),
        // EXP TEST loads Trap 1, Overflow, Floating Overflow and Floating
        // Underflow (DPE9 E209): without an overflow it clears Trap 1.
        (
            "FAD",
            i(0o140, 1, e),
            vec![(1, 0o201400_000000)],
            [0o202400_000000, 0],
        ),
        (
            "FMP with an underflow",
            i(0o160, 1, e),
            vec![(1, 0o001400_000000)],
            [0o001400_000000, 0],
        ),
        (
            "FMP with an overflow",
            i(0o160, 1, e),
            vec![(1, 0o377400_000000)],
            [0o377400_000000, 0],
        ),
        (
            "DFAD",
            i(0o110, 1, e),
            vec![(1, 0o201400_000000), (2, 0)],
            [0o202400_000000, 0],
        ),
        (
            "DMUL of large numbers",
            i(0o116, 1, e),
            vec![(1, MAX), (2, MAX)],
            [MAX, MAX],
        ),
    ];
    let mut v = Vec::new();
    for (f, fname) in [(traps, "the traps"), (all, "all flags")] {
        for (name, inst, ac, mem) in &base {
            v.push(Case {
                name: format!("{name}, with {fname}"),
                inst: *inst,
                ac: acs(ac),
                mem: *mem,
                flags: f,
            });
        }
    }
    // Overflow from an earlier instruction, with the trap flags clear: the
    // case dmul-trap-old-overflow of spec/impldef.toml, which the fills
    // above do not separate (the fill "all flags" sets Trap 1 too).
    v.push(Case {
        name: "DMUL, with Overflow only".into(),
        inst: i(0o116, 1, e),
        ac: acs(&[(1, 0), (2, 3)]),
        mem: [0, 5],
        flags: F::AROV,
    });
    v
}

/// Cases for words of the microcode that the lists above do not run, so
/// that the co-simulation of the logic (archive/ucode-core/tb/ks10) compares them. Each
/// group names the words of the listing (build/microcode/mcr.262) and the
/// part of the logic that only these words use.
pub fn coverage_cases() -> Vec<Case> {
    use flag as F;
    const M1: u64 = 0o777777_777777;
    const MIN: u64 = 0o400000_000000;
    let e = E as u64;
    // A negative count in E: E is 18 bits, the count is bits 18 and 28-35.
    let minus = |n: u64| 0o777777 & (0o1000000 - n);
    let c = |name: &str, inst: u64, ac: &[(usize, u64)], mem: [u64; 2], flags: u32| Case {
        name: name.into(),
        inst,
        ac: acs(ac),
        mem,
        flags,
    };
    let rot = [(1, 0o400000_000001), (2, 0o600000_000003)];
    vec![
        // Shift style 7 (ROTC) in both directions: F 02 into Q 37 on a left
        // shift, Q 37 into F 02 on a right shift **[microcode]** (simple.42,
        // ROTCL, ROTCR, CIRCLA, CIRCRA).
        c("ROTC left by 1", i(0o245, 1, 1), &rot, [0, 0], 0),
        c("ROTC left by 3", i(0o245, 1, 3), &rot, [0, 0], 0),
        c("ROTC right by 1", i(0o245, 1, minus(1)), &rot, [0, 0], 0),
        c("ROTC right by 3", i(0o245, 1, minus(3)), &rot, [0, 0], 0),
        c("CIRC left by 1", i(0o247, 1, 1), &rot, [0, 0], 0),
        c("CIRC right by 3", i(0o247, 1, minus(3)), &rot, [0, 0], 0),
        // Shift style 5 on a right shift with F 01 set: LSHC with a negative
        // count and a negative AC **[microcode]** (simple.42, LSHCR).
        c(
            "LSHC right by 1, negative AC",
            i(0o246, 1, minus(1)),
            &[(1, MIN), (2, 0)],
            [0, 0],
            0,
        ),
        c(
            "LSHC right by 3, negative AC",
            i(0o246, 1, minus(3)),
            &[(1, 0o525252_525252), (2, 0o123)],
            [0, 0],
            0,
        ),
        // DDIV: the words with MULTI PREC of a negative divisor, a negative
        // quotient and a negative remainder **[microcode]** (simple.42,
        // DDIV to DDIV9).
        c(
            "DDIV 100 by 7",
            i(0o117, 1, e),
            &[(1, 0), (2, 0), (3, 0), (4, 0o100)],
            [0, 7],
            0,
        ),
        c(
            "DDIV -100 by 7",
            i(0o117, 1, e),
            &[(1, M1), (2, M1), (3, M1), (4, M1 - 0o77)],
            [0, 7],
            0,
        ),
        c(
            "DDIV -100 by -7",
            i(0o117, 1, e),
            &[(1, M1), (2, M1), (3, M1), (4, M1 - 0o77)],
            [M1, M1 - 6],
            0,
        ),
        c(
            "DDIV 100 by -7",
            i(0o117, 1, e),
            &[(1, 0), (2, 0), (3, 0), (4, 0o100)],
            [M1, M1 - 6],
            0,
        ),
        // Different sources for the two halves (LSRC, RSRC)
        // **[microcode]** (simple.42, HLLZ, HLLO, HRRO, XCT1, SFM).
        // RDTIME is in [`cosim_only_cases`].
        c("HLLZ", i(0o510, 1, e), &[(1, M1)], [0o123456_654321, 0], 0),
        c("HLLO", i(0o520, 1, e), &[], [0o123456_654321, 0], 0),
        c("HRRO", i(0o561, 1, e), &[], [0o123456_654321, 0], 0),
        c(
            "XCT of MOVEI",
            i(0o256, 0, e),
            &[],
            [i(0o201, 1, 0o1234), 0],
            0,
        ),
        c(
            "SFM",
            i(0o254, 0o14, e),
            &[],
            [0, 0],
            F::AROV | F::CRY1 | F::FOV,
        ),
        // A right shift of Q with the left half held **[microcode]**
        // (simple.42, BLTBU1), and its inverse.
        c(
            "BLTBU of one word",
            i(0o716, 1, e + 1),
            &[(1, (e << 18) | (e + 1))],
            [0o123456_765432, 0],
            0,
        ),
        c(
            "BLTUB of one word",
            i(0o717, 1, e + 1),
            &[(1, (e << 18) | (e + 1))],
            [0o123456_765432, 0],
            0,
        ),
    ]
}

/// DDIV from a fixed seed, with the signs of the dividend and the divisor
/// mixed, and quotients that fit. The words with MULTI PREC take the
/// carry of the low word of the word before them **[microcode]**
/// (simple.42, DDIV to DDIV9), so the first cases have a low word 0: a
/// quotient of -2^35, and a remainder of -2^35.
pub fn random_ddivs() -> Vec<Case> {
    // A number as N words of 35 bits, each with the sign in bit 0 (the
    // form that DDIV writes; it ignores the sign of the low words).
    fn words<const N: usize>(mut v: i128) -> [u64; N] {
        let sign = if v < 0 { 1u64 << 35 } else { 0 };
        let mut w = [0; N];
        for k in (0..N).rev() {
            w[k] = sign | (v & ((1 << 35) - 1)) as u64;
            v >>= 35;
        }
        w
    }
    let octal = |v: i128| format!("{}{:o}", if v < 0 { "-" } else { "" }, v.unsigned_abs());
    let mut x: u64 = 0x6a09_e667_f3bc_c908;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let two35: i128 = 1 << 35;
    // (dividend, divisor)
    let mut ops: Vec<(i128, i128)> = vec![(-(7 * two35 + 3), 7), (-(16 * two35), 3 * two35)];
    for k in 0..24 {
        let d = (next() & ((1 << (1 + next() % 60)) - 1)) as i128 + 1;
        let q = (next() & ((1 << (1 + next() % 50)) - 1)) as i128;
        let r = (next() as i128) % d;
        let (sd, sv) = (k & 1 == 1, k & 2 == 2);
        let v = q * d + r;
        ops.push((if sv { -v } else { v }, if sd { -d } else { d }));
    }
    ops.into_iter()
        .map(|(v, d)| {
            let a: [u64; 4] = words(v);
            let m: [u64; 2] = words(d);
            Case {
                name: format!("DDIV {} by {} (octal)", octal(v), octal(d)),
                inst: i(0o117, 1, E as u64),
                ac: acs(&[(1, a[0]), (2, a[1]), (3, a[2]), (4, a[3])]),
                mem: m,
                flags: 0,
            }
        })
        .collect()
}

/// Cases for the co-simulation only. RDTIME (LSRC 4, RSRC 5)
/// **[microcode]** (inout.50, RDTIME): its result depends on the time base,
/// and the time base of `ks10-core-soft` is a convention of its own
/// (docs/microcode-model.md, "The time base"). So `tests/instructions.rs`
/// does not compare it; the co-simulation compares the logic with the
/// model at each microcycle.
pub fn cosim_only_cases() -> Vec<Case> {
    vec![Case {
        name: "RDTIME".into(),
        inst: i(0o702, 4, E as u64),
        ac: acs(&[]),
        mem: [0, 0],
        flags: 0,
    }]
}

/// The doorbell case: the doorbell of the 8080, which the load of APR flag
/// 25 gives when it rises. WRAPR (700200) with E 012000 sets the APR flags
/// of E bits 24 to 31 (E bit 23, "SET ANY FLAGS"), here flag 25, the
/// interrupt of the 8080 **[microcode]** (inout.50, WRAPR, WRAPR2: "TURN
/// OFF INTERRUPT 8080" after the load). The fill a5a5a5a5a5 sets the flag
/// at power on, so the case runs after the master reset of
/// archive/ucode-core/docs/pl-core.md, decision 37, which clears the APR flags. In the
/// co-simulation it is a normal case since step R2e2: the core stops with
/// DOORBELL in the microcycle in which the model sets the flag
/// (`cosim_cases` writes it as a `reset_case` line). `ks10-pl cases` runs
/// it after a master reset at the end of the normal cases since step R2e3
/// (archive/ucode-core/docs/pl-core.md, decision 50).
pub fn scope_cases() -> Vec<Case> {
    vec![Case {
        name: "WRAPR doorbell".into(),
        inst: i(0o700, 4, 0o012000),
        ac: acs(&[]),
        mem: [0, 0],
        flags: 0,
    }]
}

/// The case that must end as NOT RUN in the co-simulation (archive/ucode-core/docs/pl-core.md,
/// decision 50): an I/O read of controller 0 at an address other than the
/// console register (bit 19) and the memory status register (100000), at
/// which the model stops (`ks10_machine::bus::read`). IORD (712) takes the
/// address 0,,100 from E **[microcode]** (inout.50, "ITS IO
/// INSTRUCTIONS": IORD and IOWR take the address from E).
pub fn not_run_cases() -> Vec<Case> {
    vec![Case {
        name: "IORD of controller 0, address 100".into(),
        inst: i(0o712, 1, E as u64),
        ac: acs(&[]),
        mem: [0o100, 0],
        flags: 0,
    }]
}

/// A program case: words of main memory, a start address and program
/// flags. The console starts it with CONTINUE and RUN, and it runs until
/// the halt loop, from the halt instruction at `halt` (halt code 1,
/// **[microcode]** ks10, `HALT=1`). `check` lists the words that the
/// co-simulation and `ks10-pl` compare after the halt, with the halt code
/// and PC at 0 and 1. The programs are for the co-simulation and for
/// `ks10-pl` (archive/ucode-core/docs/pl-core.md, steps R2c and R2d): paging, nonexistent
/// memory and the I/O instructions.
#[derive(Clone)]
pub struct Program {
    pub name: String,
    pub words: Vec<(usize, u64)>,
    pub start: usize,
    pub flags: u32,
    pub halt: usize,
    pub check: Vec<usize>,
}

/// The program cases of steps R2c and R2d, for the ITS microcode.
///
/// - "ITS paging": the ITS page refill of a user program. LDBR4 and LDBR1
///   load the pointers to the page maps of the exec low and the user low
///   half, each with a sweep of the page table (VMA SWEEP: both halves);
///   WREBR 20000 sets PAGE EN with EBR 0 **[microcode]** (inout, `LDBR1`,
///   `LDBR4`, `WREBR`, `SWEEP`). The exec map at 3100 maps the ITS pages 0
///   to 3 (words 0 to 7777) to themselves, read and write. The user map at
///   3000 maps ITS page 0 (words 0 to 1777) to page 3 read only, and page 1
///   to page 2 read and write **[microcode]** (itspag, "ITS page table
///   entry", `PFMAP`, `GOTDBR`, `PTWTST`). JRSTF enters user mode at 100,
///   which reads word 2000 (4000 physical), adds 1, writes it to 2001, and
///   writes 1777: a page that is read only. That page fail traps through
///   the words 440 to 442 of the EBR (itspag, `PFTRAP1`): the page fail
///   word goes to 440, the PC to 441, and the new PC 1010 is a HALT.
/// - "NXM in the halt status block": WRHSB sets the halt status block at
///   2000000, the first word above the 512 Ki words of
///   `ks10_machine::MEMORY_WORDS`: a nonexistent word for each size of
///   main memory (inout.50, WRHSB, WRTHSB). The
///   HALT then writes the block there: NXM ERR and a page fail (inout,
///   `HALTED`, `DUMP`; itspag, `PFD`, code 5, `HARD`), which traps through
///   440 to 442 to a second WRHSB of 500 and a HALT.
///
/// The I/O programs of step R2d (archive/ucode-core/docs/pl-core.md, decision 34) use the
/// ITS I/O instructions (inout.50, "ITS IO INSTRUCTIONS": IORDI and IOWRI
/// address adapter 3, IORDQ and IOWRQ adapter 1, IORD and IOWR take the
/// address from E). Their results go to memory with MOVEM.
/// - "ITS I/O instructions": the status register of adapter 3 (UBASTA), the
///   word count register of the disk RH11 on adapter 1 with word and byte
///   cycles, and the memory status register 0,,100000 (ksdefs, KSECCS): a
///   read, a write and a read.
/// - "I/O cycles with no device": IORDI and IOWRI of 3,,100. No controller
///   answers, I/O LATCH stays 0, and IOWAIT goes to IOW5 and the page fail
///   %PFNXI (inout, `IOW5`; itspag, `HARD`), through 440 to 442.
/// - "a read of the console register": IORD of 0,,200000 (the console
///   instruction register, M8616-0-CSL4 rev C, E90, E106). Without I/O DATA
///   CYCLE of the 8080 (register 114) the answer does not set I/O LATCH,
///   so IOWAIT also ends in %PFNXI.
/// - "a program interrupt with a WRU cycle": WRPI requests level 1 with the
///   level and the system on (ks10, `PI.REQ`, `PI.TCN`, `PI.TSN`). The
///   interrupt reads the WRU bits; no adapter requests, so the instruction
///   comes from EBR + 40 + 2n (inout, `PI10`), with EBR 0 (WREBR 0): JSR
///   1200 at 42 stores the PC of the `JRST .` loop at 1002 and jumps to the
///   HALT at 1201.
pub fn programs() -> Vec<Program> {
    let user = u64::from(flag::USER) << 18;
    let half = |l: u64, r: u64| l << 18 | r;
    let paging = Program {
        name: "ITS paging: a user program with page refills and a page fail trap".into(),
        words: vec![
            (0o1000, i(0o702, 0o13, 0o3100)),        // LDBR4 3100
            (0o1001, i(0o702, 0o10, 0o3000)),        // LDBR1 3000
            (0o1002, i(0o701, 4, 0o20000)),          // WREBR 20000: PAGE EN
            (0o1003, i(0o254, 2, 0o1004) | 1 << 22), // JRSTF @1004
            (0o1004, user | 0o100),                  // USER,,100
            (0o1010, i(0o254, 4, 0o1010)),           // HALT 1010
            (0o440, 0),
            (0o441, 0),
            (0o442, 0o1010), // the new PC of a page fail
            (0o3000, half(0o200003, 0o600002)),
            (0o3100, half(0o600000, 0o600001)),
            (0o3101, half(0o600002, 0o600003)),
            (0o4000, 0o123),
            (0o4001, 0),
            (0o6100, i(0o200, 1, 0o2000)), // MOVE 1,2000
            (0o6101, i(0o271, 1, 1)),      // ADDI 1,1
            (0o6102, i(0o202, 1, 0o2001)), // MOVEM 1,2001
            (0o6103, i(0o202, 1, 0o1777)), // MOVEM 1,1777: read only
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1010,
        check: vec![0o440, 0o441, 0o3000, 0o3100, 0o3101, 0o4000, 0o4001, 0o7777],
    };
    let nxm = Program {
        name: "NXM in the halt status block".into(),
        words: vec![
            (0o1000, i(0o702, 0o16, 0o1002)), // WRHSB 1002
            (0o1001, i(0o254, 4, 0o1001)),    // HALT 1001
            (0o1002, 0o2000000),
            (0o1003, i(0o702, 0o16, 0o1005)), // WRHSB 1005
            (0o1004, i(0o254, 4, 0o1004)),    // HALT 1004
            (0o1005, 0o500),
            (0o440, 0),
            (0o441, 0),
            (0o442, 0o1003), // the new PC of a page fail
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1004,
        check: (0o440..0o443).chain(0o500..0o520).collect(),
    };
    let sta = u64::from(ks10_machine::devregs::uba::STA);
    let wc = u64::from(ks10_machine::devregs::DISK.base) + 0o2;
    let mut io_words = vec![
        (0o1000, i(0o201, 1, 0o13)),     // MOVEI 1,13
        (0o1001, i(0o714, 1, sta)),      // IOWRI 1,UBASTA
        (0o1002, i(0o710, 2, sta)),      // IORDI 2,UBASTA
        (0o1003, i(0o201, 3, 0o123456)), // MOVEI 3,123456
        (0o1004, i(0o715, 3, wc)),       // IOWRQ 3,WC
        (0o1005, i(0o711, 4, wc)),       // IORDQ 4,WC
        (0o1006, i(0o201, 5, 0o201)),    // MOVEI 5,201
        (0o1007, i(0o725, 5, wc + 1)),   // IOWRBQ 5,WC+1
        (0o1010, i(0o711, 6, wc)),       // IORDQ 6,WC
        (0o1011, i(0o721, 7, wc + 1)),   // IORDBQ 7,WC+1
        (0o1012, i(0o721, 8, wc)),       // IORDBQ 10,WC
        (0o1013, i(0o712, 9, 0o1101)),   // IORD 11,1101: KSECCS
        (0o1014, i(0o200, 10, 0o1102)),  // MOVE 12,1102
        (0o1015, i(0o713, 10, 0o1101)),  // IOWR 12,1101
        (0o1016, i(0o712, 11, 0o1101)),  // IORD 13,1101
        (0o1101, 0o100000),
        (0o1102, 0o040_000_000_001),
    ];
    // MOVEM n,1120+n for the ACs 1 to 13.
    for n in 1..=11u64 {
        io_words.push((0o1016 + n as usize, i(0o202, n, 0o1120 + n)));
    }
    io_words.push((0o1032, i(0o254, 4, 0o1032))); // HALT 1032
    let io = Program {
        name: "ITS I/O instructions: an adapter, the disk RH11, the memory status register".into(),
        words: io_words,
        start: 0o1000,
        flags: 0,
        halt: 0o1032,
        check: (0o1121..0o1134).collect(),
    };
    let no_device = Program {
        name: "I/O cycles with no device page-fail with %PFNXI".into(),
        words: vec![
            (0o1000, i(0o710, 1, 0o100)),  // IORDI 1,100
            (0o1001, i(0o254, 4, 0o1001)), // HALT 1001
            (0o1004, i(0o200, 2, 0o440)),  // MOVE 2,440
            (0o1005, i(0o202, 2, 0o1100)), // MOVEM 2,1100
            (0o1006, i(0o201, 3, 0o1012)), // MOVEI 3,1012
            (0o1007, i(0o202, 3, 0o442)),  // MOVEM 3,442
            (0o1010, i(0o714, 1, 0o100)),  // IOWRI 1,100
            (0o1011, i(0o254, 4, 0o1011)), // HALT 1011
            (0o1012, i(0o254, 4, 0o1012)), // HALT 1012
            (0o440, 0),
            (0o441, 0),
            (0o442, 0o1004), // the new PC of a page fail
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1012,
        check: vec![0o440, 0o441, 0o442, 0o1100],
    };
    let console = Program {
        name: "a read of the console register without I/O DATA CYCLE".into(),
        words: vec![
            (0o1000, i(0o712, 1, 0o1100)), // IORD 1,1100
            (0o1001, i(0o254, 4, 0o1001)), // HALT 1001
            (0o1010, i(0o254, 4, 0o1010)), // HALT 1010
            (0o1100, 0o200000),
            (0o440, 0),
            (0o441, 0),
            (0o442, 0o1010), // the new PC of a page fail
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1010,
        check: vec![0o440, 0o441],
    };
    let wru = Program {
        name: "a program interrupt with a WRU cycle".into(),
        words: vec![
            (0o1000, i(0o701, 4, 0)),         // WREBR 0
            (0o1001, i(0o700, 0o14, 0o6300)), // WRPI: REQ, TCN, TSN, level 1
            (0o1002, i(0o254, 0, 0o1002)),    // JRST 1002
            (0o42, i(0o264, 0, 0o1200)),      // JSR 1200
            (0o1200, 0),
            (0o1201, i(0o254, 4, 0o1201)), // HALT 1201
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1201,
        check: vec![0o1200],
    };
    vec![paging, nxm, io, no_device, console, wru]
}

/// The device programs of step R2e (archive/ucode-core/docs/pl-core.md, decision 54,
/// "Verification", "The device side"), for the ITS microcode. They are not
/// in [`programs`]: the core of step R2d has no device stop, so
/// `tb_ks10` runs them from step R2e2 and `ks10-pl` from step R2e3.
///
/// Each program first clears the APR flags and the PI system, because the
/// state at power on depends on the fill: WRAPR 67760 disables and clears
/// the flags 24 to 31 with PI assignment 0, and WRPI 10000 clears the PI
/// system (ksrefRev4, WRAPR; ks10, `PI.CLR`). The two Unibus programs set
/// EBR 0 (WREBR 0), the low PI level 3 of adapter 3 in UBASTA (ksdefs,
/// %UBPIL: the level of BR5 and BR4), and turn on level 3 and the PI
/// system (WRPI 2220: `PI.TCN`, `PI.TSN`, level 3). The CH11 and the DZ11
/// are on adapter 3 with BR5 (spec/devices.toml, `chaos` and `dz0`;
/// its.1652, UBAIIT). A vectored interrupt takes the WRU bit of the
/// adapter, then the vector cycle, and executes the instruction at the
/// address in EPT + 100 + adapter plus the vector divided by 4; it must be
/// a JSR (inout.50, `PI10`, `VECINT`, `PIJSR`). So word 103 holds the
/// pointer to a table.
/// - "CH11 transmit interrupts": a CSR write of TCL and TEN (440). TCL
///   sets TDN (ch11.defs1: %CATCL "CLEAR THE TRANSMITTER, MAKING IT
///   READY", and at WBF "FIRST WAIT FOR TDONE. (OR SET IT VIA CSR)"), so
///   the program does not depend on the state of TDN at reset. TEN is
///   the transmit interrupt enable (%CATEN "XMT INT ENB"), and with TDN
///   it requests an interrupt at the I/O write. ITS sets TEN after it
///   queues a packet (chaos.292, CHAXMT, "ENABLE TRANSMIT-DONE
///   INTERRUPT"); that an idle transmitter with TDN then interrupts at
///   once is an inference [estimate] from that use. The vector is 270
///   (its.1652, UBAIIT), so the JSR 1200 is at 1400 + 56. The handler
///   writes a word to WBF, which starts a new message and clears TDN,
///   reads XMT, which starts the transmission and gives the host number
///   (ch11.defs1), and dismisses with JEN. When the transmission is done, TDN sets and the
///   CH11 requests again: a deadline stop that changes the requests. The
///   second interrupt halts at 1202.
/// - "DZ11 transmit interrupt": MSE, then line 0 in TCR: the scanner sets
///   TRDY with TLINE 0. A CSR write of MSE and TIE then requests the
///   transmitter interrupt (EK-DZ110-UG-002, 3.3.7, Table 3-1 bits 14
///   and 15). The vector is 344, the transmitter vector of 340 (its.1652,
///   UBAIIT), so the JSR 1200 is at 1500 + 71; 1500 + 70 has a JSR to a
///   HALT for the receiver vector. The handler counts, reads CSR and
///   dismisses. The main program runs a loop of 100 and halts at 1016.
/// - "CTY output": 501 (code 1 with "A") in word 33, then the doorbell
///   WRAPR 12000 (set flag 25, 80INT), then a loop until word 33 is 0,
///   RDAPR 1100 and HALT (ksdefs, "8080 communication area"; hcore.m80,
///   CTYONLY and TTOCOM). Word 35, the KLINIK output, is 0: the 8080
///   serves a KLINIK word first and then not word 33 (hcore.m80, CHRRDY).
pub fn device_programs() -> Vec<Program> {
    let sta = u64::from(ks10_machine::devregs::uba::STA);
    let chaos = u64::from(ks10_machine::devregs::CHAOS.base);
    let dz = u64::from(ks10_machine::devregs::DZ0.base);
    use ks10_machine::devregs::{ch11, dz11};
    // The start of the two Unibus programs, at 1000 to 1004.
    let unibus = |rest: &[(usize, u64)]| {
        let mut v = vec![
            (0o1000, i(0o700, 4, 0o67760)),    // WRAPR 67760
            (0o1001, i(0o700, 0o14, 0o10000)), // WRPI 10000: clear
            (0o1002, i(0o701, 4, 0)),          // WREBR 0
            (0o1003, i(0o201, 1, 3)),          // MOVEI 1,3
            (0o1004, i(0o714, 1, sta)),        // IOWRI 1,UBASTA: PIL 3
            (0o1005, i(0o700, 0o14, 0o2220)),  // WRPI 2220
        ];
        v.extend_from_slice(rest);
        v
    };
    let jen = i(0o254, 0o12, 0o1200) | 1 << 22; // JEN @1200
    let ch = Program {
        name: "CH11 transmit interrupts".into(),
        words: unibus(&[
            (0o1006, i(0o201, 2, ch11::csr::TCL | ch11::csr::TEN)), // MOVEI 2,TCL+TEN
            (0o1007, i(0o714, 2, chaos + u64::from(ch11::CSR))),    // IOWRI 2,CSR
            (0o1010, i(0o254, 0, 0o1010)),                          // JRST .
            (0o103, 0o1400),
            (0o1456, i(0o264, 0, 0o1200)), // JSR 1200: vector 270
            (0o1200, 0),
            (0o1201, i(0o332, 0, 0o1300)), // SKIPE 1300
            (0o1202, i(0o254, 4, 0o1202)), // HALT 1202
            (0o1203, i(0o476, 0, 0o1300)), // SETOM 1300
            (0o1204, i(0o201, 3, 1)),      // MOVEI 3,1
            (0o1205, i(0o714, 3, chaos + u64::from(ch11::MYN))), // IOWRI 3,WBF
            (0o1206, i(0o710, 4, chaos + u64::from(ch11::XMT))), // IORDI 4,XMT
            (0o1207, i(0o202, 4, 0o1301)), // MOVEM 4,1301
            (0o1210, jen),
            (0o1300, 0),
            (0o1301, 0),
        ]),
        start: 0o1000,
        flags: 0,
        halt: 0o1202,
        check: vec![0o1200, 0o1300, 0o1301],
    };
    let tie_mse = dz11::csr::TIE | dz11::csr::MSE;
    let dzp = Program {
        name: "DZ11 transmit interrupt".into(),
        words: unibus(&[
            (0o1006, i(0o201, 2, dz11::csr::MSE)),            // MOVEI 2,MSE
            (0o1007, i(0o714, 2, dz + u64::from(dz11::CSR))), // IOWRI 2,CSR
            (0o1010, i(0o201, 3, 1)),                         // MOVEI 3,1: line 0
            (0o1011, i(0o714, 3, dz + u64::from(dz11::TCR))), // IOWRI 3,TCR
            (0o1012, i(0o201, 2, tie_mse)),                   // MOVEI 2,TIE+MSE
            (0o1013, i(0o714, 2, dz + u64::from(dz11::CSR))), // IOWRI 2,CSR
            (0o1014, i(0o201, 6, 0o100)),                     // MOVEI 6,100
            (0o1015, i(0o367, 6, 0o1015)),                    // SOJG 6,.
            (0o1016, i(0o254, 4, 0o1016)),                    // HALT 1016
            (0o103, 0o1500),
            (0o1570, i(0o264, 0, 0o1210)), // JSR 1210: vector 340
            (0o1571, i(0o264, 0, 0o1200)), // JSR 1200: vector 344
            (0o1200, 0),
            (0o1201, i(0o350, 0, 0o1300)), // AOS 1300
            (0o1202, i(0o710, 5, dz + u64::from(dz11::CSR))), // IORDI 5,CSR
            (0o1203, i(0o202, 5, 0o1301)), // MOVEM 5,1301
            (0o1204, jen),
            (0o1210, 0),
            (0o1211, i(0o254, 4, 0o1211)), // HALT 1211
            (0o1300, 0),
            (0o1301, 0),
        ]),
        start: 0o1000,
        flags: 0,
        halt: 0o1016,
        check: vec![0o1200, 0o1210, 0o1300, 0o1301],
    };
    let cty = Program {
        name: "CTY output".into(),
        words: vec![
            (0o1000, i(0o700, 4, 0o67760)), // WRAPR 67760
            (0o1001, i(0o201, 1, 0o501)),   // MOVEI 1,501: "A"
            (0o1002, i(0o202, 1, 0o33)),    // MOVEM 1,33
            (0o1003, i(0o700, 4, 0o12000)), // WRAPR 12000: 80INT
            (0o1004, i(0o332, 0, 0o33)),    // SKIPE 33
            (0o1005, i(0o254, 0, 0o1004)),  // JRST 1004
            (0o1006, i(0o700, 5, 0o1100)),  // RDAPR 1100
            (0o1007, i(0o254, 4, 0o1007)),  // HALT 1007
            (0o33, 0),
            (0o35, 0),
            (0o1100, 0),
        ],
        start: 0o1000,
        flags: 0,
        halt: 0o1007,
        check: vec![0o33, 0o35, 0o1100],
    };
    vec![ch, dzp, cty]
}

pub fn all_cases() -> Vec<Case> {
    let mut v = cases();
    v.extend(random_shifts());
    v.extend(random_floats());
    v.extend(random_dmuls());
    v.extend(flag_cases());
    v.extend(coverage_cases());
    v.extend(random_ddivs());
    v
}
