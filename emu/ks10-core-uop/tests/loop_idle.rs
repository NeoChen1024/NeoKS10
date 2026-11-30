//! The passes of a short loop at once (`Machine::step_idle`,
//! `loop_passes`): a loop that leaves the state as it is goes at once up
//! to the next device deadline, and the run then has the state of a run
//! with `step` alone, at the same instruction count. A loop that changes
//! the state goes one instruction at a time.

mod common;

use common::{FILLS, machine};
use ks10_core_uop::machine::Machine;
use ks10_machine::boot::Processor;
use pdp10::W36;
use pdp10::instructions::OPS;

fn op(name: &str) -> u64 {
    u64::from(OPS.iter().find(|o| o.name == name).unwrap().code) << 27
}

/// A model with `program` (address, word) loaded and started at the
/// first address, and AC 17 set to `p` by a MOVEI before it.
fn started(program: &[(u32, u64)]) -> Machine {
    let mut m = machine(FILLS[0]);
    m.master_reset();
    // 777: MOVEI 17,3000 (the stack pointer), then the program at 1000.
    m.memory
        .set(0o777, W36::wrap(op("MOVEI") | 0o17 << 23 | 0o3000));
    for &(a, w) in program {
        m.memory.set(a as usize, W36::wrap(w));
    }
    m.start_at(0o777);
    m
}

/// The counts: instructions, ticks (2 + T) and the time base.
type Counts = (u64, u64, ks10_machine::time::TimeBase);

/// The state that two runs must share.
fn state(
    m: &Machine,
) -> (
    Counts,
    u64,
    Vec<W36>,
    Vec<W36>,
    Option<ks10_core_uop::record::Record>,
) {
    (
        (m.instructions, m.ticks, m.time),
        m.cycles,
        (0..16).map(|k| m.ac(k)).collect(),
        (0..0o4000).map(|a| m.memory[a]).collect(),
        m.record,
    )
}

/// Run to instruction `n` with `step_idle` (limit `n`) or with `step`.
/// Returns the instructions that `step_idle` did at once.
fn run(m: &mut Machine, n: u64, idle: bool) -> u64 {
    let mut at_once = 0;
    while m.instructions < n {
        if idle {
            at_once += m.step_idle(n).unwrap();
        } else {
            m.step().unwrap();
        }
    }
    // The end of the last instruction.
    while !m.record.is_some_and(|r| r.count == m.instructions) {
        m.step().unwrap();
    }
    at_once
}

fn compare(program: &[(u32, u64)], n: u64) -> u64 {
    let mut a = started(program);
    let mut b = started(program);
    let at_once = run(&mut a, n, true);
    run(&mut b, n, false);
    let (sa, sb) = (state(&a), state(&b));
    assert_eq!(
        (sa.0, sa.1, &sa.2, sa.4),
        (sb.0, sb.1, &sb.2, sb.4),
        "counts, ACs and record after {n} instructions"
    );
    assert!(sa.3 == sb.3, "memory after {n} instructions");
    at_once
}

// SKIPN 2000 and JRST 1000 wait for a word that does not change; the 1 ms
// clock gives the deadlines.
#[test]
fn a_wait_loop_goes_at_once() {
    let at_once = compare(
        &[
            (0o1000, op("SKIPN") | 0o2000),
            (0o1001, op("JRST") | 0o1000),
        ],
        300_000,
    );
    assert!(at_once > 250_000, "{at_once} instructions at once");
}

// PUSHJ 17,1010 writes the same return word at 3001 in each pass.
#[test]
fn a_loop_that_writes_the_same_word_goes_at_once() {
    let at_once = compare(
        &[
            (0o1000, op("PUSHJ") | 0o17 << 23 | 0o1010),
            (0o1001, op("JRST") | 0o1000),
            (0o1010, op("POPJ") | 0o17 << 23),
        ],
        300_000,
    );
    assert!(at_once > 250_000, "{at_once} instructions at once");
}

// AOS 2000 changes memory in each pass, and AOJA 1 an AC.
#[test]
fn a_loop_that_counts_goes_one_by_one() {
    assert_eq!(
        compare(
            &[(0o1000, op("AOS") | 0o2000), (0o1001, op("JRST") | 0o1000),],
            100_000,
        ),
        0
    );
    assert_eq!(
        compare(
            &[
                (0o1000, op("AOJA") | 1 << 23 | 0o1001),
                (0o1001, op("JRST") | 0o1000),
            ],
            100_000,
        ),
        0
    );
}
