//! What an instruction reads, writes and does to the PC, from its word and
//! its effective address alone. The memory operand comes from the dispatch
//! ROM fields READ, TEST and WRITE of `spec/instructions.toml`; the use of
//! the AC comes from the opcode groups of the PRM (1982, chapter 2).
//!
//! `trace` compares this with what `ks10-core-soft` does: each AC that
//! changes must be in [`Ops::write`], and the reads and writes of memory
//! must be those of [`Mem`].

use pdp10::instructions as ins;

/// How the instruction leaves the sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// PC+1.
    Seq,
    /// PC+1 or PC+2, from the operands.
    Skip,
    /// PC+1 or E, from the AC or the flags.
    CondJump,
    /// E, or E+1 (JSR, JSA).
    Jump,
    /// The right half of the stack word (POPJ).
    Return,
    /// XCT: the word at E runs next, at the same PC.
    Execute,
    /// The pipeline runs empty before and after it: UUOs, the instructions
    /// that change the mode, the flags or the page table, and the I/O.
    Serial,
}

/// The memory operand at E.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mem {
    None,
    Read,
    Write,
    /// Read, then write the same word.
    Modify,
    /// Two words at E and E+1.
    Read2,
    Write2,
    /// The references depend on more than E (stack, bytes, blocks).
    Other,
}

/// The groups of the instruction mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Move,
    Half,
    Logic,
    Add,
    Shift,
    Multiply,
    Divide,
    Float,
    Byte,
    Stack,
    Test,
    Compare,
    Count,
    Jump,
    Block,
    Execute,
    /// Rare instructions that the PS can do for the core
    /// (docs/architecture.md, "Design decisions", decision 5).
    Escape,
    /// UUOs and monitor calls.
    Uuo,
    /// The internal devices, the page table and the mode.
    Privileged,
    /// A cycle on the I/O bus: the PS answers it.
    Io,
    /// Interrupts, traps and page fails.
    Exception,
}

impl Class {
    pub const ALL: [Class; 21] = [
        Class::Move,
        Class::Half,
        Class::Logic,
        Class::Add,
        Class::Shift,
        Class::Multiply,
        Class::Divide,
        Class::Float,
        Class::Byte,
        Class::Stack,
        Class::Test,
        Class::Compare,
        Class::Count,
        Class::Jump,
        Class::Block,
        Class::Execute,
        Class::Escape,
        Class::Uuo,
        Class::Privileged,
        Class::Io,
        Class::Exception,
    ];
}

/// The operands of one instruction. The masks have bit n for AC n.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ops {
    /// ACs that the execution reads.
    pub read: u16,
    /// ACs that an address needs, except the index register: the stack
    /// pointer and the left half of the AC of JRA.
    pub address: u16,
    pub write: u16,
    pub kind: Kind,
    pub mem: Mem,
    pub class: Class,
    /// The result is E or the AC plus or minus 1 (with a stack pointer): an
    /// address adder can give it before the execution.
    pub early: bool,
}

fn ac(n: usize) -> u16 {
    1 << (n & 15)
}

/// The ACs n and n+1 (AC 17 goes with AC 0).
fn pair(n: usize) -> u16 {
    ac(n) | ac(n + 1)
}

/// The operands of the instruction `op` with the AC field `a` and the
/// effective address `e`.
pub fn operands(op: u16, a: usize, e: u32) -> Ops {
    let o = &ins::OPS[usize::from(op)];
    let mut r = Ops {
        read: 0,
        address: 0,
        write: 0,
        kind: Kind::Seq,
        mem: Mem::None,
        class: Class::Move,
        early: false,
    };
    let uuo = matches!(
        o.class,
        ins::Class::Muuo | ins::Class::Uuo | ins::Class::Luuo
    ) || o.class == ins::Class::AcDisp
        && ins::ac_op(op, a as u8).is_some_and(|x| x.class == ins::Class::Uuo);
    if uuo {
        r.kind = Kind::Serial;
        r.mem = Mem::Other;
        r.class = Class::Uuo;
        return r;
    }
    let d = &o.dram;
    // READ and TEST without I: E is an operand. TEST is a write test.
    r.mem = match (d.read && !d.i, d.test) {
        (true, true) => Mem::Modify,
        (true, false) => Mem::Read,
        (false, true) => Mem::Write,
        (false, false) => Mem::None,
    };
    let own = ac(a);
    // The self mode and the skips write the AC only if it is not AC 0.
    let own_if = if a == 0 { 0 } else { own };
    let mode = op & 3;
    // The AC of the modes basic, immediate, memory and both.
    let both = if mode == 2 { 0 } else { own };
    match op {
        0o102 | 0o103 | 0o256 => {
            r.kind = Kind::Execute;
            r.mem = Mem::Read;
            r.class = Class::Execute;
        }
        0o105 => {
            (r.read, r.write, r.class) = (own, own, Class::Stack);
            r.early = true;
        }
        0o110..=0o117 => {
            let wide = pair(a) | pair(a + 2);
            r.read = if op == 0o117 { wide } else { pair(a) };
            r.write = if op >= 0o116 { wide } else { pair(a) };
            r.mem = Mem::Read2;
            r.class = if op == 0o114 || op == 0o115 {
                Class::Add
            } else {
                Class::Escape
            };
        }
        0o120 | 0o121 => (r.write, r.mem) = (pair(a), Mem::Read2),
        0o124 | 0o125 => (r.read, r.mem) = (pair(a), Mem::Write2),
        0o122 | 0o126 | 0o127 => (r.write, r.class) = (own, Class::Float),
        0o123 => {
            (r.read, r.write) = (0xffff, 0xffff);
            (r.kind, r.mem, r.class) = (Kind::Serial, Mem::Other, Class::Escape);
        }
        0o132 => (r.read, r.write, r.class) = (own, own, Class::Float),
        0o133..=0o137 => {
            r.mem = Mem::Other;
            r.class = Class::Byte;
            match op {
                0o133 => (r.read, r.write) = (own_if, own_if),
                0o134 | 0o135 => r.write = own,
                _ => r.read = own,
            }
            // The byte pointer in an AC: IBP, ILDB and IDPB change it.
            if e < 16 {
                r.address |= ac(e as usize);
                if op == 0o134 || op == 0o136 || op == 0o133 && a == 0 {
                    r.write |= ac(e as usize);
                }
            }
        }
        0o140..=0o177 => {
            r.read = own;
            r.class = Class::Float;
            r.write = both;
        }
        0o200..=0o217 => match mode {
            0 | 1 => {
                r.write = own;
                r.early = op == 0o201;
            }
            2 => r.read = own,
            _ => r.write = own_if,
        },
        0o220..=0o237 => {
            let (rd, wr) = match op >> 2 {
                0o44 => (own, own),      // IMUL
                0o45 => (own, pair(a)),  // MUL
                0o46 => (own, pair(a)),  // IDIV
                _ => (pair(a), pair(a)), // DIV
            };
            r.read = rd;
            r.write = if mode == 2 { 0 } else { wr };
            r.class = if op < 0o230 {
                Class::Multiply
            } else {
                Class::Divide
            };
        }
        // READ of the shifts starts the fetch of the next instruction
        // (A/SHIFT), not a read of E.
        0o240..=0o242 => {
            (r.read, r.write, r.class) = (own, own, Class::Shift);
            r.mem = Mem::None;
        }
        0o243 => {
            (r.read, r.write, r.class) = (own, ac(a + 1), Class::Shift);
            r.kind = Kind::CondJump;
        }
        0o244..=0o247 => {
            (r.read, r.write, r.class) = (pair(a), pair(a), Class::Shift);
            r.mem = Mem::None;
        }
        0o250 => (r.read, r.write) = (own, own),
        0o251 | 0o716 | 0o717 => {
            (r.read, r.write) = (own, own);
            (r.mem, r.class) = (Mem::Other, Class::Block);
        }
        0o252 | 0o253 => {
            (r.read, r.write, r.kind) = (own, own, Kind::CondJump);
            r.class = Class::Count;
        }
        0o254 => {
            r.class = Class::Jump;
            r.kind = Kind::Jump;
            if a > 1 {
                (r.kind, r.mem, r.class) = (Kind::Serial, Mem::Other, Class::Privileged);
            }
        }
        0o255 => {
            r.class = Class::Jump;
            if a != 0 {
                r.kind = Kind::CondJump;
            }
        }
        0o260..=0o263 => {
            (r.address, r.write, r.mem) = (own, own, Mem::Other);
            r.class = Class::Stack;
            r.early = true;
            match op {
                0o260 => r.kind = Kind::Jump,
                0o261 if e < 16 => r.read = ac(e as usize),
                0o262 if e < 16 => r.write |= ac(e as usize),
                0o263 => r.kind = Kind::Return,
                _ => {}
            }
        }
        0o264 => (r.mem, r.kind, r.class) = (Mem::Write, Kind::Jump, Class::Jump),
        0o265 => {
            (r.write, r.kind, r.class) = (own, Kind::Jump, Class::Jump);
            r.early = true;
        }
        0o266 => {
            (r.read, r.write, r.mem) = (own, own, Mem::Write);
            (r.kind, r.class) = (Kind::Jump, Class::Jump);
        }
        0o267 => {
            (r.address, r.write, r.mem) = (own, own, Mem::Other);
            (r.kind, r.class) = (Kind::Jump, Class::Jump);
        }
        0o270..=0o277 => (r.read, r.write, r.class) = (own, both, Class::Add),
        0o300..=0o317 => {
            (r.read, r.class) = (own, Class::Compare);
            r.kind = skip(op);
        }
        0o320..=0o327 => {
            (r.read, r.class, r.kind) = (own, Class::Jump, jump(op));
            if r.kind != Kind::CondJump {
                r.read = 0;
            }
        }
        0o330..=0o337 => {
            (r.write, r.class, r.kind) = (own_if, Class::Compare, skip(op));
        }
        0o340..=0o347 | 0o360..=0o367 => {
            (r.read, r.write) = (own, own);
            (r.class, r.kind) = (Class::Count, jump(op));
            r.early = true;
        }
        0o350..=0o357 | 0o370..=0o377 => {
            (r.write, r.class, r.kind) = (own_if, Class::Count, skip(op));
        }
        0o400..=0o477 => {
            let f = (op >> 2) & 0o17;
            // SETZ, SETM, SETCM and SETO do not use the AC.
            let uses = !matches!(f, 0 | 3 | 0o14 | 0o17);
            r.read = if uses { own } else { 0 };
            r.write = both;
            r.class = Class::Logic;
            // SETMI has E. SETA and SETAI change nothing.
            r.early = op == 0o415;
        }
        0o500..=0o577 => {
            // HLL, HRL, HRR and HLR keep the other half of the destination.
            let merge = op & 0o30 == 0;
            (r.read, r.write) = match mode {
                0 | 1 => (if merge { own } else { 0 }, own),
                2 => (own, 0),
                _ => (0, own_if),
            };
            r.class = Class::Half;
            // HRRZI, HRROI, HRREI and the same forms of HRLxI.
            r.early = mode == 1 && !merge;
        }
        0o600..=0o677 => {
            r.read = own;
            r.write = if op & 0o60 == 0 { 0 } else { own };
            r.class = Class::Test;
            // Bits 6 and 7 of the opcode: 0 never skips.
            if op & 6 != 0 {
                r.kind = Kind::Skip;
            }
        }
        0o704 => (r.write, r.mem) = (own, Mem::Read),
        0o705 => (r.read, r.mem) = (own, Mem::Write),
        0o700..=0o702 => {
            (r.kind, r.mem, r.class) = (Kind::Serial, Mem::Other, Class::Privileged);
        }
        _ => {
            (r.read, r.write) = (own, own);
            (r.kind, r.mem, r.class) = (Kind::Serial, Mem::Other, Class::Io);
        }
    }
    // The operand is an AC.
    if e < 16 {
        let e = e as usize;
        match r.mem {
            Mem::Read => r.read |= ac(e),
            Mem::Write => r.write |= ac(e),
            Mem::Modify => (r.read, r.write) = (r.read | ac(e), r.write | ac(e)),
            Mem::Read2 => r.read |= pair(e),
            Mem::Write2 => r.write |= pair(e),
            Mem::None | Mem::Other => {}
        }
    }
    r
}

/// The skips by the low three bits of the opcode: 0 never skips.
fn skip(op: u16) -> Kind {
    if op & 7 == 0 { Kind::Seq } else { Kind::Skip }
}

/// The jumps by the low three bits of the opcode: 0 never, 4 always.
fn jump(op: u16) -> Kind {
    match op & 7 {
        0 => Kind::Seq,
        4 => Kind::Jump,
        _ => Kind::CondJump,
    }
}

/// The clocks that the execution takes after the first one. The basis: a
/// multiplier of DSP slices with 4 registers, a divider with 1 bit in each
/// clock, a floating point adder with 5 steps. They are assumptions of the
/// model, not measurements.
pub fn extra_clocks(op: u16) -> u32 {
    match op {
        0o133 => 0,
        0o122 | 0o126 | 0o127 => 2,
        0o132 => 2,
        0o140..=0o157 => 4,  // FAD, FSB
        0o160..=0o167 => 5,  // FMP
        0o170..=0o177 => 30, // FDV
        0o114 | 0o115 => 1,
        0o220..=0o227 => 3,
        0o230..=0o237 => 37,
        0o243..=0o247 => 1,
        0o251 | 0o716 | 0o717 => 2,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(name: &str) -> u16 {
        ins::OPS
            .iter()
            .find(|o| o.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .code
    }

    // By hand from the PRM 1982, chapter 2.
    #[test]
    fn the_operands_of_one_instruction_of_each_group() {
        for (name, a, e, read, address, write, kind, mem) in [
            ("MOVE", 1, 0o1000, 0, 0, 0o2, Kind::Seq, Mem::Read),
            ("MOVE", 1, 0o2, 0o4, 0, 0o2, Kind::Seq, Mem::Read),
            ("MOVEI", 1, 0o2, 0, 0, 0o2, Kind::Seq, Mem::None),
            ("MOVEM", 1, 0o1000, 0o2, 0, 0, Kind::Seq, Mem::Write),
            ("MOVES", 0, 0o1000, 0, 0, 0, Kind::Seq, Mem::Modify),
            ("MOVSS", 3, 0o1000, 0, 0, 0o10, Kind::Seq, Mem::Modify),
            ("ADDB", 2, 0o1000, 0o4, 0, 0o4, Kind::Seq, Mem::Modify),
            ("ADDM", 2, 0o3, 0o14, 0, 0o10, Kind::Seq, Mem::Modify),
            ("IDIVI", 5, 0o12, 0o40, 0, 0o140, Kind::Seq, Mem::None),
            ("SETZM", 0, 0o1000, 0, 0, 0, Kind::Seq, Mem::Write),
            ("SETZB", 4, 0o5, 0, 0, 0o60, Kind::Seq, Mem::Write),
            ("AND", 4, 0o1000, 0o20, 0, 0o20, Kind::Seq, Mem::Read),
            ("HRRM", 4, 0o1000, 0o20, 0, 0, Kind::Seq, Mem::Modify),
            ("HRRZM", 4, 0o1000, 0o20, 0, 0, Kind::Seq, Mem::Write),
            ("HRRZ", 4, 0o1000, 0, 0, 0o20, Kind::Seq, Mem::Read),
            ("HRR", 4, 0o1000, 0o20, 0, 0o20, Kind::Seq, Mem::Read),
            ("CAIN", 4, 0o5, 0o20, 0, 0, Kind::Skip, Mem::None),
            ("CAMN", 4, 0o5, 0o60, 0, 0, Kind::Skip, Mem::Read),
            ("SKIPE", 0, 0o1000, 0, 0, 0, Kind::Skip, Mem::Read),
            ("SKIPE", 1, 0o1000, 0, 0, 0o2, Kind::Skip, Mem::Read),
            ("AOS", 0, 0o1000, 0, 0, 0, Kind::Seq, Mem::Modify),
            ("SOJG", 1, 0o1000, 0o2, 0, 0o2, Kind::CondJump, Mem::None),
            ("JUMPA", 1, 0o1000, 0, 0, 0, Kind::Jump, Mem::None),
            ("TRNE", 1, 0o1000, 0o2, 0, 0, Kind::Skip, Mem::None),
            ("LSH", 1, 0o2, 0o2, 0, 0o2, Kind::Seq, Mem::None),
            ("LSHC", 1, 0o1000, 0o6, 0, 0o6, Kind::Seq, Mem::None),
            ("TDZ", 1, 0o1000, 0o2, 0, 0o2, Kind::Seq, Mem::Read),
            (
                "PUSHJ",
                0o17,
                0o1000,
                0,
                0o100000,
                0o100000,
                Kind::Jump,
                Mem::Other,
            ),
            (
                "POP",
                0o17,
                0o3,
                0,
                0o100000,
                0o100010,
                Kind::Seq,
                Mem::Other,
            ),
            (
                "POPJ",
                0o17,
                0,
                0,
                0o100000,
                0o100000,
                Kind::Return,
                Mem::Other,
            ),
            (
                "JFFO",
                0o17,
                0o1000,
                0o100000,
                0,
                0o1,
                Kind::CondJump,
                Mem::None,
            ),
            ("DMOVE", 0o17, 0o1000, 0, 0, 0o100001, Kind::Seq, Mem::Read2),
            ("ILDB", 1, 0o2, 0, 0o4, 0o6, Kind::Seq, Mem::Other),
            ("IDPB", 1, 0o1000, 0o2, 0, 0, Kind::Seq, Mem::Other),
        ] {
            let o = operands(op(name), a, e);
            assert_eq!(
                (o.read, o.address, o.write, o.kind, o.mem),
                (read, address, write, kind, mem),
                "{name} {a:o},{e:o}"
            );
        }
        assert_eq!(operands(0o254, 0, 0o1000).kind, Kind::Jump);
        assert_eq!(operands(0o254, 2, 0o1000).kind, Kind::Serial);
        assert_eq!(operands(0o255, 0, 0).kind, Kind::Seq);
        assert_eq!(operands(0o040, 0, 0).class, Class::Uuo);
        assert_eq!(operands(0o712, 0, 0).class, Class::Io);
    }
}
