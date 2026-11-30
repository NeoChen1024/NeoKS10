//! The start of the model at an instruction boundary (design decision 2
//! of docs/checkpoint.md): does the run depend on a register of the data
//! path that the checkpoint does not have?
//!
//! Machine A boots ITS as `its_boot.rs` does. At each count of `FORKS`,
//! a second machine B starts from the state of A: B has the other fill of
//! the power-up state, a reset (the microcode reaches the halt loop), the
//! memory, the console and the devices of A, a copy of the disk image of
//! that moment, random values in the 2901 registers that the checkpoint
//! does not have, and the processor state of A
//! (`Machine::set_processor_state`). Then both run `SPAN` instructions
//! with the same CTY input. The record of each instruction (PC, flags,
//! ACs) and the CTY output must agree, and the state hash at the end (the
//! processor state with the time base, and the memory). The time base
//! can differ for one instruction after a fork with a due 1 ms tick: the
//! `START` word of B latches the copy of the 1 ms flag for the fetch (DPM6
//! E16), and A completes the fetch of its NICOND word with the latch of an
//! earlier word. B can thus take the tick in the page fail of the first
//! fetch, and A in that of the second (itspag, `PF-INT`). The checkpoint
//! does not have the page table, so B starts with a clear table. Its
//! refills take microcycles, and each microcycle is device time
//! (docs/time.md), so A clears its table before the NICOND word of the
//! fork, which starts the fetch of the next instruction.
//!
//! The test needs `KS10_ITS_DISK` (`make microcode` sets it).

mod common;

use std::path::{Path, PathBuf};

use common::{FILLS, machine};
use ks10_core_uop::alu::W40;
use ks10_core_uop::fields::u;
use ks10_core_uop::machine::Machine;
use ks10_machine::boot::{self, Processor};
use ks10_machine::console::Script;
use ks10_machine::unibus::Io;

/// `SPEC/NICOND` (ks10, `SPEC`: `NICOND=15`).
const SPEC_NICOND: u32 = 0o15;

/// The instruction counts of the forks: the boot loader, the salvager, the
/// start of ITS, the system job, the login and the listing (the counts
/// of the model at 40 ns for each microcycle: IN OPERATION after about 16
/// million, the login after about 520.5 million and the listing after
/// about 520.6 million with the idle passes, `tests/its_boot.rs`). With
/// `true`, the fork
/// waits for a boundary at which a 1 ms tick is due: the 1 ms flag is set
/// and the microcode has not taken it.
const FORKS: &[(u64, bool)] = &[
    (300_000, false),
    (3_000_000, false),
    (3_100_000, true),
    (12_000_000, false),
    (19_500_000, false),
    (19_700_000, true),
    (60_000_000, false),
    (520_000_000, false),
    (520_100_000, true),
    (520_420_000, false),
    (520_500_000, false),
];

/// The instructions that both machines run after a fork.
const SPAN: u64 = 300_000;

const LIMIT: u64 = 1_000_000_000;

/// The 2901 registers of the ITS microcode that are not in the processor
/// state (ks10, field `A`): the work registers.
const WORK_REGISTERS: &[&str] = &["HR", "AR", "ARX", "BR", "BRX", "T0", "T1"];

fn open(p: &Path) -> std::fs::File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(p)
        .expect("open the copy")
}

fn tmp(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// xorshift64 (Marsaglia 2003): random values for the work registers.
fn next(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

/// Machine B from the state of `a` at an instruction boundary.
fn twin(a: &Machine, disk: &Path, k: usize) -> (Machine, PathBuf) {
    let copy = tmp(&format!("uop-resume-{k}.dsk"));
    std::fs::copy(disk, &copy).expect("copy the disk image");
    let mut b = machine(FILLS[1]);
    b.master_reset();
    assert!(b.csl.halt_loop, "the reset reaches the halt loop");
    b.memory.set_from(0, a.memory.data());
    let io: Io = serde_json::from_str(&serde_json::to_string(&a.io).unwrap()).unwrap();
    b.io = io;
    if let Some(d) = &mut b.io.disk.drives[0] {
        d.file = Some(open(&copy));
    }
    b.cty = a.cty.clone();
    let mut x = 0x9E37_79B9_7F4A_7C15 ^ k as u64;
    for name in WORK_REGISTERS {
        let i = common::symbol("A", name);
        b.alu.reg[i] = W40::wrap(next(&mut x));
    }
    b.alu.q = W40::wrap(next(&mut x));
    (b.sc, b.fe) = (
        (next(&mut x) & 0o1777) as u16,
        (next(&mut x) & 0o1777) as u16,
    );
    b.mb = pdp10::W36::wrap(next(&mut x));
    b.stack
        .iter_mut()
        .for_each(|s| *s = (next(&mut x) & 0o3777) as u16);
    b.sp = (next(&mut x) & 0o17) as u8;
    b.set_processor_state(&a.processor_state().unwrap(), true)
        .unwrap();
    (b, copy)
}

/// Step to the end of the next instruction; returns its record.
fn instruction(m: &mut Machine) -> Result<ks10_core_uop::record::Record, String> {
    for _ in 0..10_000_000 {
        m.step().map_err(|e| format!("{e:?}"))?;
        if let Some(r) = m.record.take() {
            return Ok(r);
        }
    }
    Err(format!("no instruction, at {:04o}", m.upc))
}

/// Run both machines `SPAN` instructions. Returns the first difference.
fn compare(a: &mut Machine, sa: &mut Script, b: &mut Machine, sb: &mut Script) -> Option<String> {
    for n in 0..SPAN {
        sa.tick(a.instructions, &mut a.cty);
        sb.tick(b.instructions, &mut b.cty);
        let ra = instruction(a);
        let rb = instruction(b);
        let (ra, rb) = match (ra, rb) {
            (Ok(ra), Ok(rb)) => (ra, rb),
            (ra, rb) => return Some(format!("instruction {n}: A {ra:?}, B {rb:?}")),
        };
        let what = if a.instructions != b.instructions {
            Some(format!(
                "instructions {} and {}",
                a.instructions, b.instructions
            ))
        } else if ra.pc != rb.pc {
            Some(format!(
                "PC {} and {}",
                ra.pc.halves_text(),
                rb.pc.halves_text()
            ))
        } else if ra.flags != rb.flags {
            Some(format!(
                "flags {:06o} and {:06o}",
                ra.flags.get(),
                rb.flags.get()
            ))
        } else if ra.ac != rb.ac {
            Some("ACs".into())
        } else if a.cty.output != b.cty.output {
            Some("CTY output".into())
        } else {
            None
        };
        if let Some(w) = what {
            return Some(format!(
                "instruction {n} after the fork (PC of A {}): {w}",
                ra.pc.halves_text()
            ));
        }
    }
    let (sa_, sb_) = (a.processor_state().unwrap(), b.processor_state().unwrap());
    if sa_.hash(a.memory.data()) != sb_.hash(b.memory.data()) {
        let words = a
            .memory
            .data()
            .iter()
            .zip(b.memory.data())
            .filter(|(x, y)| x != y)
            .count();
        let first = a
            .memory
            .data()
            .iter()
            .zip(b.memory.data())
            .position(|(x, y)| x != y);
        return Some(format!(
            "state hash at the end: processor states equal {}, {words} memory words differ, the first at {:?}",
            sa_ == sb_,
            first.map(|f| format!("{f:o}"))
        ));
    }
    None
}

#[test]
fn the_model_starts_at_an_instruction_boundary() {
    let Some(src) = std::env::var_os("KS10_ITS_DISK") else {
        println!("SKIPPED: resume: KS10_ITS_DISK is not set");
        return;
    };
    let disk = tmp("uop-resume-a.dsk");
    std::fs::copy(&src, &disk).expect("copy the disk image");
    let mut a = machine(FILLS[0]);
    a.io.disk.attach(0, open(&disk), false);
    boot::boot_disk(&mut a, 0).expect("BT on the model");
    let mut script = Script::default();
    script.answer("DSKDMP", "its\r");
    script.answer("\r", "\x1bg");
    script.answer("DELRNM", "\x1a");
    script.answer("Fair", ":login neoks\r");
    script.answer("LOGIN  NEOKS", ":listf sys;\r");
    let mut results = Vec::new();
    let mut forks = FORKS.iter().copied().enumerate().peekable();
    let mut last = u64::MAX;
    // A cleared its page table before the NICOND word of this boundary.
    let mut fresh = false;
    while a.instructions < LIMIT {
        let Some(&(k, (at, tick))) = forks.peek() else {
            break;
        };
        if a.instructions != last {
            last = a.instructions;
            script.tick(a.instructions, &mut a.cty);
        }
        if fresh && a.processor_state().is_ok() && (!tick || a.one_ms) {
            forks.next();
            fresh = false;
            let start = a.instructions;
            // The record of the last instruction before the fork.
            a.record = None;
            let (mut b, copy) = twin(&a, &disk, k);
            let mut sb = script.clone();
            let r = compare(&mut a, &mut script, &mut b, &mut sb);
            println!(
                "fork {k} at {start}{}: {}",
                if tick { " (1 ms tick due)" } else { "" },
                r.as_deref().unwrap_or("the same run")
            );
            results.push(r);
            drop(b);
            let _ = std::fs::remove_file(&copy);
            continue;
        }
        // From the count of the fork, A runs microcycle by microcycle. B
        // starts with a clear page table (`set_processor_state`) and the
        // fetch of `START`, and its refills take microcycles of device
        // time (docs/time.md). So A clears its table before each NICOND
        // word, which starts the next fetch (simple, `NICOND`): the two
        // runs then have the same refills. A fork that waits for a tick
        // goes on to the next boundary.
        if a.instructions >= at {
            let nicond = a.cram()[usize::from(a.upc)].get(u::SPEC) == SPEC_NICOND;
            if nicond {
                a.clear_page_table();
            }
            let n = a.instructions;
            a.step().expect("a step of A");
            fresh = nicond && a.instructions == n + 1;
            continue;
        }
        let limit = script.due(&a.cty).unwrap_or(u64::MAX).min(at);
        a.step_idle(limit).expect("a step of A");
    }
    let _ = std::fs::remove_file(&disk);
    let out = String::from_utf8_lossy(&a.cty.output);
    assert!(
        results.len() == FORKS.len(),
        "{} forks of {}; CTY: {out}",
        results.len(),
        FORKS.len()
    );
    assert!(results.iter().all(Option::is_none), "a run differs");
}

/// A processor state with a different value in each field, in its range
/// (as in the test of `ks10-core-soft`), at count 98765 with a 1 ms tick
/// due. The model gives no rate and no count of a tick (`per_ms` and
/// `last_tick` 0).
fn odd_state() -> ks10_machine::state::ProcState {
    use pdp10::{Half, W36};
    let w = |v: u64| W36::wrap(v);
    ks10_machine::state::ProcState {
        ac: (0..128).map(|i| w(0o1000 + i)).collect(),
        pc: Half::wrap(0o1234),
        flags: Half::wrap(0o210000 | 0o200), // CRY0, USER, TRAP1
        oneproc: 2,
        apr_enables: 0o21,
        apr_flags: 0o44,
        apr_level: 5,
        pi_on: true,
        pi_active: 0o101,
        pi_requested: 0o2,
        pi_in_progress: 0o40,
        paging: true,
        ebr: w(0o400000_001000),
        ubr: w(0o002400_003000),
        dbr: vec![w(0o11), w(0o22), w(0o33), w(0o44)],
        hsb: w(0o376000),
        pcst: w(0o777770_000500),
        time: vec![w(1), w(0o123456_701234)],
        period: w(0o10000),
        ttg: w(0o7000),
        quantum: w(0o55),
        count: 98765,
        last_tick: 0,
        per_ms: 0,
        time_ns: 123_456_789,
        time_rem: 1,
        msec: 0o1234,
        msec_rem: 12_345,
        ucycle_q: 6,
        ucycle_r: 2,
        ucycle_d: 3,
        tick_due: true,
    }
}

fn reset_machine() -> Machine {
    let mut m = machine(FILLS[1]);
    m.master_reset();
    assert!(m.csl.halt_loop);
    m
}

// A state that is set comes back the same, the AC blocks and the PI
// hardware follow it, and the tick that is due is raised.
#[test]
fn the_processor_state_of_the_model_comes_back() {
    let s = odd_state();
    let mut m = reset_machine();
    m.set_processor_state(&s, true).unwrap();
    assert_eq!((m.cur_block, m.prev_block), (2, 4));
    assert!(m.one_ms, "the tick is due");
    // The counter is not below one increment (820/30 000 counts): the tick
    // did not come in the NICOND word, and the copy took it.
    assert!(m.one_ms_sync);
    assert_eq!(m.processor_state().unwrap(), s);
    // LOADPI (inout): .NOT. (PI.RH AND PI.LH ,, PI.RH) with PI =
    // 2 ,, 40 * 400 + 200 + 101.
    let rh: u64 = (0o40 << 8) | 0o200 | 0o101;
    let t0 = ((rh & 2) << 18) | rh;
    assert_eq!(m.pi.get(), !t0 & 0o777777_777777);
    let mut bad = s.clone();
    bad.apr_level = 8;
    assert!(reset_machine().set_processor_state(&bad, true).is_err());
    assert!(
        machine(FILLS[0]).set_processor_state(&s, true).is_err(),
        "not in the halt loop"
    );
}

// The microcode continues at the NICOND dispatch (simple, NICOND): a trap
// that is due comes first (TRAP 1 at =0011, TRAP 1 and 2 at =0001), and
// without one the processor starts at START (=0111), which fetches at
// PC.
#[test]
fn a_due_trap_comes_before_the_next_instruction() {
    let nicond = common::label("NICOND");
    let mut s = odd_state();
    let mut m = reset_machine();
    m.set_processor_state(&s, true).unwrap();
    assert_eq!(m.upc, nicond | 0o3, "TRAP 1");
    assert!(m.trap_cycle);
    s.flags = pdp10::Half::wrap(0o210000 | 0o600);
    let mut m = reset_machine();
    m.set_processor_state(&s, true).unwrap();
    assert_eq!(m.upc, nicond | 0o1, "TRAP 1 and TRAP 2");
    s.flags = pdp10::Half::wrap(0o210000);
    let mut m = reset_machine();
    m.set_processor_state(&s, true).unwrap();
    assert_eq!(m.upc, common::label("START"));
    assert_eq!(common::label("START"), nicond | 0o7);
    assert!(!m.trap_cycle);
    // Without paging the traps are off (TRAP EN and APR enable 22).
    s.flags = pdp10::Half::wrap(0o210000 | 0o200);
    s.paging = false;
    let mut m = reset_machine();
    m.set_processor_state(&s, true).unwrap();
    assert_eq!(m.upc, common::label("START"));
}
