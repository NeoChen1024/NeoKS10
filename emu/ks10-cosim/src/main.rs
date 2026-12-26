//! `ks10-cosim`: random programs on the pipelined core in Verilator, with
//! `ks10-core-soft` as the reference (docs/core.md, "The comparison").
//!
//! Usage: `ks10-cosim TB_CORE [--seed S] [--records N] [--no-clocks]`. With
//! --no-clocks, the test of the clocks does not run: it is for the core with the
//! bypass, the fetch of PC+1 at a jump, and the complete cache. `ks10-cosim
//! TB_CORE --diag PASSES` runs the DEC diagnostics (diag.rs), and `ks10-cosim
//! TB_CORE --its DISK DIRECTORY PARTS` the boot of ITS (its.rs).
//!
//! Each word of the memory is a random instruction, and a case starts at a random PC with a
//! random state. `ks10-core-soft` compares each record. If the core stops at
//! an instruction that the logic does not have, `ks10-core-soft` does it
//! and gives the core the result, as the PS does on the board. Some cases end
//! with a reset at a random clock. At the end, the state and the memory must
//! be equal.

mod bench;
mod clocks;
mod diag;
mod follow;
mod its;
mod pair;

use std::collections::BTreeMap;

use ks10_core_soft::apr::{Apr, Pi, flag};
use ks10_core_soft::flags::Flags;
use ks10_core_soft::machine::OneProc;
use ks10_core_soft::{Machine, Stop};
use ks10_machine::unibus::Io;
use pdp10::instructions as ins;
use pdp10::{Half, W36};

use bench::{Bench, Cause, Run};
use follow::Failure;
use ks10_core_pl::state::State;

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
            // The end of a DEC page, and that of an ITS page.
            14 => WINDOW + [0o776, 0o1776][self.below(2) as usize] + self.below(4),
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
        let op = match self.below(52) {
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
            43 | 44 => 0o700 + self.below(3),
            41 | 42 => 0o710 + self.below(6) + 0o10 * self.below(2),
            48 | 49 => 0o102 + self.below(2),
            50 | 51 => 0o704 + self.below(2),
            45 => 0o254,
            46 => self.below(0o40),
            47 => [0, 0o40 + self.below(0o40)][self.below(2) as usize],
            _ => FLOAT[self.below(FLOAT.len() as u64) as usize],
        };
        // IBP with an AC field is ADJBP, for the PS.
        let ac = match op {
            0o133 if self.below(4) != 0 => 0,
            0o254 => [0, 2, 5, 6, 8, 10, 12, self.below(16)][self.below(8) as usize],
            0o701 => [0, 1, 2, 3, 4, 5, 9, 11][self.below(8) as usize],
            0o700 | 0o702 => self.below(16),
            _ => self.few(),
        };
        let index = if self.below(3) == 0 { self.few() } else { 0 };
        // JRSTF takes the flags from an indirect word.
        let indirect = u64::from(self.below(if op == 0o254 { 3 } else { 16 }) == 0);
        let y = if op & 0o770 == 0o240 {
            self.below(200) + (1 << 18) - 100
        } else if op == 0o700 && self.below(8) != 0 {
            // The functions of WRPI and WRAPR, seldom with the bits that WRPI
            // does not have.
            self.next() & 0o37777
        } else if matches!(op, 0o710..=0o715 | 0o720..=0o725) {
            match op & 7 {
                // The address of the register is in C(E).
                2 | 3 => WINDOW + self.below(4),
                _ => self.register(at),
            }
        } else if op == 0o701 && ac == 4 {
            // WREBR: the page table on or off, and a table in low memory.
            self.below(2) << 13 | self.below(0o20)
        } else {
            self.address(at)
        };
        W36::wrap(op << 27 | ac << 23 | indirect << 22 | index << 18 | y & 0o777777)
    }

    /// The address of a device register, seldom another one.
    fn register(&mut self, at: u32) -> u64 {
        const REGISTERS: [u64; 8] = [
            0o763000, 0o763077, 0o763100, 0o776700, 0o776712, 0o760010, 0o760016, 0o776734,
        ];
        match self.below(8) {
            0 => self.address(at),
            k => REGISTERS[k as usize] + self.below(4),
        }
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

/// Opcodes that the logic does not have. ADJBP, HALT and XPCW are three more.
const ON_THE_PS: [u64; 2] = [0o116, 0o117];

/// A run with this number of records must have each opcode of the logic.
const ALL_OPCODES: u64 = 300_000;

/// The instructions of the logic (docs/core.md, "What is built").
fn in_logic(op: u64) -> bool {
    FLOAT.contains(&op)
        || matches!(op, 0..=0o77 | 0o102 | 0o103 | 0o700..=0o702 | 0o704 | 0o705 | 0o710..=0o715 | 0o720..=0o725 | 0o105 | 0o114 | 0o115 | 0o120 | 0o121 | 0o124 | 0o125 | 0o133..=0o137 | 0o200..=0o256 | 0o260..=0o677)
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
    events: u64,
    fails: u64,
    opcodes: BTreeMap<u64, u64>,
}

/// The memory for the process tables: a program seldom writes there.
const TABLES: u64 = 0o6000;

/// Random executive state: the process tables, the AC blocks, the APR and the
/// PI system. The interrupt locations have a JSR in most cases.
fn system(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    let mut put = |a: u64, w: W36| {
        m.mem.set(a as usize, w);
        b.memory(a as u32, w)
    };
    let ept = TABLES + rng.below(0o1000);
    let upt = TABLES + 0o2000 + rng.below(0o1000);
    for k in 0..16 {
        let w = match rng.below(8) {
            0 => rng.instruction(pc),
            1 => W36::wrap(0o264 << 27 | rng.few() << 18 | rng.address(pc) & 0o777777),
            _ => W36::wrap(0o264 << 27 | rng.address(pc) & 0o777777),
        };
        put(ept + 0o40 + k, w)?;
    }
    for k in 0..8 {
        put(
            upt + 0o430 + k,
            W36::wrap(rng.next() << 18 | rng.address(pc) & 0o777777),
        )?;
    }
    // The instructions of the traps: often a CAI, as in ITS, or a JSR.
    for table in [ept, upt] {
        for k in 1..4 {
            let w = match rng.below(4) {
                0 => match rng.below(2) {
                    0 => rng.instruction(pc),
                    // A byte instruction, whose first pass writes the pointer.
                    _ => W36::wrap((0o134 + 2 * rng.below(2)) << 27 | (WINDOW + rng.below(16))),
                },
                1 => W36::wrap(0o264 << 27 | rng.address(pc) & 0o777777),
                _ => W36::wrap(0o300 << 27),
            };
            put(table + 0o420 + k, w)?;
        }
    }
    // The page fails go to random places.
    for k in 0..8 {
        put(
            ept + 0o442 + 3 * k,
            W36::wrap(rng.next() << 18 | rng.address(pc) & 0o777777),
        )?;
    }
    put(0o41, rng.instruction(pc))?;
    m.paging = rng.below(2) == 0;
    m.ebr = W36::wrap(ept | u64::from(m.paging) << 22);
    m.ubr = W36::wrap(rng.next() & 0o507700_000000 | upt);
    m.cur_block = m.ubr.field(6, 8) as u8;
    let quiet = rng.below(2) == 0;
    let mut levels = || rng.next() as u8 & 0o177;
    m.pi = Pi {
        on: !quiet,
        active: levels(),
        requested: levels() & levels(),
        in_progress: levels() & levels() & levels(),
    };
    m.apr = Apr {
        enabled: rng.next() as u8,
        flags: rng.next() as u8 & rng.next() as u8 & !flag::KS_TO_8080,
        level: rng.below(8) as u8,
    };
    for w in [&mut m.pcst, &mut m.timer.quan] {
        *w = W36::wrap(rng.next());
    }
    // The page tables. Most pages have the same number in the memory, and
    // most of them, with the page of the PC, permit each access.
    for k in 0..4 {
        let table = TABLES + 0o4000 + 0o100 * k;
        m.dbr[k as usize] = W36::wrap(table);
        let high = if k == 1 || k == 2 { 128 } else { 0 };
        for x in 0..64 {
            let mut half = |page: u64| {
                let at = match rng.below(32) {
                    0..=23 => page,
                    24 => rng.below(1024),
                    _ => rng.below(256),
                };
                let access = match rng.below(16) {
                    a @ 0..=2 if page != u64::from(pc >> 10) || rng.below(8) == 0 => a,
                    _ => 3,
                };
                Half::wrap(access << 16 | rng.next() & 0o176000 | at)
            };
            let page = high + 2 * x;
            let w = W36::from_halves(half(page), half(page + 1));
            m.mem.set((table + x) as usize, w);
            b.memory((table + x) as u32, w)?;
        }
    }
    // A page table that is not in the memory.
    if rng.below(16) == 0 {
        m.dbr[rng.below(4) as usize] = W36::wrap(rng.next());
    }
    for block in &mut m.blocks {
        for w in block {
            *w = rng.word(pc);
        }
    }
    Ok(())
}

/// Start a case: new instructions around a random PC, and a new state.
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
    system(rng, m, b, pc as u32)?;
    for k in 0..16 {
        m.ac[k] = if pc < 16 {
            rng.instruction(k as u32)
        } else {
            rng.word(pc as u32)
        };
    }
    m.flags = Flags(rng.next() as u32 & Flags::ALL);
    if rng.below(2) == 0 {
        m.flags.clear(Flags::USER);
    }
    if pc >= 16 {
        match rng.below(8) {
            0 => block(rng, m, b, pc as u32)?,
            1 => numbers(rng, m, b, pc as u32)?,
            2 | 3 => floats(rng, m, b, pc as u32)?,
            4 if m.paging => remap(rng, m, b, pc as u32)?,
            5 => contexts(rng, m, b, pc as u32)?,
            _ => {}
        }
    }
    for k in 0..4 {
        if rng.below(2) == 0 {
            let w = (1 + 2 * rng.below(2)) << 18 | rng.register(pc as u32) & 0o777777;
            m.mem.set((WINDOW + k) as usize, W36::wrap(w));
            b.memory((WINDOW + k) as u32, W36::wrap(w))?;
        }
    }
    m.io = Io::default();
    m.wake();
    m.pc = Half::wrap(pc);
    m.oneproc = OneProc::Off;
    m.hsb = W36::wrap(0o500);
    m.pager.clear_all();
    if rng.below(4) == 0 {
        for _ in 0..=rng.below(4) {
            wrong_bits(rng, m, b, pc)?;
        }
    }
    b.sweep()?;
    b.load(&State::of(m))
}

/// Change one or two bits of a word in the memory, or of its check bits. The
/// memory controller corrects one wrong bit, and two give a bad data error.
fn wrong_bits(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u64) -> Result<(), String> {
    let a = match rng.below(8) {
        0 | 1 => WINDOW + rng.below(16),
        2 | 3 => pc + rng.below(16),
        4 | 5 => TABLES + 0o4000 + rng.below(0o400),
        6 => m.ept_addr(0o420).into(),
        _ => rng.below(1 << 18),
    };
    let mut bits = 1 << rng.below(43);
    if rng.below(2) == 0 {
        bits |= 1 << rng.below(43);
    }
    let a = a.max(16) as usize;
    m.mem
        .inject(a, W36::wrap(bits & W36::MASK), (bits >> 36) as u8);
    b.store(a as u32, m.mem.stored(a))
}

/// The words of the page tables that give the ITS page `page` and its neighbour
/// their own physical address, with each access.
const fn plain_pair(page: u64) -> u64 {
    (3 << 16 | (page & !1)) << 18 | 3 << 16 | page | 1
}

/// The first instructions are XCTRs of the instructions that have each kind of
/// reference, UMOVEs, and instructions that use the same ACs.
fn contexts(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    const OPS: [u64; 24] = [
        0o134, 0o135, 0o136, 0o137, 0o200, 0o202, 0o250, 0o251, 0o254, 0o260, 0o261, 0o262, 0o263,
        0o264, 0o350, 0o124, 0o201, 0o334, 0o254, 0o264, 0o265, 0o324, 0o344, 0o251,
    ];
    let mut put = |a: u64, w: u64| {
        m.mem.set(a as usize, W36::wrap(w));
        b.memory(a as u32, W36::wrap(w))
    };
    let to = 0o3000 + rng.below(0o100);
    for k in 0..12 {
        let op = OPS[rng.below(24) as usize];
        let e = match rng.below(4) {
            0 => WINDOW + rng.below(16),
            1 => rng.below(16),
            _ => rng.below(4),
        };
        let (index, indirect) = match rng.below(4) {
            0 => (rng.below(4), 0),
            1 => (0, 1),
            _ => (0, 0),
        };
        let inner = op << 27 | rng.below(4) << 23 | indirect << 22 | index << 18 | e;
        put(to + k, inner)?;
        let outer = match rng.below(8) {
            0..=4 => 0o103 << 27 | rng.below(16) << 23 | (to + k),
            5 => (0o704 + rng.below(2)) << 27 | rng.below(4) << 23 | e,
            _ => inner,
        };
        put(u64::from(pc) + k, outer)?;
    }
    if m.paging {
        // The window has other words in the user mode.
        for page in [
            u64::from(pc) >> 10,
            to >> 10,
            TABLES >> 10,
            (TABLES + 0o4000) >> 10,
            WINDOW >> 10,
        ] {
            let half = if page & 128 != 0 { 0o200 } else { 0o300 };
            put(
                TABLES + 0o4000 + half + ((page & 127) >> 1),
                plain_pair(page),
            )?;
        }
        put(
            TABLES + 0o4000 + (WINDOW >> 11),
            plain_pair(64 + rng.below(64)),
        )?;
    }
    // Small addresses and byte pointers in both blocks of ACs.
    let mut words = || match rng.below(4) {
        3 => {
            let to = rng.below(16);
            W36::wrap(to << 18 | (to + 1))
        }
        0 => W36::wrap(rng.below(16)),
        1 => W36::wrap(0o440700 << 18 | rng.below(16)),
        _ => W36::wrap(rng.below(16) << 18 | rng.below(16)),
    };
    for k in 0..8 {
        m.ac[k] = words();
        m.blocks[m.ubr.field(9, 11) as usize][k] = words();
    }
    m.pi.on = false;
    // XCTR is an instruction of the executive. The previous context is the
    // user if PCU is 1.
    if rng.below(8) != 0 {
        m.flags.clear(Flags::USER | Flags::TRAP1 | Flags::TRAP2);
        if rng.below(4) != 0 {
            m.flags.set(Flags::USERIO);
        }
    }
    Ok(())
}

/// Use a page, change its entry in the page table, clear the entry in one of
/// the ways that ITS has, and use the page again. The program is in executive
/// mode, and the pages of the program and of the page tables permit it.
fn remap(rng: &mut Rng, m: &mut Machine, b: &mut Bench, pc: u32) -> Result<(), String> {
    let mut put = |a: u64, w: u64| {
        m.mem.set(a as usize, W36::wrap(w));
        b.memory(a as u32, W36::wrap(w))
    };
    // DBR3 and DBR4 are the tables of the executive addresses.
    let entry = |page: u64| {
        TABLES + 0o4000 + if page & 128 != 0 { 0o200 } else { 0o300 } + ((page & 127) >> 1)
    };
    let both = |x: u64| (3 << 16 | x) << 18 | 3 << 16 | x;
    // Not a page of the program: it would go on in the old page or the new one,
    // because an entry has two pages and the clear is for one of them.
    let near = [pc, pc + 64].iter().any(|a| a >> 11 == 0o100000 >> 11);
    let x = 0o100000 + rng.below(0o4000) + if near { 0o10000 } else { 0 };
    for page in [
        u64::from(pc) >> 10,
        TABLES >> 10,
        (TABLES + 0o4000) >> 10,
        x >> 10,
    ] {
        put(entry(page), plain_pair(page))?;
    }
    // The new page of the memory has other words; the old one can have the
    // word 0, with which a division has no result.
    let other = 64 + rng.below(64);
    let access = 1 + rng.below(3);
    let new = both(other) & !(3 << 34 | 3 << 16) | access << 34 | access << 16;
    put(x, rng.below(2))?;
    put(other << 10 | x & 0o1777, rng.below(2) * rng.next())?;
    let way = match rng.below(5) {
        0 => 0o701100_000000 | x,                       // CLRPT
        1 => 0o701140_000000 | (TABLES + 0o3000),       // WRUBR
        2 => 0o701200_020000 | m.ebr.get() >> 9 & 0o17, // WREBR
        3 => 0o702500_000000 | m.dbr[2].get(),          // LDBR3
        _ => 0o702540_000000 | m.dbr[3].get(),          // LDBR4
    };
    put(TABLES + 0o3000, m.ubr.get() | 5 << 33)?;
    let ops = [0o202, 0o222, 0o236, 0o237, 0o172, 0o350, 0o136, 0o200];
    let last = ops[rng.below(8) as usize];
    let program = [
        0o200 << 27 | 1 << 23 | x,
        0o202 << 27 | 2 << 23 | entry(x >> 10),
        way,
        0o200 << 27 | 3 << 23 | x,
        last << 27 | 4 << 23 | x,
    ];
    for (k, w) in program.into_iter().enumerate() {
        put(u64::from(pc) + k as u64, w)?;
    }
    m.ac[2] = W36::wrap(new);
    Ok(())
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
    m.ac[..12].copy_from_slice(&ac);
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

/// A clear of the page table keeps the entries of the page tables that did not
/// change. For each way to change one, the core must use the new page: a store,
/// a write of the PS, alone or with half of the cache, another pointer from an instruction or from the PS. This
/// is for each of the 4 pointers, for the first and the last word of a table, and
/// for a table that does not start at a line of the cache.
fn changes(b: &mut Bench) -> Result<(), String> {
    const OLD: u64 = 64; // ITS pages of the memory
    const NEW: u64 = 68;
    const ON: u64 = 1 << 22; // EBR: the page table is on
    const TABLES: u64 = 5 << 10; // in ITS page 5, which the executive has at Y
    const Y: u64 = 9 << 11;
    const POINTERS: u64 = TABLES + 0o1700; // for LPMR
    let entry = |left: u64, right: u64| W36::wrap((3 << 16 | left) << 18 | 3 << 16 | right);
    let at = |a: u64| Y | a & 0o1777;
    b.memory((OLD << 10 | 0o100) as u32, W36::wrap(OLD))?;
    b.memory((NEW << 10 | 0o100) as u32, W36::wrap(NEW))?;
    for (k, index, off, way) in (0..4u64)
        .flat_map(|k| [0, 5, 63].map(|i| (k, i)))
        .flat_map(|(k, i)| [0, 3].map(|off| (k, i, off)))
        .flat_map(|(k, i, off)| (0..6).map(move |way| (k, i, off, way)))
    {
        let table = |n: u64, second: u64| TABLES + 0o1000 * second + 0o100 * n + 8 * n + off;
        let x = u64::from(k == 1 || k == 2) << 17 | index << 11 | 0o100;
        for n in 0..4 {
            for second in 0..2 {
                b.memory((table(n, second) + index) as u32, entry(OLD, OLD))?;
                b.memory((table(3, second) + (Y >> 11)) as u32, entry(5, 6))?;
                // LDBR tests its E, which is a physical address, for a write.
                b.memory((table(3, second) + (TABLES >> 11)) as u32, entry(4, 5))?;
            }
        }
        b.memory((table(k, 0) + index) as u32, entry(OLD, OLD))?;
        b.memory((table(k, 1) + index) as u32, entry(NEW, NEW))?;
        for n in 0..2 {
            let second = u64::from(n == k);
            b.memory((POINTERS + n) as u32, W36::wrap(table(n, second)))?;
        }
        let mut state = State::of(&Machine::new());
        state.sys[1] = W36::wrap(ON);
        for n in 0..4 {
            state.sys[2 + n as usize] = W36::wrap(table(n, 0));
        }
        state.acs[0][2] = entry(NEW, NEW);
        state.acs[0][5] = W36::wrap(0o200040_000000 | x); // MOVE 1,X
        state.acs[0][6] = W36::wrap(match way {
            0 => 0o202100_000000 | at(table(k, 0) + index), // MOVEM 2,
            3 if k < 2 => 0o702740_000000 | at(POINTERS),   // LPMR
            2 | 3 => 0o702400_000000 | k << 23 | table(k, 1), // LDBR1 to LDBR4
            _ => 0o300000_000000,                           // CAI
        });
        state.acs[0][7] = W36::wrap(0o701200_020000); // WREBR: as before
        let user = if k < 2 { Flags::USER } else { 0 };
        let load = |b: &mut Bench, state: &mut State| {
            state.pc = Half::wrap(5);
            state.flags = user;
            state.acs[0][1] = W36::ZERO;
            b.load(state)?;
            b.go(1, (0, 0), 2000, &mut Run::default())?;
            Ok::<u64, String>(b.state()?.acs[0][1].get())
        };
        // The core gets the lines that the PS wrote at its next start. After it, a
        // clear by the PS makes all tables new.
        load(b, &mut state)?;
        b.sweep()?;
        // If this was the last number, the table keeps no entry for 512 clocks.
        state.pc = Half::wrap(8);
        state.acs[0][8] = W36::wrap(0o254000_000010); // JRST 10
        b.load(&state)?;
        b.go(600, (0, 0), 10_000, &mut Run::default())?;
        b.state()?;
        let first = load(b, &mut state)?;
        // The changes, and a clear.
        if way == 1 || way == 5 {
            b.memory((table(k, 0) + index) as u32, entry(NEW, NEW))?;
        }
        // With so many lines, the core does not get their addresses.
        for line in 0..if way == 5 { 512 } else { 0 } {
            b.memory(0o100000 + 8 * line, W36::ZERO)?;
        }
        if way == 4 {
            state.sys[2 + k as usize] = W36::wrap(table(k, 1));
        }
        let one = |b: &mut Bench, state: &mut State, pc: u64| {
            state.pc = Half::wrap(pc);
            state.flags = 0;
            b.load(state)?;
            let cause = b.go(1, (0, 0), 2000, &mut Run::default())?;
            *state = b.state()?;
            if cause != Cause::Limit {
                return Err(format!(
                    "the change of pointer {}, way {way}: {cause:?}",
                    k + 1
                ));
            }
            Ok(())
        };
        one(b, &mut state, 6)?;
        // LDBR and LPMR clear the table themselves. Else the old entry stays.
        let between = load(b, &mut state)?;
        one(b, &mut state, 7)?;
        let second = load(b, &mut state)?;
        let kept = if matches!(way, 2 | 3) { NEW } else { OLD };
        if (first, between, second) != (OLD, kept, NEW) {
            return Err(format!(
                "a changed page table: pointer {}, word {index}, offset {off}, way {way}: {first}, {between}, {second}",
                k + 1
            ));
        }
    }
    Ok(())
}

/// After a clear of the page table, the core does not use an old entry, also
/// if the numbers of the clears start again (rtl/core/pdp10_page.sv). For each
/// number of clears: a program and its operand in one page of the memory, then
/// both in another page. An instruction in an AC needs the table only for its
/// operand.
fn clears(b: &mut Bench) -> Result<(), String> {
    const TABLE: u32 = 0o12000;
    const X: u64 = 0o100000;
    const PC: u64 = 0o104000;
    let mut state = State::of(&Machine::new());
    state.sys[1] = W36::wrap(1 << 22); // EBR: the page table is on
    state.sys[5] = W36::wrap(u64::from(TABLE)); // DBR4
    for (n, pc) in (1..=64).flat_map(|n| [(n, PC), (n, 5)]) {
        state.pc = Half::wrap(pc);
        for (ac, page) in [(1u64, 64u64), (2, 68)] {
            let entry = |at: u64| W36::wrap((3 << 16 | at) << 18 | 3 << 16 | (at + 1));
            b.memory(TABLE + (X >> 11) as u32, entry(page))?;
            b.memory(TABLE + (PC >> 11) as u32, entry(page + 2))?;
            b.memory((page << 10) as u32, W36::wrap(ac))?;
            let load = W36::wrap(0o200 << 27 | ac << 23 | X);
            b.memory(((page + 2) << 10) as u32, load)?;
            state.acs[0][1..3].fill(W36::ZERO);
            state.acs[0][5] = load;
            b.load(&state)?;
            for _ in 0..n {
                b.sweep()?;
            }
            b.go(1, (0, 0), 2000, &mut Run::default())?;
            let end = b.state()?;
            if end.acs[0][ac as usize].get() != ac {
                return Err(format!("an old page after {n} clears, PC {pc:o}"));
            }
        }
    }
    Ok(())
}

fn run(tb: &str, seed: u64, records: u64, no_clocks: bool) -> Result<Counts, String> {
    let mut rng = Rng(seed);
    let mut b = Bench::new(tb, seed)?;
    if !no_clocks {
        clocks::all(&mut b)?;
    }
    clears(&mut b)?;
    changes(&mut b)?;
    let mut m = Machine::new();
    m.debug.log_refs(true);
    m.debug.log_phys(true);
    m.mem.log_device_writes(true);
    // No tick of the clock: only the program changes the state.
    m.wall_clock = true;
    for a in 16..1u32 << 18 {
        let w = rng.instruction(a);
        m.mem.set(a as usize, w);
        b.memory(a, w)?;
    }
    let mut n = Counts::default();
    let mut out = Run::default();
    while n.records < records {
        n.cases += 1;
        let first = n.records;
        case(&mut rng, &mut m, &mut b, &mut n, &mut out)
            .map_err(|e| format!("case {}, record {} of it: {e}", n.cases, n.records - first))?;
    }
    pair::same_memory(&m, &b.dump(m.mem.len())?)?;
    Ok(n)
}

/// One random program.
fn case(
    rng: &mut Rng,
    m: &mut Machine,
    b: &mut Bench,
    n: &mut Counts,
    out: &mut Run,
) -> Result<(), String> {
    new_case(rng, m, b)?;
    let wait = match rng.below(4) {
        0 | 1 => (0, 0),
        2 => (64, 64),
        _ => (rng.below(256) as u32, rng.below(256) as u32),
    };
    // Some cases end with a reset in the program.
    let reset = rng.below(8) == 0;
    // The requests of devices, which the core gives to the PS.
    let mut bus = match rng.below(4) {
        0 => rng.next() as u8 & 0o177,
        _ => 0,
    };
    let mut left = 200;
    while left > 0 {
        let most = follow::most(m).min(left);
        let mut core = State::of(m);
        if most == 0 {
            *out = Run::default();
        } else {
            let mut state = State::of(m);
            state.sys[10] = W36::wrap(u64::from(bus));
            b.load(&state)?;
            let max = if reset { 1 + rng.below(300) } else { 1_000_000 };
            let way = follow::Way {
                n: 1 + rng.below(most),
                wait,
                clocks: max,
                stop: None,
            };
            let mut done = 0;
            let end = follow::run(m, b, &way, &mut bus, out, |r| {
                done += 1;
                n.records += 1;
                n.events += u64::from(r.event);
                *n.opcodes.entry(r.word.field(0, 8)).or_default() += 1;
            });
            let cause = match end {
                Ok(c) => c.ok_or("a stop")?,
                Err(Failure::Text(e)) => return Err(e),
                // The MUUO of the KL10 after a random WREBR: the core has
                // that of the KS10.
                Err(Failure::Stop(Stop::Unimplemented { .. })) if m.ebr.bit(0) => {
                    follow::abandon(m, b, &Run::default())?;
                    for (a, w) in out.records.iter().flat_map(|r| &r.mem) {
                        m.mem.set(*a as usize, *w);
                    }
                    return Ok(());
                }
                Err(Failure::Stop(Stop::Halt { .. })) => return halted(m, b, out),
                Err(e) => return Err(format!("{e:?}")),
            };
            if cause != Cause::Time {
                n.all.0 += done;
                n.all.1 += out.clocks;
                if wait == (0, 0) {
                    n.fast.0 += done;
                    n.fast.1 += out.clocks;
                }
            }
            left = left.saturating_sub(done + 1);
            if let Some(mem) = out.failed.take() {
                bus = m.io.requests();
                n.fails += 1;
                for (a, _) in mem {
                    b.copy(m, a)?;
                }
                b.sweep()?;
                continue;
            }
            if let Some(r) = &out.divided
                && cause == Cause::Time
                && reset
            {
                follow::divided(m, r);
            }
            core = b.state()?;
            let mut here = State::of(m);
            here.sys[10] = W36::wrap(u64::from(bus));
            match cause {
                Cause::Time if reset => {
                    n.resets += 1;
                    // The reset clears the page table of the core.
                    m.pager.clear_all();
                    // Go on at once, so that what the reset leaves in a unit
                    // can reach the next instructions. A reset can come
                    // between the two AC writes of one instruction.
                    let acs = |s: &State| s.acs.into_iter().flatten();
                    let differ = acs(&core).zip(acs(&here)).filter(|(x, y)| x != y).count();
                    let mut rest = core.clone();
                    rest.acs = here.acs;
                    if differ == 1 && rest == here {
                        return Ok(());
                    }
                }
                Cause::Time => {
                    n.endless += 1;
                    if follow::event(m, bus).is_some() {
                        return Ok(());
                    }
                    for (a, _) in follow::endless(m, out.divided.take())? {
                        b.copy(m, a)?;
                    }
                    return Ok(());
                }
                Cause::Request | Cause::Limit => follow::inside(m, out)?,
                Cause::Instruction | Cause::Io(_) => {}
            }
            if core != here && (cause != Cause::Instruction || out.divided.is_none()) {
                return Err(format!("the core, here: {}", core.differences(&here)));
            }
            if cause != Cause::Instruction {
                continue;
            }
        }
        // The logic does not have the instruction or the event. A device drops
        // its request.
        n.on_the_ps += 1;
        left = left.saturating_sub(1);
        match follow::hand_over(m, b, &core, out) {
            Ok(mem) => {
                for (a, _) in mem {
                    b.copy(m, a)?;
                }
                // The programs change their page tables without a clear, and
                // the two tables can have other entries after the step.
                m.pager.clear_all();
                b.sweep()?;
                // A random I/O instruction can make the memory store wrong
                // check bits. The core has no memory controller yet.
                m.mem.write_status(0);
                n.fails += u64::from(follow::had_page_fail(m));
                bus = m.io.requests();
            }
            Err(Failure::Text(e)) => return Err(e),
            Err(Failure::Stop(Stop::Halt { .. })) => return halted(m, b, out),
            // ADJBP and others are not complete in `ks10-core-soft` either.
            Err(Failure::Stop(_)) => return follow::abandon(m, b, out),
        }
    }
    Ok(())
}

/// The processor halted: the case ends, and the core gets the memory with the
/// halt status block.
fn halted(m: &mut Machine, b: &mut Bench, out: &Run) -> Result<(), String> {
    follow::abandon(m, b, out)?;
    let block = m.hsb.get() as u32;
    for a in (0..2).chain((0..17).map(|k| block.wrapping_add(k))) {
        if (a as usize) < m.mem.len() {
            b.copy(m, a)?;
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: ks10-cosim TB_CORE [--seed S] [--records N] [--no-clocks], ks10-cosim TB_CORE --diag PASSES, or ks10-cosim TB_CORE --its DISK DIRECTORY PARTS";
    let tb = args.next().ok_or(usage)?;
    let (mut seed, mut records, mut no_clocks) = (1, 200_000, false);
    while let Some(a) = args.next() {
        if a == "--diag" {
            let passes = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
            return diag::all(&tb, passes);
        }
        if a == "--its" {
            let (disk, dir) = args.next().zip(args.next()).ok_or(usage)?;
            let parts = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
            return its::all(&tb, disk.as_ref(), dir.as_ref(), parts);
        }
        if a == "--no-clocks" {
            no_clocks = true;
            continue;
        }
        let v = args.next().and_then(|v| v.parse().ok()).ok_or(usage)?;
        match a.as_str() {
            "--seed" => seed = v,
            "--records" => records = v,
            _ => return Err(usage.into()),
        }
    }
    let n = run(&tb, seed, records, no_clocks).map_err(|e| format!("FAIL, seed {seed}: {e}"))?;
    let missing: Vec<_> = (0..0o1000u64)
        .filter(|&op| in_logic(op) && !n.opcodes.contains_key(&op))
        .map(|op| ins::OPS[op as usize].name)
        .collect();
    println!(
        "seed {seed}: {} records in {} cases, {} interrupts and traps, {} page fails, {} steps on the PS, {} resets, {} without an end; {:.2} clocks for each record, {:.2} without waits",
        n.records,
        n.cases,
        n.events,
        n.fails,
        n.on_the_ps,
        n.resets,
        n.endless,
        n.all.1 as f64 / n.all.0 as f64,
        n.fast.1 as f64 / n.fast.0 as f64
    );
    // A short run does not have each opcode. This is not a fault of the core,
    // so it must not look like one in a mutation test.
    if !missing.is_empty() && records >= ALL_OPCODES {
        return Err(format!(
            "FAIL, seed {seed}: no record of {}",
            missing.join(" ")
        ));
    }
    Ok(())
}
