//! `ks10-cosim`: random programs on the pipelined core in Verilator, with
//! `ks10-core-soft` as the reference (docs/core.md, "The comparison").
//!
//! Usage: `ks10-cosim TB_CORE [--seed S] [--records N] [--form-1]`. With
//! --form-1, TB_CORE has the core without the bypass and without the fetch of
//! PC+1 at a jump, and the test of the clocks does not run. `ks10-cosim
//! TB_CORE --diag PASSES` runs the DEC diagnostics (diag.rs). Each word of the
//! memory is a random instruction, and a case starts at a random PC with
//! random ACs. `ks10-core-soft` compares each record. If the core stops at
//! an instruction that the logic does not have, `ks10-core-soft` does it
//! and gives the core the result, as the PS does on the board. Some cases end
//! with a reset at a random clock. At the end, the state and the memory must
//! be equal.

mod bench;
mod diag;
mod follow;

use std::collections::BTreeMap;

use ks10_core_soft::Machine;
use ks10_core_soft::flags::Flags;
use pdp10::instructions as ins;
use pdp10::{Half, W36};

use bench::{Bench, Cause, Run};

/// splitmix64, so that a seed gives the same case on each host.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// An address near `at`, in the ACs, in a small window, or anywhere.
    fn address(&mut self, at: u32) -> u64 {
        match self.below(16) {
            0..=4 => self.below(16),
            5..=9 => u64::from(at) + self.below(17) + (1 << 18) - 8,
            10..=13 => WINDOW + self.below(16),
            _ => self.next(),
        }
    }

    /// A word for an AC: an address, a small number, a boundary, or random.
    fn word(&mut self, at: u32) -> W36 {
        W36::wrap(match self.below(8) {
            0 | 1 => self.address(at) & 0o777777,
            2 => EDGES[self.below(8) as usize],
            3 => self.below(64),
            4 => (1u64 << 36) - 1 - self.below(64),
            _ => self.next(),
        })
    }

    /// An instruction for the address `at`.
    fn instruction(&mut self, at: u32) -> W36 {
        let op = match self.below(43) {
            0..=3 => 0o200 + self.below(16),
            4 | 5 => 0o240 + self.below(8),
            6 => [0o250, 0o252, 0o253, 0o254, 0o255, 0o264, 0o265, 0o266][self.below(8) as usize],
            7 => ON_THE_PS[self.below(ON_THE_PS.len() as u64) as usize],
            8..=10 => 0o270 + self.below(8),
            11..=17 => 0o300 + self.below(64),
            18..=20 => 0o400 + self.below(64),
            21..=23 => 0o500 + self.below(64),
            24..=26 => 0o600 + self.below(64),
            27..=29 => 0o133 + self.below(5),
            30..=32 => 0o260 + self.below(4),
            33 | 34 => 0o220 + self.below(16),
            35..=37 => {
                [0o105, 0o114, 0o115, 0o120, 0o121, 0o124, 0o125, 0o267][self.below(8) as usize]
            }
            38 | 39 => 0o256,
            _ => FLOAT[self.below(FLOAT.len() as u64) as usize],
        };
        // JRST with another AC field is not in the logic. IBP with one is
        // ADJBP, for the PS.
        let ac = match op {
            0o254 => 0,
            0o133 if self.below(4) != 0 => 0,
            _ => self.few(),
        };
        let index = if self.below(3) == 0 { self.few() } else { 0 };
        let indirect = u64::from(self.below(16) == 0);
        let y = if op & 0o770 == 0o240 {
            self.below(200) + (1 << 18) - 100
        } else {
            self.address(at)
        };
        W36::wrap(op << 27 | ac << 23 | indirect << 22 | index << 18 | y & 0o777777)
    }

    /// An AC, often one of the first ones: then the instructions depend on
    /// each other.
    fn few(&mut self) -> u64 {
        if self.below(3) == 0 {
            self.below(16)
        } else {
            self.below(4)
        }
    }
}

/// Numbers at which an overflow, a carry or a sign changes.
const EDGES: [u64; 8] = [
    0,
    1,
    0o777777_777777,
    0o400000_000000,
    0o377777_777777,
    0o777777_000000,
    0o400000_000001,
    0o777777_777776,
];

/// The addresses that many instructions use.
const WINDOW: u64 = 0o4000;

/// Opcodes that the logic does not have and that `ks10-core-soft` does for
/// it: they change only the ACs, the flags and the memory at virtual
/// addresses. ADJBP is one more.
const ON_THE_PS: [u64; 2] = [0o116, 0o117];

fn on_the_ps(w: W36) -> bool {
    let op = w.field(0, 8);
    ON_THE_PS.contains(&op) || op == 0o133 && w.field(9, 12) != 0
}

/// The instructions of the logic (docs/core.md, "What is built").
fn in_logic(op: u64) -> bool {
    FLOAT.contains(&op)
        || matches!(op, 0o105 | 0o114 | 0o115 | 0o120 | 0o121 | 0o124 | 0o125 | 0o133..=0o137 | 0o200..=0o256 | 0o260..=0o677)
}

#[derive(Default)]
struct Counts {
    records: u64,
    /// The records of the runs with a stop, and their clocks.
    all: (u64, u64),
    /// The same without waits of the memory.
    fast: (u64, u64),
    cases: u64,
    on_the_ps: u64,
    resets: u64,
    endless: u64,
    opcodes: BTreeMap<u64, u64>,
}

/// Start a case: new instructions around a random PC, new ACs and flags.
fn new_case(rng: &mut Rng, m: &mut Machine, b: &mut Bench) -> Result<(), String> {
    let pc = if rng.below(8) == 0 {
        rng.below(16)
    } else {
        rng.below((1 << 18) - 128) + 64
    };
    for a in pc.saturating_sub(32).max(16)..pc + 64 {
        let w = rng.instruction(a as u32);
        m.mem.set(a as usize, w);
        b.memory(a as u32, w)?;
    }
    for k in 0..16 {
        m.ac[k] = if pc < 16 {
            rng.instruction(k as u32)
        } else {
            rng.word(pc as u32)
        };
        b.ac(k, m.ac[k])?;
    }
    if pc >= 16 {
        match rng.below(8) {
            0 => block(rng, m, b, pc as u32)?,
            1 => numbers(rng, m, b, pc as u32)?,
            2 | 3 => floats(rng, m, b, pc as u32)?,
            _ => {}
        }
    }
    m.pc = Half::wrap(pc);
    b.pc(m.pc)?;
    m.flags = Flags(rng.next() as u32 & Flags::ALL & !(Flags::USER | Flags::USERIO | Flags::OIP));
    b.flags(m.flags.0)
}

/// Make the first instruction a BLT of a short block: often from the word
/// before the destination, or near it, and often over the ACs or the program.
fn block(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    let half = |v: u64| Half::wrap(v & 0o777777);
    let to = rng.address(pc) & 0o777777;
    let from = match rng.below(4) {
        0 => to + (1 << 18) - 1,
        1 => to + (1 << 18) - 4 + rng.below(8),
        _ => rng.address(pc),
    };
    let ac = rng.few();
    m.ac[ac as usize] = W36::from_halves(half(from), half(to));
    b.ac(ac as usize, m.ac[ac as usize])?;
    let end = (to + (1 << 18) - 2 + rng.below(20)) & 0o777777;
    // An end on the other side of address 0 can be a long block.
    let end = if end.abs_diff(to) > 18 { to } else { end };
    let w = W36::wrap(0o251 << 27 | ac << 23 | end);
    m.mem.set(pc as usize, w);
    b.memory(pc, w)
}

/// The floating point instructions.
const FLOAT: [u64; 36] = [
    0o110, 0o111, 0o112, 0o113, 0o122, 0o126, 0o127, 0o132, 0o140, 0o142, 0o143, 0o144, 0o145,
    0o146, 0o147, 0o150, 0o152, 0o153, 0o154, 0o155, 0o156, 0o157, 0o160, 0o162, 0o163, 0o164,
    0o165, 0o166, 0o167, 0o170, 0o172, 0o173, 0o174, 0o175, 0o176, 0o177,
];

/// Make the first 6 instructions floating point instructions, each with its
/// own operands. The exponents are near each other, or at the ends of the
/// range. Some fractions are not normalized, and some have only a few bits.
fn floats(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    let mut put = |a: u32, w: W36| {
        m.mem.set(a as usize, w);
        b.memory(a, w)
    };
    let mut ac = [W36::ZERO; 12];
    for k in 0..6 {
        let exponent = match rng.below(4) {
            0 => rng.below(4) + 254,
            1 => rng.below(4),
            _ => 64 + rng.below(128),
        };
        let mut number = || {
            let e = match rng.below(4) {
                0 => rng.next(),
                1 => exponent + rng.below(80),
                _ => exponent + rng.below(5) + 254,
            } & 0o377;
            let top = 1 << 61;
            let f = match rng.below(11) {
                0 => top,
                1 => 2 * top - 1,
                2 => top | rng.below(4) << rng.below(60),
                3 => top | rng.next() >> 3 & !((1 << 35) - 1),
                4 | 5 => rng.next() >> (2 + rng.below(63)),
                6 => 0,
                7 => 1 << rng.below(62),
                _ => top | rng.next() >> 3,
            };
            let x = u128::from(e) << 62 | u128::from(f);
            let x = if rng.below(2) == 0 {
                x
            } else {
                x.wrapping_neg()
            };
            let high = (x >> 35) as u64 & ((1 << 36) - 1);
            [W36::wrap(high), W36::wrap(x as u64 & ((1 << 35) - 1))]
        };
        let (x, y) = (number(), number());
        ac[2 * k..2 * k + 2].copy_from_slice(&x);
        let a = WINDOW as u32 + 2 * k as u32;
        put(a, y[0])?;
        put(a + 1, y[1])?;
        let op = FLOAT[rng.below(FLOAT.len() as u64) as usize];
        let e = match op {
            0o132 => rng.below(600) + (1 << 18) - 300,
            _ if op & 0o147 == 0o145 => y[0].get() >> 18,
            _ => u64::from(a),
        };
        put(
            pc + k as u32,
            W36::wrap(op << 27 | (k as u64) << 24 | e & 0o777777),
        )?;
    }
    for (k, w) in ac.into_iter().enumerate() {
        m.ac[k] = w;
        b.ac(k, w)?;
    }
    Ok(())
}

/// Make the first instruction one of the functions with two words or with the
/// unit of the long functions, with operands from [`EDGES`].
fn numbers(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    let op = match rng.below(8) {
        0..=4 => 0o220 + rng.below(16),
        5 => 0o240 + rng.below(8),
        _ => [0o114, 0o115, 0o121, 0o125][rng.below(4) as usize],
    };
    let mut number = || match rng.below(8) {
        0 => W36::wrap(rng.next()),
        _ => W36::wrap(EDGES[rng.below(8) as usize]),
    };
    for k in 0..2 {
        m.ac[k] = number();
        b.ac(k, m.ac[k])?;
        let a = WINDOW as u32 + k as u32;
        m.mem.set(a as usize, number());
        b.memory(a, m.mem[a as usize])?;
    }
    let e = match op {
        0o240..=0o247 => rng.below(200) + (1 << 18) - 100,
        _ if op & 0o763 == 0o221 => rng.below(3), // the immediate mode
        _ => WINDOW,
    };
    let w = W36::wrap(op << 27 | e & 0o777777);
    m.mem.set(pc as usize, w);
    b.memory(pc, w)
}

fn run(tb: &str, seed: u64, records: u64, form_1: bool) -> Result<Counts, String> {
    let mut rng = Rng(seed);
    let mut b = Bench::new(tb, seed)?;
    if !form_1 {
        clocks(&mut b)?;
    }
    let mut m = Machine::new();
    m.debug.log_refs(true);
    for a in 16..1u32 << 18 {
        let w = rng.instruction(a);
        m.mem.set(a as usize, w);
        b.memory(a, w)?;
    }
    let mut n = Counts::default();
    let mut out = Run::default();
    while n.records < records {
        n.cases += 1;
        new_case(&mut rng, &mut m, &mut b)?;
        let wait = match rng.below(4) {
            0 | 1 => (0, 0),
            2 => (64, 64),
            _ => (rng.below(256) as u32, rng.below(256) as u32),
        };
        // Some cases end with a reset in the program.
        let reset = rng.below(8) == 0;
        let mut left = 200;
        while left > 0 {
            let max = if reset { 1 + rng.below(300) } else { 1_000_000 };
            let cause = b.go(1 + rng.below(left), wait, max, &mut out)?;
            for r in &out.records {
                follow::follow(&mut m, r)
                    .map_err(|e| format!("case {}, record {}: {e}", n.cases, n.records))?;
                n.records += 1;
                *n.opcodes.entry(r.word.field(0, 8)).or_default() += 1;
            }
            let done = out.records.len() as u64;
            if cause != Cause::Time {
                n.all.0 += done;
                n.all.1 += out.clocks;
                if wait == (0, 0) {
                    n.fast.0 += done;
                    n.fast.1 += out.clocks;
                }
            }
            left = left.saturating_sub(done + 1);
            match cause {
                Cause::Request => continue,
                Cause::Time if reset => {
                    n.resets += 1;
                    if let Some(r) = &out.divided {
                        follow::divided(&mut m, r);
                    }
                    // Go on at once, so that what the reset leaves in a
                    // unit can reach the next instructions.
                    let (ac, pc, flags) = b.state()?;
                    if (ac, pc, flags) != (m.ac, m.pc, m.flags.0 & Flags::ALL) {
                        break;
                    }
                    continue;
                }
                Cause::Time => {
                    n.endless += 1;
                    let mem = follow::endless(&mut m, out.divided.take())
                        .map_err(|e| format!("case {}, record {}: {e}", n.cases, n.records))?;
                    for (a, w) in mem {
                        b.memory(a, w)?;
                    }
                }
                Cause::Instruction => {
                    if !on_the_ps(follow::instruction(&mut m)?) {
                        break;
                    }
                    // ADJBP is not complete in `ks10-core-soft` either.
                    let Ok(mem) = follow::for_the_core(&mut m) else {
                        break;
                    };
                    n.on_the_ps += 1;
                    for (a, w) in mem {
                        b.memory(a, w)?;
                    }
                }
            }
            for k in 0..16 {
                b.ac(k, m.ac[k])?;
            }
            b.pc(m.pc)?;
            b.flags(m.flags.0 & Flags::ALL)?;
            if cause == Cause::Time {
                break;
            }
        }
        let (ac, pc, flags) = b.state()?;
        // A reset can come between the two AC writes of one instruction.
        let differ = (0..16).filter(|&k| ac[k] != m.ac[k]).count();
        if (pc, flags) != (m.pc, m.flags.0 & Flags::ALL) || differ > usize::from(reset) {
            let core: Vec<_> = ac.iter().map(|w| w.halves_text()).collect();
            let here: Vec<_> = m.ac.iter().map(|w| w.halves_text()).collect();
            return Err(format!(
                "case {}: the state at the stop differs: {pc} {flags:o} {core:?} in the core, {} {:o} {here:?} here",
                n.cases,
                m.pc,
                m.flags.0 & Flags::ALL
            ));
        }
    }
    for (a, w) in b.dump()?.into_iter().enumerate().skip(16) {
        if w != m.mem[a] {
            return Err(format!("the word at {a:o} differs at the end"));
        }
    }
    Ok(n)
}

/// Short programs and the clocks between their instructions, by hand from the
/// diagram of the stages (docs/core.md, "Waits and bypasses", form 2). An
/// instruction in D at clock 0 is in A at 1, M at 2, X at 3 and W at 4.
///
/// The comparison of the results does not see a wait that is not necessary;
/// this test does.
fn clocks(b: &mut Bench) -> Result<(), String> {
    const NEXT: u64 = 1;
    /// D after W of the writer of the AC, without a bypass.
    const AFTER_W: u64 = 5;
    /// The address adder in A after X of the writer of the AC.
    const TO_ADDRESS: u64 = 3;
    /// An operand that the writer has only in W.
    const LATE: u64 = 2;
    /// F after X of the jump or the skip, then D.
    const AFTER_X: u64 = 5;
    /// F after D of the jump.
    const AFTER_D: u64 = 2;
    /// D after X of a pass that gives D something.
    const PASS: u64 = 4;
    const NOP: u64 = 0o300000_000000; // CAI
    // The memory for the operands. AC 17 is 2100, AC 16 is
    // 200000,,0, and the other ACs are 0.
    let data: [(u32, u64); 7] = [
        (0o2000, 0o2001),
        (0o2001, NOP),
        (0o2002, 0o300600_002000), // a byte pointer
        (0o2100, 0o1002),
        (0o2003, 0),
        (0o2006, 0o202600_000000), // 3.0
        (0o2007, 0),
    ];
    for (a, w) in data {
        b.memory(a, W36::wrap(w))?;
    }
    let programs: &[(&str, &[u64], &[u64])] = &[
        (
            "the ACs of the operands do not wait",
            &[
                0o201040_000005, // MOVEI 1,5
                0o271040_000001, // ADDI 1,1
                0o202040_002003, // MOVEM 1,2003
                0o270140_000001, // ADD 3,1
                0o271140_000001, // ADDI 3,1
                0o270200_000003, // ADD 4,3
                0o271300_000001, // ADDI 6,1
            ],
            &[NEXT, NEXT, NEXT, NEXT, NEXT, NEXT],
        ),
        (
            "an index register: MOVEI 1,5 / MOVE 2,2000(1)",
            &[0o201040_000005, 0o200101_002000],
            &[TO_ADDRESS],
        ),
        (
            "the same with a CAI between them",
            &[0o201040_000005, NOP, 0o200101_002000],
            &[NEXT, TO_ADDRESS - 1],
        ),
        (
            "an AC that a store writes: MOVEM 1,2 / MOVE 5,2",
            &[0o202040_000002, 0o200240_000002],
            &[LATE],
        ),
        (
            "the same with MOVE 3,4 between them",
            &[0o202040_000002, 0o200140_000004, 0o200240_000002],
            &[NEXT, NEXT],
        ),
        (
            "two writes: MOVEI 0,0 / ADDB 1,2 / MOVEI 3,0",
            &[0o201000_000000, 0o273040_000002, 0o201140_000000],
            &[NEXT + 1, NEXT],
        ),
        (
            "the E of an indexed store can be the index: MOVEM 1,2000(7) / MOVE 3,2000(6)",
            &[0o202047_002000, 0o200146_002000],
            &[NEXT + 1],
        ),
        (
            "two double words need the AC file: MOVEI 1,5 / DMOVEM 1,2004",
            &[0o201040_000005, 0o124040_002004],
            &[AFTER_W + 1],
        ),
        (
            "a jump to Y: JRST 1001",
            &[0o254000_001001, 0o201040_000005],
            &[AFTER_D],
        ),
        (
            "a jump with an index register: JRST 1001(1)",
            &[0o254001_001001, 0o201040_000005],
            &[AFTER_X],
        ),
        (
            "the low digits of a store are not an AC: MOVEM 1,2003 / MOVE 2,2000(3)",
            &[0o202040_002003, 0o200103_002000],
            &[NEXT],
        ),
        (
            "PUSHJ 17,1002 waits for its pointer, and the fetch does not",
            &[0o201740_002100, 0o260740_001002, NOP],
            &[TO_ADDRESS, NEXT],
        ),
        (
            "JSR 1002, which goes to the word after its store",
            &[NOP, 0o264000_001002, NOP, NOP],
            &[NEXT, AFTER_X, NEXT],
        ),
        (
            "a skip that does not skip: CAIE 1,777777, then CAI (it never skips)",
            &[0o302040_777777, NOP, 0o201040_000005],
            &[NEXT, NEXT],
        ),
        (
            "a skip that skips the first CAI: CAIE 1,0",
            &[0o302040_000000, NOP],
            &[AFTER_X],
        ),
        (
            "a load after a store of the same word: MOVEM 1,2005 / MOVE 2,2005",
            &[0o202040_002005, 0o200100_002005],
            &[LATE],
        ),
        (
            "the same with a CAI between them",
            &[0o202040_002005, NOP, 0o200100_002005],
            &[NEXT, NEXT],
        ),
        (
            "PUSH 17,2000 two times: the second one waits for the pointer",
            &[NOP, 0o261740_002000, 0o261740_002000],
            &[NEXT + 1, TO_ADDRESS],
        ),
        (
            "a flag, and an instruction that reads it: ADDI 1,1 / JFCL 17,",
            &[0o271040_000001, 0o255740_001000],
            &[NEXT],
        ),
        ("MOVE 1,@2000", &[NOP, 0o200060_002000], &[NEXT + PASS]),
        ("XCT 2001", &[NOP, 0o256000_002001], &[NEXT + PASS]),
        ("PUSH 17,2000", &[NOP, 0o261740_002000], &[NEXT + 1]),
        ("POP 17,2003", &[NOP, 0o262740_002003], &[NEXT + 1]),
        (
            "PUSHJ 17,1003",
            &[NOP, 0o260740_001002, NOP],
            &[NEXT, AFTER_D],
        ),
        (
            "PUSHJ 17,1002(1)",
            &[NOP, 0o260741_001002, NOP],
            &[NEXT + 1, AFTER_X],
        ),
        ("POPJ 17,", &[NOP, 0o263740_000000, NOP], &[NEXT, AFTER_X]),
        (
            "JRA 1,1002",
            &[NOP, 0o267040_001002, NOP],
            &[NEXT + PASS, AFTER_X],
        ),
        ("LDB 1,2002", &[NOP, 0o135040_002002], &[NEXT + PASS]),
        ("IDPB 1,2002", &[NOP, 0o136040_002002], &[NEXT + PASS]),
        ("IBP 2002", &[NOP, 0o133000_002002], &[NEXT]),
        (
            // The addresses, the AC, and a read and a write for each word.
            "BLT 1,3 with AC 1 = 0: 4 words",
            &[NOP, 0o251040_000003],
            &[NEXT + 2 * PASS + 2 * 4 - 1],
        ),
        (
            // One read, and then only the writes.
            "BLT 17,2107 from the word before: 8 words",
            &[0o505740_002077, 0o251740_002107],
            &[NEXT + 2 * PASS + 1 + 8 - 1],
        ),
        ("DMOVE 1,2000", &[NOP, 0o120040_002000], &[NEXT + 3]),
        ("DADD 1,2000", &[NOP, 0o114040_002000], &[NEXT + 3]),
        ("DMOVEM 1,2004", &[NOP, 0o124040_002004], &[NEXT + 1]),
        ("LSHC 1,7", &[NOP, 0o246040_000007], &[NEXT + 2]),
        // The unit starts after X. The product is there after 4 clocks, in
        // time for M of the pass of the result.
        ("IMULI 1,3", &[NOP, 0o221040_000003], &[NEXT + PASS + 2]),
        ("MULI 1,3", &[NOP, 0o225040_000003], &[NEXT + PASS + 3]),
        // 2 clocks more, then 18 steps for a dividend with a 1 in its first
        // 6 bits. Each 6 zeros before the first 1 take one clock, not 3. If
        // they are the last steps, D gets the end 2 clocks later.
        (
            "IDIVI 16,3",
            &[NOP, 0o231700_000003],
            &[NEXT + PASS + 2 + 18],
        ),
        (
            "IDIVI 17,3 with 11 bits in AC 17",
            &[NOP, 0o231740_000003],
            &[NEXT + PASS + 2 + 4 + 6],
        ),
        (
            "DIVI 1,3 of 0",
            &[NOP, 0o235040_000003],
            &[NEXT + 1 + PASS + 2 + 6 + 2],
        ),
        // The alignment and the sum come before D can go on.
        ("FADR 1,2006", &[NOP, 0o144040_002006], &[NEXT + PASS + 2]),
        ("FSC 17,3", &[NOP, 0o132740_000003], &[NEXT + PASS + 2]),
        ("FIX 1,2006", &[NOP, 0o122040_002006], &[NEXT + PASS + 2]),
        ("FMPR 1,2006", &[NOP, 0o164040_002006], &[NEXT + PASS + 3]),
        // The magnitudes, the compare, 14 steps, the sign, the sum.
        (
            "FDVR 17,2006",
            &[NOP, 0o174740_002006],
            &[NEXT + PASS + 2 + 14 + 2],
        ),
        (
            "FDVR 17,2003: no result",
            &[NOP, 0o174740_002003],
            &[NEXT + PASS + 3],
        ),
        (
            "DFAD 1,2006",
            &[NOP, 0o110040_002006],
            &[NEXT + 1 + PASS + 2 + 1],
        ),
        (
            "DFMP 1,2006",
            &[NOP, 0o112040_002006],
            &[NEXT + 1 + PASS + 3 + 1],
        ),
        (
            "DFDV 16,2006",
            &[NOP, 0o113700_002006],
            &[NEXT + 1 + PASS + 2 + 32 + 2 + 1],
        ),
        (
            "IDIVI 1,0: no result",
            &[NOP, 0o231040_000000],
            &[NEXT + PASS + 2],
        ),
        ("ASHC 1,7", &[NOP, 0o244040_000007], &[NEXT + 1 + PASS + 7]),
    ];
    let mut out = Run::default();
    for &(name, program, want) in programs {
        for (k, &w) in program.iter().enumerate() {
            b.memory(0o1000 + k as u32, W36::wrap(w))?;
        }
        // The words after the program do not change its clocks.
        for k in program.len()..program.len() + 8 {
            b.memory(0o1000 + k as u32, W36::wrap(NOP))?;
        }
        for k in 0..16 {
            b.ac(
                k,
                W36::wrap(match k {
                    14 => 0o200000_000000,
                    15 => 0o2100,
                    _ => 0,
                }),
            )?;
        }
        b.pc(Half::wrap(0o1000))?;
        b.go(program.len() as u64, (0, 0), 1000, &mut out)?;
        let list = &out.records;
        let words = list.iter().take(program.len()).map(|r| r.word.get());
        if !words.eq(program.iter().copied()) {
            return Err(format!("\"{name}\": the core does not run the program"));
        }
        let at: Vec<u64> = list.iter().take(program.len()).map(|r| r.clock).collect();
        let got: Vec<u64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        if got != want {
            return Err(format!("clocks of \"{name}\": {got:?}, expected {want:?}"));
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: ks10-cosim TB_CORE [--seed S] [--records N] [--form-1], or ks10-cosim TB_CORE --diag PASSES";
    let tb = args.next().ok_or(usage)?;
    let (mut seed, mut records, mut form_1) = (1, 200_000, false);
    while let Some(a) = args.next() {
        if a == "--diag" {
            let passes = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
            return diag::all(&tb, passes);
        }
        if a == "--form-1" {
            form_1 = true;
            continue;
        }
        let v = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
        match a.as_str() {
            "--seed" => seed = v,
            "--records" => records = v,
            _ => return Err(usage.into()),
        }
    }
    let n = run(&tb, seed, records, form_1).map_err(|e| format!("FAIL, seed {seed}: {e}"))?;
    let missing: Vec<_> = (0..0o1000u64)
        .filter(|&op| in_logic(op) && !n.opcodes.contains_key(&op))
        .map(|op| ins::OPS[op as usize].name)
        .collect();
    println!(
        "seed {seed}: {} records in {} cases, {} instructions on the PS, {} resets, {} without an end; {:.2} clocks for each record, {:.2} without waits",
        n.records,
        n.cases,
        n.on_the_ps,
        n.resets,
        n.endless,
        n.all.1 as f64 / n.all.0 as f64,
        n.fast.1 as f64 / n.fast.0 as f64
    );
    if !missing.is_empty() {
        return Err(format!(
            "FAIL, seed {seed}: no record of {}",
            missing.join(" ")
        ));
    }
    Ok(())
}
