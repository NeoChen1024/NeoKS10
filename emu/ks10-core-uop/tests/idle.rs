//! The passes of the idle loop at once (`Machine::step_idle`) give the
//! state of the same passes one by one (`Machine::step`).
//!
//! The test boots ITS from the disk image of the ITS build twice, with
//! the answers of `tests/its_boot.rs`, up to the listing of `SYS;`: once
//! with `step` and once with `step_idle`. ITS is idle for most of the
//! boot after "IN OPERATION" (docs/microcode-model.md, "Time and the boot
//! of ITS"), and three of the answers come while it is idle. The two
//! runs must end at the same instruction count with the same state and
//! the same CTY output. The test needs `KS10_ITS_DISK` (`make microcode`
//! sets it).

mod common;

use std::path::Path;

use common::{FILLS, label, machine, run_until, symbol};
use ks10_core_uop::alu;
use ks10_core_uop::machine::Machine;
use ks10_machine::boot;
use ks10_machine::console::Script;
use pdp10::W36;

/// The longest run, in instructions. The listing comes after about 521
/// million (`tests/its_boot.rs`).
const LIMIT: u64 = 1_000_000_000;

fn run(name: &str, idle: bool) -> (Machine, u64) {
    let src = std::env::var_os("KS10_ITS_DISK").expect("KS10_ITS_DISK");
    let copy = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::copy(&src, &copy).expect("copy the disk image");
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&copy)
        .expect("open the copy");
    let mut m = machine(FILLS[0]);
    m.io.disk.attach(0, f, false);
    boot::boot_disk(&mut m, 0).expect("BT on the model");
    let mut script = Script::default();
    script.answer("DSKDMP", "its\r");
    script.answer("\r", "\x1bg");
    script.answer("DELRNM", "\x1a");
    script.answer("Fair", ":login neoks\r");
    script.answer("LOGIN  NEOKS", ":listf sys;\r");
    let (mut last, mut seen) = (u64::MAX, 0);
    let mut skipped = 0;
    while m.instructions < LIMIT {
        if m.instructions != last {
            last = m.instructions;
            script.tick(m.instructions, &mut m.cty);
            if m.cty.output.len() != seen {
                seen = m.cty.output.len();
                if m.cty.output.windows(11).any(|w| w == b"FREE BLOCKS") {
                    break;
                }
            }
        }
        if idle {
            let limit = script.due(&m.cty).unwrap_or(u64::MAX);
            skipped += m.step_idle(limit).expect("a step");
        } else {
            m.step().expect("a step");
        }
    }
    let _ = std::fs::remove_file(&copy);
    (m, skipped)
}

/// The state of the model that a run can change, as text.
fn state(m: &Machine) -> Vec<String> {
    let mut v = vec![
        format!("alu {:?}", m.alu),
        format!("e603 {:?}", m.e603),
        format!("upc {:o} stack {:?} sp {}", m.upc, m.stack, m.sp),
        format!(
            "sc {:o} fe {:o} ir {:o} ac {} xr {}",
            m.sc, m.fe, m.ir, m.ac, m.xr
        ),
        format!("blocks {} {}", m.cur_block, m.prev_block),
        format!(
            "vma {:o} {:?} {} {:o}",
            m.vma.get(),
            m.vma_flags,
            m.vma_sweep,
            m.vma_ram
        ),
        format!("cycle {:?} {} mb {:o}", m.cycle, m.memory_cycle, m.mb.get()),
        format!(
            "apr {:o} {:o} pi {:o}",
            m.apr_enables.get(),
            m.apr_flags,
            m.pi.get()
        ),
        format!("requests {} {}", m.interrupt_req, m.bus_requests),
        format!("csl {:?} bus {:?}", m.csl, m.bus),
        format!("flags {:?}", m.flags),
        format!(
            "counts {} {} {} {}",
            m.instructions, m.idle, m.cycles, m.ticks
        ),
        format!("time {:?} 1 ms flag {} {}", m.time, m.one_ms, m.one_ms_sync),
        format!("page table {:?}", m.page_table),
        format!("record {:?}", m.record),
        format!("CTY {:?}", String::from_utf8_lossy(&m.cty.output)),
    ];
    v.extend(
        m.ram_file
            .iter()
            .enumerate()
            .map(|(k, w)| format!("ram file {k:o} {:o}", w.get())),
    );
    v.extend(
        m.memory
            .data()
            .iter()
            .enumerate()
            .map(|(k, w)| format!("memory {k:o} {:o}", w.get())),
    );
    v
}

#[test]
fn idle_passes_at_once_give_the_state_of_single_passes() {
    if std::env::var_os("KS10_ITS_DISK").is_none() {
        println!("SKIPPED: idle passes: KS10_ITS_DISK is not set");
        return;
    }
    let (one, _) = run("uop-idle-steps.dsk", false);
    let (fast, skipped) = run("uop-idle-at-once.dsk", true);
    println!(
        "{} instructions, {} of them as passes at once, {} microcycles",
        fast.instructions, skipped, fast.cycles
    );
    assert!(
        skipped > fast.instructions / 2,
        "only {skipped} passes at once"
    );
    let (a, b) = (state(&one), state(&fast));
    let diff: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).take(5).collect();
    assert!(diff.is_empty(), "{diff:#?}");
}

/// The model in the loop `AOJA 0,17` at 17, with AC 0 at `ac0`, after
/// the power-up sequence (as `tests/instructions.rs` starts a program),
/// with `ucycle_ns` 250 ns: a tick each 3996 or 3997 microcycles.
fn in_loop(ac0: u64) -> Machine {
    let haltlp = label("HALTLP");
    let mut m = machine(FILLS[0]);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    m.set_ucycle_ns(ks10_machine::time::Increment::ns(250).unwrap());
    m.ram_file[0o17] = W36::wrap(0o344000_000017);
    m.ram_file[0] = W36::wrap(ac0);
    m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(0o17));
    m.millisecond();
    // 1 MSEC EN: each tick sets the flag that the microcode takes at
    // the end of an instruction (CSL5 E1).
    m.csl.one_ms_en = true;
    m.csl.cont = true;
    m.csl.run = true;
    run_until(&mut m, 50, |m| !m.csl.halt_loop).unwrap();
    m
}

// The passes at once stop before the AC reaches 377777,,777777 and
// 777777,,777777, where AOJA sets flags, and before the microcycle of each
// tick of the 1 ms clock. The run crosses both values and several ticks:
// the counters, the ticks and the time base are those of the run with
// `step`.
#[test]
fn idle_passes_stop_before_a_flag_and_a_tick() {
    const END: u64 = 6000;
    for start in [0o377777_777777 - 2500, 0o777777_777777 - 2500] {
        let (mut one, mut fast) = (in_loop(start), in_loop(start));
        while one.instructions < END {
            one.step().unwrap();
        }
        let mut skipped = 0;
        while fast.instructions < END {
            skipped += fast.step_idle(END).unwrap();
        }
        assert!(skipped > END / 2, "only {skipped} passes at once");
        assert_eq!(state(&one), state(&fast), "from {start:o}");
        assert!(one.flags.cry1, "the run did not cross {:o}", start + 2500);
        assert!(one.cycles > 6 * END + 100, "no tick took microcycles");
        // 6 microcycles of 250 ns for each pass: at least 8 ticks, and
        // TOCK adds 10000 (octal) to TIME1 for each (inout, TOCK).
        assert_eq!(one.time, fast.time);
        assert!(one.time.ns() > 8 * 1_000_000);
        let time1 = one.processor_state().unwrap().time[1].get();
        assert!(time1 >= 8 * 0o10000, "TIME1 {time1:o}");
    }
}
