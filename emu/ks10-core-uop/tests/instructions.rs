//! One instruction on the model, compared with the software processor
//! `ks10-core-soft` (docs/microcode-model.md, "Single instructions").
//!
//! The model runs the power-up sequence into the halt loop. The test then
//! puts the instruction at 1000, the operands at 2000 and 2001 and the
//! ACs into block 0 of the RAM file, and sets the PC register of the 2901
//! to 1000. With CONTINUE set and RUN clear, the microcode does one
//! instruction and halts: it stores the halt code 2 in location 0 and PC
//! in location 1 (inout, HALTLP, CONT, NICOND code 5, HALTED, PWRON).
//!
//! `ks10-core-soft` runs the same instruction from the same state. The test compares
//! the ACs, PC, the program flags and the words at 2000 and 2001.
//!
//! `ks10-core-soft` does not copy the microcode: the two can differ by a
//! decision. Each such difference is a case of spec/impldef.toml with the
//! comparison `mask` for this run (`uop_soft`); the test leaves out the
//! fields of the case ([`masks`]). A new difference is a finding: record
//! it in the table with its sources, or correct the model or
//! `ks10-core-soft`. It is not a value to adjust (AGENTS.md, "Tests").

mod common;

use common::cases::{CODE, Case, E, all_cases};
use common::{FILLS, label, machine, run_until, symbol};
use ks10_core_soft::flags::Flags;
use ks10_core_uop::alu;
use ks10_core_uop::machine::Machine;
use pdp10::impldef::{self, Compare, Field, Operands};
use pdp10::{Half, W36};

/// The state after the instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    pc: u64,
    flags: u32,
    ac: [u64; 16],
    mem: [u64; 2],
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PC {:o} flags {:o} mem {:o} {:o} AC",
            self.pc, self.flags, self.mem[0], self.mem[1]
        )?;
        for a in self.ac {
            write!(f, " {a:o}")?;
        }
        Ok(())
    }
}

fn reference(c: &Case) -> Result<State, String> {
    let mut m = ks10_core_soft::Machine::new();
    for (k, &a) in c.ac.iter().enumerate() {
        m.ac[k] = W36::wrap(a);
    }
    m.mem.set(CODE, W36::wrap(c.inst));
    m.mem.set(E, W36::wrap(c.mem[0]));
    m.mem.set(E + 1, W36::wrap(c.mem[1]));
    m.flags = ks10_core_soft::flags::Flags(c.flags);
    m.pc = Half::wrap(CODE as u64);
    m.step().map_err(|s| format!("{s:?}"))?;
    Ok(State {
        pc: m.pc.get(),
        flags: m.flags.0,
        ac: m.ac.map(|w| w.get()),
        mem: [m.mem[E].get(), m.mem[E + 1].get()],
    })
}

/// The model in the halt loop after power-up.
fn halted(fill: alu::W40) -> Machine {
    let haltlp = label("HALTLP");
    let mut m = machine(fill);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    m
}

fn model(fill: alu::W40, c: &Case) -> Result<State, String> {
    let haltlp = label("HALTLP");
    // A machine has its own bus with the devices, so each case runs the
    // power-up sequence (about 640 microcycles).
    let mut m = halted(fill);
    for (k, &a) in c.ac.iter().enumerate() {
        m.ram_file[k] = W36::wrap(a);
    }
    m.memory.set(CODE, W36::wrap(c.inst));
    m.memory.set(E, W36::wrap(c.mem[0]));
    m.memory.set(E + 1, W36::wrap(c.mem[1]));
    // Design decision 2026-11-27: the test sets PC in the 2901 register.
    // The console starts a program with EXECUTE of a JRST (cmds.m80,
    // STCMD, EXINT), which reads the console register with an I/O cycle.
    m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(CODE as u64));
    // One tick of the 1 ms timer with 1 MSEC EN clear clears its flag.
    m.millisecond();
    m.flags = common::pc_flags(c.flags);
    // The "SI" command: CONTINUE without RUN (cmds.m80, SICMD: "I/O WRT
    // 212/1").
    m.csl.cont = true;
    m.csl.run = false;
    // Leave the halt loop, then run to its next entry.
    run_until(&mut m, 50, |m| !m.csl.halt_loop)?;
    run_until(&mut m, 20_000, |m| m.upc == haltlp && m.csl.halt_loop)?;
    if m.memory[0] != W36::wrap(2) {
        return Err(format!("halt code {:o}", m.memory[0].get()));
    }
    // The halt status block at 500 (inout, DUMP; simple, "ITS makes it
    // 500"): PC, ONE, MASK, XWD1 and T1 with the halt code.
    let hsb = |k: usize| m.memory[0o500 + k].get();
    let want = [
        (0o1, m.memory[1].get()),
        (0o7, 1),
        (0o12, 0o777777_777777),
        (0o15, 0o000001_000001),
        (0o17, 2),
    ];
    for (k, v) in want {
        if hsb(k) != v {
            return Err(format!("halt status block +{k:o}: {:o}, not {v:o}", hsb(k)));
        }
    }
    Ok(State {
        pc: m.memory[1].get() & 0o777777,
        flags: common::ks10_flags(m.flags),
        ac: std::array::from_fn(|k| m.ram_file[k].get()),
        mem: [m.memory[E].get(), m.memory[E + 1].get()],
    })
}

const TRAPS: u32 = Flags::TRAP1 | Flags::TRAP2;
const CARRIES: u32 = Flags::CRY0 | Flags::CRY1;

/// The operands of a case for the predicates of spec/impldef.toml.
fn operands(c: &Case) -> Operands {
    let word = |x: u64| match x {
        0..0o20 => c.ac[x as usize],
        x if x == E as u64 => c.mem[0],
        x if x == E as u64 + 1 => c.mem[1],
        _ => 0,
    };
    let y = c.inst & 0o777777;
    Operands {
        inst: W36::wrap(c.inst),
        ac: c.ac.map(W36::wrap),
        e: [word(y), word((y + 1) & 0o777777)].map(W36::wrap),
        flags: c.flags,
    }
}

/// The masks of spec/impldef.toml for a case: the name of each table
/// case with the comparison `mask` in this run, and its flags. A table
/// case that says that this run makes no such case, or a field that the
/// test cannot leave out, is an error of the table.
fn masks(c: &Case) -> Result<Vec<(&'static str, u32)>, String> {
    let mut v = Vec::new();
    for (t, cmp) in impldef::matching(impldef::Run::UopSoft, &operands(c)) {
        match cmp {
            Compare::Exact => {}
            Compare::Mask => {
                let mut m = 0;
                for f in t.differs {
                    match f {
                        Field::Flags(bits) => m |= impldef::flag_mask(bits),
                        _ => return Err(format!("{}: the test cannot mask {f:?}", t.name)),
                    }
                }
                v.push((t.name, m));
            }
            Compare::Skip | Compare::NotGenerated => {
                return Err(format!(
                    "spec/impldef.toml: {} is {cmp:?} in uop_soft",
                    t.name
                ));
            }
        }
    }
    Ok(v)
}

/// Do the two states agree without the flags of the masks?
fn agree(masks: &[(&'static str, u32)], got: &State, want: &State) -> bool {
    let m = masks.iter().fold(0, |m, (_, f)| m | f);
    let (mut got, mut want) = (got.clone(), want.clone());
    got.flags &= !m;
    want.flags &= !m;
    got == want
}

#[test]
fn single_instructions_agree_with_the_software_processor() {
    let mut stops = Vec::new();
    let mut differences = Vec::new();
    let mut known = std::collections::BTreeMap::new();
    let mut known_cases = 0;
    let mut table = Vec::new();
    for fill in FILLS {
        for c in all_cases() {
            let m = match masks(&c) {
                Ok(m) => m,
                Err(e) => {
                    table.push(format!("{}: {e}", c.name));
                    continue;
                }
            };
            let want = reference(&c).expect(&c.name);
            let got = model(fill, &c);
            match got {
                Ok(got) if got == want => {}
                Ok(got) if agree(&m, &got, &want) => {
                    known_cases += 1;
                    for (why, _) in &m {
                        *known.entry(*why).or_insert(0) += 1;
                    }
                }
                Ok(got) => differences.push(format!(
                    "{} (fill {:o}):\n  model {got}\n  ks10  {want}",
                    c.name,
                    fill.get()
                )),
                Err(e) => stops.push(format!("{} (fill {:o}): {e}", c.name, fill.get())),
            }
        }
    }
    let n = 2 * all_cases().len();
    let k = known_cases;
    println!(
        "{} cases: {} agree, {k} known differences, {} differ, {} stop",
        n,
        n - k - differences.len() - stops.len(),
        differences.len(),
        stops.len()
    );
    for (why, count) in &known {
        println!("spec/impldef.toml, masked in {count}: {why}");
    }
    for t in &table {
        println!("TABLE {t}");
    }
    for s in &stops {
        println!("STOP {s}");
    }
    for d in &differences {
        println!("DIFF {d}");
    }
    assert!(differences.is_empty() && stops.is_empty() && table.is_empty());
}

/// A mask takes out only its own flags.
#[test]
fn a_mask_hides_only_its_flags() {
    let want = State {
        pc: 0o1001,
        flags: 0,
        ac: [0; 16],
        mem: [0; 2],
    };
    let trap = State {
        flags: Flags::TRAP1,
        ..want.clone()
    };
    let carry = State {
        flags: Flags::CRY0,
        ..want.clone()
    };
    let pc = State {
        pc: 0o1002,
        ..trap.clone()
    };
    let m = [("t", Flags::TRAP1)];
    assert!(agree(&m, &trap, &want));
    assert!(!agree(&[], &trap, &want));
    assert!(!agree(&m, &carry, &want));
    assert!(!agree(&m, &pc, &want));
}

/// The flag rules of the microcode that `ks10-core-soft` does not have
/// (the masks of spec/impldef.toml), on the model alone. The expected flags come from the
/// reading of DPE9 and the microcode in docs/discrepancies.md ("Trap 1 and
/// Trap 2: each flag word loads them", "DMOVN: the carry flags of the
/// complement", "DMUL: the carry flags of QMULT").
#[test]
fn the_flag_rules_of_the_microcode() {
    const N: u64 = 0o777777_777777;
    let e = E as u64;
    let case = |op: u64, ac: Vec<(usize, u64)>, mem: [u64; 2], flags: u32| {
        let mut c = Case {
            name: format!("{op:o}"),
            inst: op << 27 | 1 << 23 | e,
            ac: [0; 16],
            mem,
            flags,
        };
        for (k, v) in ac {
            c.ac[k] = v;
        }
        c
    };
    let cases = [
        // ADD without overflow: AD FLAGS clears both trap flags.
        (case(0o270, vec![(1, 1)], [1, 0], TRAPS), 0),
        // POP with overflow: SET PDL OV sets Trap 2 and clears Trap 1.
        (
            case(0o262, vec![(1, 0o000000_002000)], [3, 0], TRAPS),
            Flags::TRAP2,
        ),
        // ASH 1,2 of 200000,,000001: the first step overflows, the last
        // does not. Overflow stays, Trap 1 is the last step.
        (
            Case {
                inst: 0o240 << 27 | 1 << 23 | 2,
                ..case(0o240, vec![(1, 0o200000_000001)], [0, 0], 0)
            },
            Flags::AROV,
        ),
        // DMOVN with a low word not 0: the complement sets the carries.
        (case(0o121, vec![], [0, 5], 0), CARRIES),
        // DMUL: a negative partial product sets the carries.
        (
            case(
                0o116,
                vec![(1, N), (2, 2)],
                [0o377777_777777, 0o123456_654321],
                0,
            ),
            CARRIES,
        ),
        // DMUL of (-2^70)^2: Overflow, Carry 1 and Trap 1.
        (
            case(0o116, vec![(1, 1 << 35)], [1 << 35, 0], 0),
            Flags::AROV | Flags::CRY1 | Flags::TRAP1,
        ),
    ];
    for (c, want) in cases {
        let got = model(FILLS[0], &c).expect(&c.name);
        assert_eq!(got.flags, want, "{}", c.name);
    }
}

/// FDV and its forms on normalized operands where SIMH and
/// `ks10-core-soft` differ in bit 35 of the quotient (docs/discrepancies.md,
/// "FDV: the quotient"). The operands come from the differential run
/// (`oracle.rs` with KS10_ORACLE_NOSKIP, the seeds in the comments). The
/// expected quotient is the one of `ks10-core-soft` and KLH10, which agree
/// in all FDV cases; the model runs the microcode (flt.5, FDV to SNORM).
#[test]
fn fdv_quotients_of_the_microcode() {
    let e = E as u64;
    // (opcode, E, AC 1, C(E), quotient of ks10-core-soft and KLH10, of SIMH)
    let cases: [(u64, u64, u64, u64, u64, u64); 4] = [
        // Seed 79: FDV.
        (
            0o170,
            e,
            0o152653_256164,
            0o631006_651626,
            0o573116_702671,
            0o573116_702672,
        ),
        // Seeds 653 and 674: FDVR.
        (
            0o174,
            e,
            0o774366_303164,
            0o777020_733517,
            0o203422_547146,
            0o203422_547147,
        ),
        (
            0o174,
            e,
            0o247614_660076,
            0o566056_311007,
            0o541113_472655,
            0o541113_472656,
        ),
        // Seed 1192: FDVRI, the operand E,,0.
        (
            0o175,
            0o707117,
            0o031525_527251,
            0,
            0o636153_774040,
            0o636153_774041,
        ),
    ];
    for (op, ea, dividend, divisor, want, simh) in cases {
        let mut ac = [0; 16];
        ac[1] = dividend;
        let c = Case {
            name: format!("{op:o} {dividend:012o} {divisor:012o}"),
            inst: op << 27 | 1 << 23 | ea,
            ac,
            mem: [divisor, 0],
            flags: 0,
        };
        let got = model(FILLS[0], &c).expect(&c.name);
        assert_eq!(got.ac[1], want, "{}: SIMH gives {simh:012o}", c.name);
    }
}

// The flags of the cases (`cases::flag`) have the form of the flags of
// `ks10-core-soft`, so that the cases give both the same flags.
#[test]
fn case_flags_are_those_of_the_soft_core() {
    use ks10_core_soft::flags::Flags as F;
    use ks10_core_uop::cases::flag;
    let pairs = [
        (flag::AROV, F::AROV),
        (flag::CRY0, F::CRY0),
        (flag::CRY1, F::CRY1),
        (flag::FOV, F::FOV),
        (flag::FPD, F::FPD),
        (flag::USER, F::USER),
        (flag::USERIO, F::USERIO),
        (flag::OIP, F::OIP),
        (flag::TRAP2, F::TRAP2),
        (flag::TRAP1, F::TRAP1),
        (flag::FXU, F::FXU),
        (flag::NODIV, F::NODIV),
        (flag::ALL, F::ALL),
    ];
    for (a, b) in pairs {
        assert_eq!(a, b);
    }
}
