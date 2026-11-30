//! `MT` with a DEC tape: the TOPS-10 7.04 KS bootable tape BB-X138C-BB
//! (`third-party.lock`; `make diag` unpacks the SIMH image), which
//! `KS10_TOPS10_TAPE` names. Without it, the test prints SKIPPED.
//!
//! - The first file is the microcode. If `KS10_UCODE_V130` names the
//!   listing of V130, the control RAM must be T10KL.MCR next to it: the
//!   V130 microcode with KL paging.
//! - The second file is the pre-boot. It prints `BOOT V4(76)` and the
//!   prompt `BOOT>`.
//! - `/TM03` loads SYSTEM.EXE from the BACKUP save set of the tape
//!   (BOOT.MAC of TOPS-10, `CMDSWU`: a controller switch selects the
//!   tape). The monitor starts on the DEC microcode and asks why it was
//!   reloaded.

mod common;

use std::path::PathBuf;

use common::{FILLS, machine};
use ks10_core_uop::cram;
use ks10_machine::boot;

/// The most microcycles without an instruction: more stops the test (as
/// in tests/diag.rs).
const STALL_CYCLES: u64 = 10_000_000;

/// The model after `MT` from the tape, with `ucycle_ns` ns for each
/// microcycle.
fn booted(tape: &std::ffi::OsStr, ucycle_ns: u64) -> ks10_core_uop::machine::Machine {
    let mut m = machine(FILLS[0]);
    m.set_ucycle_ns(ks10_machine::time::Increment::ns(ucycle_ns).unwrap());
    let f = std::fs::File::open(tape).expect("the tape image");
    m.io.tape.attach(0, f, true);
    boot::boot_tape(&mut m, 0).expect("MT");
    m
}

/// The passes of short loops at once (`step_idle`) give the run of
/// `step` alone. The run goes past the wait of the monitor for an answer
/// to "Why reload:" (60 s; 2000 ns for each microcycle make it some
/// million instructions) to the next question. Both runs end at the same
/// instruction count with the same counts, registers, record, memory and
/// CTY output. The script answers at the same instruction in both: its
/// time is a limit of `step_idle`, as in `neoks10`.
#[test]
fn the_loops_at_once_give_the_same_run() {
    let Some(tape) = std::env::var_os("KS10_TOPS10_TAPE") else {
        println!("SKIPPED: TOPS-10 tape: KS10_TOPS10_TAPE is not set");
        return;
    };
    const END: u64 = 8_000_000;
    let run = |idle: bool| {
        let mut m = booted(&tape, 2000);
        let mut script = ks10_machine::console::Script::default();
        script.answer("BOOT>", "/tm03\r");
        let (mut last, mut at_once) = (u64::MAX, 0);
        let t = std::time::Instant::now();
        let mut progress = m.cycles;
        while m.instructions < END {
            if m.instructions != last {
                last = m.instructions;
                progress = m.cycles;
                script.tick(m.instructions, &mut m.cty);
            }
            assert!(
                m.cycles - progress < STALL_CYCLES,
                "no instruction at {:04o}",
                m.upc
            );
            if idle {
                let limit = script.due(&m.cty).unwrap_or(u64::MAX).min(END);
                at_once += m.step_idle(limit).expect("a step");
            } else {
                m.step().expect("a step");
            }
        }
        while !m.record.is_some_and(|r| r.count == m.instructions) {
            m.step().expect("a step");
        }
        println!(
            "idle {idle}: {} instructions, {at_once} at once, {:.2} s",
            m.instructions,
            t.elapsed().as_secs_f64()
        );
        m
    };
    let (a, b) = (run(true), run(false));
    let text: String = a
        .cty
        .output
        .iter()
        .map(|&c| char::from(c & 0o177))
        .collect();
    println!("{}", text.replace('\r', ""));
    assert!(text.contains("Operator did not answer") && text.contains("Date:"));
    assert_eq!(
        (a.instructions, a.cycles, a.ticks, a.record),
        (b.instructions, b.cycles, b.ticks, b.record)
    );
    assert_eq!(a.time, b.time, "the time base");
    assert!(
        a.ram_file == b.ram_file && a.alu.reg == b.alu.reg,
        "registers"
    );
    assert!(a.cty.output == b.cty.output, "CTY output");
    let differ = (0..a.memory.len())
        .filter(|&k| a.memory.stored(k) != b.memory.stored(k))
        .count();
    assert_eq!(differ, 0, "memory words that differ");
}

#[test]
fn mt_boots_the_tops10_tape() {
    let Some(tape) = std::env::var_os("KS10_TOPS10_TAPE") else {
        println!("SKIPPED: TOPS-10 tape: KS10_TOPS10_TAPE is not set");
        return;
    };
    let mut m = machine(FILLS[0]);
    let f = std::fs::File::open(&tape).expect("the tape image");
    m.io.tape.attach(0, f, true);
    boot::boot_tape(&mut m, 0).expect("MT");
    assert!(!m.its_microcode());
    if let Some(mcr) = std::env::var_os("KS10_UCODE_V130") {
        let t10kl = PathBuf::from(mcr).with_file_name("t10kl.mcr");
        let bytes = std::fs::read(&t10kl).expect("t10kl.mcr");
        let (want, _) = cram::cram_from_file(&bytes).expect("t10kl.mcr");
        assert_eq!(m.cram(), &want[..], "the microcode of the tape");
        println!("the microcode of the tape is {}", t10kl.display());
    }
    let mut script = ks10_machine::console::Script::default();
    script.answer("BOOT>", "/tm03\r");
    // The monitor sends each character with even parity in bit 7: the
    // text is compared without it.
    let text = |m: &ks10_core_uop::machine::Machine| -> String {
        m.cty
            .output
            .iter()
            .map(|&c| char::from(c & 0o177))
            .collect()
    };
    let mut last = u64::MAX;
    let mut seen = 0;
    let mut progress = m.cycles;
    while m.instructions < 3_000_000 {
        if m.instructions != last {
            last = m.instructions;
            progress = m.cycles;
            script.tick(m.instructions, &mut m.cty);
            if m.cty.output.len() != seen {
                seen = m.cty.output.len();
                if text(&m).contains("Why reload") {
                    break;
                }
            }
        }
        assert!(
            m.cycles - progress < STALL_CYCLES,
            "no instruction at {:04o}",
            m.upc
        );
        m.step().expect("a step");
        assert!(!(m.csl.halt_loop && !m.csl.cont), "a halt");
    }
    let out = text(&m).replace('\r', "");
    println!("{} instructions\n{out}", m.instructions);
    for want in [
        "BOOT V4(76)",
        "[Loading from DSKB:SYSTEM.EXE[1,4]]",
        "KS10 07-Oct-88",
        "Why reload",
    ] {
        assert!(out.contains(want), "no {want:?} in the CTY output");
    }
}
