//! The time base of the model (docs/time.md): RDTIME reads the MSEC
//! counter.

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

// RDTIME adds DBM input 2 to the time base of the workspace: bits 24 to 33
// of the MSEC counter, without its two low bits (DPM2 E165, E188: docs/
// data-path.md, "DBus and DBM"; inout, RDTIME). With the counter at 1237
// and the shortest ucycle_ns (1/65 535 ns, so that it does not change in
// the run), the low word is 1234.
#[test]
fn rdtime_reads_the_msec_counter() {
    let haltlp = label("HALTLP");
    let mut m = machine(FILLS[0]);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    m.set_ucycle_ns(ks10_machine::time::Increment::new(0, 1, 65_535).unwrap());
    m.time.set(0, 0, 0o1237, 0).unwrap();
    let i = |op: u64, ac: u64, e: u64| W36::wrap(op << 27 | ac << 23 | e);
    m.memory.set(0o1000, i(code("AOJL"), 1, 0o1000));
    let rdtim = pdp10::instructions::AC_OPS
        .iter()
        .find(|o| o.name == "RDTIM")
        .expect("RDTIM");
    m.memory
        .set(0o1001, i(u64::from(rdtim.code), u64::from(rdtim.ac), 0o100));
    m.memory.set(0o1002, i(code("JRST"), 0, 0o1002));
    m.ram_file[1] = W36::wrap((1 << 36) - 100);
    m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(0o1000));
    m.millisecond();
    m.csl.cont = true;
    m.csl.run = true;
    run_until(&mut m, 50, |m| !m.csl.halt_loop).unwrap();
    while m.instructions < 102 {
        m.step().unwrap();
    }
    assert_eq!(m.time.msec(), 0o1237);
    assert_eq!(
        m.memory[0o101].get(),
        0o1234,
        "low word {:o}",
        m.memory[0o101].get()
    );
}
