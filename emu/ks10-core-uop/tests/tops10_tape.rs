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
    while m.instructions < 3_000_000 {
        if m.instructions != last {
            last = m.instructions;
            script.tick(m.now(), &mut m.cty);
            if m.cty.output.len() != seen {
                seen = m.cty.output.len();
                if text(&m).contains("Why reload") {
                    break;
                }
            }
        }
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
