//! The program cases of `cases::programs` on the model (docs/pl-core.md,
//! step R2c): each runs from the halt loop with CONTINUE and RUN to its
//! HALT. The expected words come from the ITS microcode sources and the
//! instructions of each program (the comments of `cases::programs`), not
//! from a run of the model.

mod common;

use common::{FILLS, label, machine, run_until, symbol};
use ks10_core_uop::alu;
use ks10_core_uop::cases::{Program, programs};
use ks10_core_uop::machine::Machine;
use pdp10::{Half, W36};

/// Run a program on the model from the halt loop after power-up, as the
/// co-simulation does: the words, the PC, the flags, then CONTINUE and RUN.
fn run(p: &Program, fill: alu::W40) -> Machine {
    let haltlp = label("HALTLP");
    let mut m = machine(fill);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    for &(a, w) in &p.words {
        m.memory.set(a, W36::wrap(w));
    }
    m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(p.start as u64));
    m.flags = ks10_core_uop::record::flags_of_half(Half::wrap(u64::from(p.flags)));
    m.csl.cont = true;
    m.csl.run = true;
    run_until(&mut m, 50, |m| !m.csl.halt_loop).unwrap();
    run_until(&mut m, 200_000, |m| m.upc == haltlp && m.csl.halt_loop)
        .unwrap_or_else(|e| panic!("{}: {e}", p.name));
    m
}

fn word(m: &Machine, a: usize) -> u64 {
    m.memory[a].get()
}

#[test]
fn each_program_halts_at_its_halt() {
    for p in programs() {
        for fill in FILLS {
            let m = run(&p, fill);
            // HALT: halt code 1 at 0, the PC of the HALT at 1 (inout,
            // HALTED; ks10, HALT=1).
            assert_eq!(word(&m, 0), 1, "{}: the halt code", p.name);
            assert_eq!(word(&m, 1) & 0o777777, p.halt as u64, "{}: the PC", p.name);
        }
    }
}

// The user program read word 4000 (user 2000), and wrote 124 at 4001
// (user 2001). The write of 1777 failed: the page fail word at 440 has
// USER (bit 0) and the address 1777 (itspag, `PFMAP`: FORCE USER and the
// address of VMA), and 441 has the PC of the MOVEM, 103. The refills
// loaded entries of the page table.
#[test]
fn its_paging_refills_and_traps() {
    let p = &programs()[0];
    for fill in FILLS {
        let m = run(p, fill);
        assert_eq!(word(&m, 0o4001), 0o124, "user 2001");
        let pfw = word(&m, 0o440);
        assert_eq!(
            pfw & 0o777777,
            0o1777,
            "the address of the page fail word {pfw:o}"
        );
        assert_ne!(pfw & 1 << 35, 0, "USER in the page fail word {pfw:o}");
        assert_eq!(word(&m, 0o441) & 0o777777, 0o103, "the PC of the page fail");
        assert_ne!(m.page_table.iter().filter(|e| e.valid).count(), 0);
    }
}

// The halt status block at 2000000 is nonexistent: NXM ERR traps through
// 440 to 442 (code 5: the page fail word has bit 2, NONEXISTENT MEMORY,
// itspag `HARD`), and the second HALT writes the block at 500.
#[test]
fn nxm_in_the_halt_status_block_traps() {
    let p = &programs()[1];
    for fill in FILLS {
        let m = run(p, fill);
        let pfw = word(&m, 0o440);
        assert_ne!(
            pfw & 1 << 33,
            0,
            "NONEXISTENT MEMORY in the page fail word {pfw:o}"
        );
    }
}
