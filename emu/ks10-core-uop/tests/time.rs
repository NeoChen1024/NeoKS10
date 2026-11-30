//! The time base of the model at a rate other than the default
//! (`Machine::per_ms`, docs/emulator.md, "Time").

mod common;

use common::{FILLS, label, machine, run_until, symbol};
use ks10_core_uop::alu;
use pdp10::W36;

/// The code of an instruction of the table (spec/instructions.toml).
fn code(name: &str) -> u64 {
    let op = pdp10::instructions::OPS
        .iter()
        .find(|o| o.name == name)
        .expect(name);
    u64::from(op.code)
}

// RDTIME with 30 instructions for each µs: the hardware part of the time
// base counts 2^12 units in each millisecond (DPMC MSEC COUNT: docs/
// data-path.md, "DBus and DBM"; the counter of the model: docs/
// microcode-model.md, "Device time"), so after 15000 instructions, half
// of the first millisecond of 30000, it is 2048. The rate of 1000 would give 4088.
#[test]
fn rdtime_counts_at_the_rate_of_the_model() {
    let haltlp = label("HALTLP");
    let mut m = machine(FILLS[0]);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    m.per_ms = 30_000;
    let i = |op: u64, ac: u64, e: u64| W36::wrap(op << 27 | ac << 23 | e);
    m.memory.set(0o1000, i(code("AOJL"), 1, 0o1000));
    let rdtim = pdp10::instructions::AC_OPS
        .iter()
        .find(|o| o.name == "RDTIM")
        .expect("RDTIM");
    m.memory
        .set(0o1001, i(u64::from(rdtim.code), u64::from(rdtim.ac), 0o100));
    m.memory.set(0o1002, i(code("JRST"), 0, 0o1002));
    m.ram_file[1] = W36::wrap((1 << 36) - 15_000);
    m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(0o1000));
    m.millisecond();
    m.csl.cont = true;
    m.csl.run = true;
    run_until(&mut m, 50, |m| !m.csl.halt_loop).unwrap();
    while m.instructions < 15_002 {
        m.step().unwrap();
    }
    assert_eq!(
        m.memory[0o101].get(),
        2048,
        "low word {:o}",
        m.memory[0o101].get()
    );
}
