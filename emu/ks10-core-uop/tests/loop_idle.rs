//! The passes of a short loop at once (`Machine::step_idle`,
//! `loop_passes`): a loop that leaves the state as it is goes at once up
//! to the next device deadline, and the run then has the state of a run
//! with `step` alone, at the same instruction count. A loop that changes
//! the state goes one instruction at a time.

mod common;

use common::{FILLS, machine};
use ks10_core_uop::machine::{Increment, Machine};
use ks10_machine::boot::Processor;
use pdp10::W36;
use pdp10::instructions::OPS;

fn op(name: &str) -> u64 {
    u64::from(OPS.iter().find(|o| o.name == name).unwrap().code) << 27
}

/// A model with `program` (address, word) loaded and started at the
/// first address, and AC 17 set to `p` by a MOVEI before it.
fn started(program: &[(u32, u64)], ucycle_ns: &str) -> Machine {
    let mut m = machine(FILLS[0]);
    m.set_ucycle_ns(Increment::parse(ucycle_ns).unwrap());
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
    compare_at(program, n, "40")
}

/// `compare` with `ucycle_ns` ns for each microcycle.
fn compare_at(program: &[(u32, u64)], n: u64, ucycle_ns: &str) -> u64 {
    let mut a = started(program, ucycle_ns);
    let mut b = started(program, ucycle_ns);
    let at_once = run(&mut a, n, true);
    run(&mut b, n, false);
    let (sa, sb) = (state(&a), state(&b));
    assert_eq!(
        (sa.0, sa.1, &sa.2, sa.4),
        (sb.0, sb.1, &sb.2, sb.4),
        "counts, ACs and record after {n} instructions at {ucycle_ns} ns"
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

// A wait for a change of RDTIME: the loop reads DBM input 2, bits 24-33 of
// the MSEC counter, which change each 4 counts of 4.1 MHz (975.6 ns). At a
// small ucycle_ns, passes A and B read the same value, but a later pass
// reads a new one and leaves the loop. The passes at once must end before
// that change. 1000: RDTIME 2000; MOVE 3,2001; then 1002: RDTIME 2000;
// MOVE 1,2001; CAMN 1,3; JRST 1002; 1006: AOJA 5,1006.
#[test]
fn a_wait_for_rdtime_leaves_at_the_change_of_the_count() {
    let rdtime = 0o702u64 << 27 | 4 << 23;
    let program = [
        (0o1000u32, rdtime | 0o2000),
        (0o1001, op("MOVE") | 3 << 23 | 0o2001),
        (0o1002, rdtime | 0o2000),
        (0o1003, op("MOVE") | 1 << 23 | 0o2001),
        (0o1004, op("CAMN") | 1 << 23 | 3),
        (0o1005, op("JRST") | 0o1002),
        (0o1006, op("AOJA") | 5 << 23 | 0o1006),
    ];
    for t in ["40", "10/3", "1/25"] {
        compare_at(&program, 200_000, t);
    }
}
