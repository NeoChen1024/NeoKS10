//! `ks10-cosim`: random programs on the pipelined core in Verilator, with
//! `ks10-core-soft` as the reference (docs/core.md, "The comparison").
//!
//! Usage: `ks10-cosim TB_CORE [--seed S] [--records N]`. Each word of the
//! memory is a random instruction, and a case starts at a random PC with
//! random ACs. `ks10-core-soft` compares each record. If the core stops at
//! an instruction that the logic does not have, `ks10-core-soft` does it
//! and gives the core the result, as the PS does on the board. At the end,
//! the state and the memory must be equal.

mod bench;
mod follow;

use std::collections::BTreeMap;

use ks10_core_soft::Machine;
use ks10_core_soft::flags::Flags;
use pdp10::instructions as ins;
use pdp10::{Half, W36};

use bench::{Bench, Cause};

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
        const EDGES: [u64; 6] = [
            0,
            1,
            0o777777_777777,
            0o400000_000000,
            0o377777_777777,
            0o777777_000000,
        ];
        W36::wrap(match self.below(8) {
            0 | 1 => self.address(at) & 0o777777,
            2 => EDGES[self.below(6) as usize],
            3 => self.below(64),
            4 => (1u64 << 36) - 1 - self.below(64),
            _ => self.next(),
        })
    }

    /// An instruction for the address `at`.
    fn instruction(&mut self, at: u32) -> W36 {
        let op = match self.below(32) {
            0..=3 => 0o200 + self.below(16),
            4 => 0o240 + self.below(8),
            5 => [0o250, 0o252, 0o253, 0o254, 0o255, 0o264, 0o265, 0o266][self.below(8) as usize],
            6 => ON_THE_PS[self.below(ON_THE_PS.len() as u64) as usize],
            7..=9 => 0o270 + self.below(8),
            10..=16 => 0o300 + self.below(64),
            17..=20 => 0o400 + self.below(64),
            21..=24 => 0o500 + self.below(64),
            _ => 0o600 + self.below(64),
        };
        // JRST with another AC field is not in the logic.
        let ac = if op == 0o254 { 0 } else { self.few() };
        let index = if self.below(3) == 0 { self.few() } else { 0 };
        let indirect = u64::from(self.below(24) == 0);
        let y = if op & 0o770 == 0o240 {
            self.below(100) + (1 << 18) - 50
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

/// The addresses that many instructions use.
const WINDOW: u64 = 0o4000;

/// Opcodes that the logic does not have and that `ks10-core-soft` does for
/// it: they change only the ACs, the flags and the memory at virtual
/// addresses.
const ON_THE_PS: [u64; 17] = [
    0o120, 0o121, 0o124, 0o133, 0o134, 0o135, 0o136, 0o137, 0o220, 0o224, 0o230, 0o234, 0o244,
    0o260, 0o261, 0o262, 0o263,
];

fn does_on_the_ps(w: W36) -> bool {
    let op = w.field(0, 8);
    let in_logic = matches!(op, 0o200..=0o217 | 0o240..=0o247 | 0o250 | 0o252 | 0o253 | 0o255 | 0o264..=0o266 | 0o270..=0o677);
    in_logic && w.bit(13)
        || matches!(op, 0o120..=0o121 | 0o124..=0o125 | 0o133..=0o137 | 0o220..=0o237 | 0o244..=0o247 | 0o260..=0o263)
}

#[derive(Default)]
struct Counts {
    records: u64,
    clocks: u64,
    /// The same without waits of the memory.
    fast: (u64, u64),
    cases: u64,
    on_the_ps: u64,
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
    m.pc = Half::wrap(pc);
    b.pc(m.pc)?;
    m.flags = Flags(rng.next() as u32 & Flags::ALL & !(Flags::USER | Flags::USERIO | Flags::OIP));
    b.flags(m.flags.0)
}

fn run(tb: &str, seed: u64, records: u64) -> Result<Counts, String> {
    let mut rng = Rng(seed);
    let mut b = Bench::new(tb, seed)?;
    clocks(&mut b)?;
    let mut m = Machine::new();
    m.debug.log_refs(true);
    for a in 16..1u32 << 18 {
        let w = rng.instruction(a);
        m.mem.set(a as usize, w);
        b.memory(a, w)?;
    }
    let mut n = Counts::default();
    let mut list = Vec::new();
    while n.records < records {
        n.cases += 1;
        new_case(&mut rng, &mut m, &mut b)?;
        let wait = match rng.below(4) {
            0 | 1 => (0, 0),
            2 => (64, 64),
            _ => (rng.below(256) as u32, rng.below(256) as u32),
        };
        let mut left = 200;
        while left > 0 {
            let (cause, clocks) = b.go(1 + rng.below(left), wait, &mut list)?;
            for r in &list {
                follow::follow(&mut m, r)
                    .map_err(|e| format!("case {}, record {}: {e}", n.cases, n.records))?;
                n.records += 1;
                *n.opcodes.entry(r.word.field(0, 8)).or_default() += 1;
            }
            n.clocks += clocks;
            if wait == (0, 0) {
                n.fast.0 += list.len() as u64;
                n.fast.1 += clocks;
            }
            left = left.saturating_sub(list.len() as u64 + 1);
            if cause == Cause::Request {
                continue;
            }
            let pc = m.pc.get() as usize;
            let w = if pc < 16 { m.ac[pc] } else { m.mem[pc] };
            if !does_on_the_ps(w) {
                break;
            }
            // ADJBP is not in `ks10-core-soft` either.
            let Ok(c) = follow::for_the_core(&mut m) else {
                break;
            };
            n.on_the_ps += 1;
            for (k, w) in c.acs {
                b.ac(k, w)?;
            }
            for (a, w) in c.mem {
                b.memory(a, w)?;
            }
            b.pc(m.pc)?;
            b.flags(m.flags.0 & Flags::ALL)?;
        }
        let (ac, pc, flags) = b.state()?;
        if (ac, pc, flags) != (m.ac, m.pc, m.flags.0 & Flags::ALL) {
            return Err(format!("case {}: the state at the stop differs", n.cases));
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
/// diagram of the stages (docs/core.md, "Waits and bypasses", form 1). An
/// instruction in D at clock 0 is in A at 1, M at 2, X at 3 and W at 4.
///
/// The comparison of the results does not see a wait that is not necessary;
/// this test does.
fn clocks(b: &mut Bench) -> Result<(), String> {
    const NEXT: u64 = 1;
    /// D after W of the writer of the AC.
    const AFTER_W: u64 = 5;
    /// F after X of the jump or the skip, then D.
    const AFTER_X: u64 = 5;
    let programs: [(&str, &[u64], &[u64]); 10] = [
        (
            "no common AC, and E with the number of an AC in its low bits",
            &[
                0o201040_000005, // MOVEI 1,5
                0o201100_000005, // MOVEI 2,5
                0o202040_002003, // MOVEM 1,2003 (waits for AC 1)
                0o271140_000001, // ADDI 3,1
                0o271200_000001, // ADDI 4,1
                0o271240_000001, // ADDI 5,1
                0o271300_000001, // ADDI 6,1
                0o271340_000001, // ADDI 7,1
            ],
            &[NEXT, AFTER_W - 1, NEXT, NEXT, NEXT, NEXT, NEXT],
        ),
        (
            "the same with the store in W: MOVEM 1,2003, three CAI, ADDI 3,1",
            &[
                0o202040_002003,
                0o300000_000000,
                0o300000_000000,
                0o300000_000000,
                0o271140_000001,
            ],
            &[NEXT, NEXT, NEXT, NEXT],
        ),
        (
            "each AC of a chain",
            &[0o201040_000005, 0o271040_000001, 0o271040_000001],
            &[AFTER_W, AFTER_W],
        ),
        (
            "an index register: MOVEI 1,5 / MOVE 2,2000(1)",
            &[0o201040_000005, 0o200101_002000],
            &[AFTER_W],
        ),
        (
            "an AC as E: MOVEM 1,2 / MOVE 3,4 / MOVE 5,2",
            &[0o202040_000002, 0o200140_000004, 0o200240_000002],
            &[NEXT, AFTER_W - 1],
        ),
        (
            "two writes: MOVEI 0,0 / ADDB 1,2 / MOVEI 3,0",
            &[0o201000_000000, 0o273040_000002, 0o201140_000000],
            &[NEXT + 1, NEXT],
        ),
        (
            "the E of an indexed store can be an AC: MOVEM 1,2000(7) / ADDI 3,1",
            &[0o202047_002000, 0o271140_000001],
            &[NEXT + 1],
        ),
        (
            "a jump: JRST 1001",
            &[0o254000_001001, 0o201040_000005],
            &[AFTER_X],
        ),
        (
            "a skip that does not skip: CAIE 1,777777, then CAI (it never skips)",
            &[0o302040_777777, 0o300040_000000, 0o201040_000005],
            &[AFTER_X, NEXT],
        ),
        (
            "a load after a store of the same word starts again after X",
            &[0o202040_002000, 0o200100_002000],
            &[NEXT + 5],
        ),
    ];
    let mut list = Vec::new();
    for (name, program, want) in programs {
        for (k, &w) in program.iter().enumerate() {
            b.memory(0o1000 + k as u32, W36::wrap(w))?;
        }
        // The words after the program do not change its clocks.
        for k in program.len()..program.len() + 8 {
            b.memory(0o1000 + k as u32, W36::wrap(0o300000_000000))?;
        }
        for k in 0..16 {
            b.ac(k, W36::ZERO)?;
        }
        b.pc(Half::wrap(0o1000))?;
        b.go(program.len() as u64, (0, 0), &mut list)?;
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
    let usage = "usage: ks10-cosim TB_CORE [--seed S] [--records N]";
    let tb = args.next().ok_or(usage)?;
    let (mut seed, mut records) = (1, 200_000);
    while let Some(a) = args.next() {
        let v = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
        match a.as_str() {
            "--seed" => seed = v,
            "--records" => records = v,
            _ => return Err(usage.into()),
        }
    }
    let n = run(&tb, seed, records).map_err(|e| format!("FAIL, seed {seed}: {e}"))?;
    let missing: Vec<_> = (0o200..0o700u64)
        .filter(|op| {
            matches!(op, 0o200..=0o217 | 0o240..=0o243 | 0o250 | 0o252..=0o255 | 0o264..=0o266 | 0o270..=0o677)
                && !n.opcodes.contains_key(op)
        })
        .map(|op| ins::OPS[op as usize].name)
        .collect();
    println!(
        "seed {seed}: {} records in {} cases, {} instructions on the PS; {:.2} clocks for each record, {:.2} without waits",
        n.records,
        n.cases,
        n.on_the_ps,
        n.clocks as f64 / n.records as f64,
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
