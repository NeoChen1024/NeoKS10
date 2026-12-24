//! The program cases of `cases::programs` (archive/ucode-core/docs/pl-core.md, steps R2c and
//! R2d) and `cases::device_programs` (step R2e) on the model: each runs
//! from the halt loop with CONTINUE and RUN to its HALT. The expected
//! words come from the ITS microcode and system sources, the device
//! manuals and the instructions of each program (the comments of
//! `cases::programs` and `cases::device_programs`), not from a run of the
//! model.

mod common;

use common::{FILLS, label, machine, run_until, symbol};
use ks10_core_uop::alu;
use ks10_core_uop::cases::{CODE, E, Program, device_programs, not_run_cases, programs};
use ks10_core_uop::machine::Machine;
use pdp10::{Half, W36};

/// Run a program on the model from the halt loop after power-up, as the
/// co-simulation does: the words, the PC, the flags, then CONTINUE and RUN.
fn run(p: &Program, fill: alu::W40) -> Machine {
    run_with(p, fill, |_| {})
}

/// `run` with a change of the machine at the halt loop, before the start.
fn run_with(p: &Program, fill: alu::W40, setup: impl FnOnce(&mut Machine)) -> Machine {
    let haltlp = label("HALTLP");
    let mut m = machine(fill);
    run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
    setup(&mut m);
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

// The ITS I/O instructions store ACs 1 to 13 at 1121 to 1133:
// - UBASTA reads back PIH and PIL (13): the write clears PWR, and no device
//   requests (spec/devices.toml, `STA`).
// - WC of the disk RH11 is a 16-bit register: the word reads back; the byte
//   write changes the high byte, and the byte reads give one byte
//   (inout.50, "ITS IO INSTRUCTIONS": IOWRBQ, IORDBQ).
// - KSECCS (EK-OKS10-TM-002 figure 5-30; bits from the left: 3 PAR ERR, 4
//   ECC ON, 12 POWER FAIL, 14-35 the error address). After power on ECC is
//   on, POWER FAIL is set and the error address is that of the read. The
//   write of 040000,,000001 sets PAR ERR and ECC OFF (bit 35); a read gives
//   ECC OFF as ECC ON 0.
#[test]
fn its_io_instructions_store_the_answers() {
    let p = &programs()[2];
    let want: [u64; 11] = [
        0o13,
        0o13,
        0o123456,
        0o123456,
        0o201,
        0o201 << 8 | 0o056,
        0o201,
        0o056,
        0o020_040_100_000,
        0o040_000_000_001,
        0o040_040_100_000,
    ];
    for fill in FILLS {
        let m = run(p, fill);
        for (k, w) in want.iter().enumerate() {
            assert_eq!(word(&m, 0o1121 + k), *w, "AC {:o}", k + 1);
        }
    }
}

// The page fail word of an I/O cycle that no controller answers: %PFNXI
// (bit 2.8 of the left half, 200000), %PFPHY (001000) and %PFIO (000200)
// (ksdefs; ks10, PHYSICAL/1, IO CYCLE/1), and the bus address in bits 3.4
// to 1.1 (itspag, `HARD`): 3,,100 for IORDI and IOWRI, 0,,200000 for the
// console register without I/O DATA CYCLE.
#[test]
fn io_cycles_without_an_answer_page_fail_with_pfnxi() {
    let (no_device, console) = (&programs()[3], &programs()[4]);
    for fill in FILLS {
        let m = run(no_device, fill);
        assert_eq!(word(&m, 0o1100), 0o201203_000100, "IORDI 1,100");
        assert_eq!(word(&m, 0o440), 0o201203_000100, "IOWRI 1,100");
        let m = run(console, fill);
        assert_eq!(word(&m, 0o440), 0o201200_200000, "IORD of 200000");
    }
}

// The program interrupt of level 1: the WRU cycle finds no adapter, so the
// interrupt instruction comes from EBR + 40 + 2 = 42 (inout, `PI10`), JSR
// 1200. It stores the PC of the JRST . loop at 1002 with the flags 0.
#[test]
fn a_program_interrupt_takes_a_wru_cycle() {
    let p = &programs()[5];
    for fill in FILLS {
        let m = run(p, fill);
        assert_eq!(word(&m, 0o1200), 0o1002);
    }
}

#[test]
fn each_device_program_halts_at_its_halt() {
    for p in device_programs() {
        for fill in FILLS {
            let m = run(&p, fill);
            assert_eq!(word(&m, 0), 1, "{}: the halt code", p.name);
            assert_eq!(word(&m, 1) & 0o777777, p.halt as u64, "{}: the PC", p.name);
        }
    }
}

// The CH11 interrupts twice through the JSR of vector 270 (inout.50,
// `VECINT`, `PIJSR`): the second time halts at 1202 (the program). Each
// interrupt stores the PC of the JRST . loop at 1010 with the flags 0. The
// handler ran once to its end (1300 is all ones), and XMT gave the host
// number 177002 (ITS config.202: MYCHAD; ch11.defs1, CAIXMT). The
// transmission is done: TDN is 1 and the transmitter is not busy
// (ch11.defs1).
#[test]
fn ch11_transmit_interrupts_twice() {
    let p = &device_programs()[0];
    for fill in FILLS {
        let m = run(p, fill);
        assert_eq!(word(&m, 0o1200), 0o1010, "the PC of the interrupt");
        assert_eq!(word(&m, 0o1300), W36::ONES.get());
        assert_eq!(word(&m, 0o1301), 0o177002, "the host number");
        assert!(m.io.chaos.tdn && !m.io.chaos.busy);
    }
}

// The first interrupt of the CH11 program comes from the TCL of its CSR
// write (ch11.defs1, %CATCL "MAKING IT READY"), not from the value of TDN
// at reset: with TDN 0 before the start, the result is the same.
#[test]
fn ch11_program_sets_tdn_itself() {
    let p = &device_programs()[0];
    for fill in FILLS {
        let m = run_with(p, fill, |m| m.io.chaos.tdn = false);
        assert_eq!(word(&m, 0o1200), 0o1010, "the PC of the interrupt");
        assert_eq!(word(&m, 0o1300), W36::ONES.get());
        assert_eq!(word(&m, 0o1301), 0o177002, "the host number");
    }
}

// The DZ11 interrupts once to the transmitter vector 344 (its.1652, UBAIIT:
// 340 receive, 344 transmit), not to 340: the handler at 1200 ran once and
// the HALT at 1211 did not. One interrupt for the setting of TRDY with
// TIE: TRDY stays set until a TBUF load, a CLR or a clear of the line
// enable bit (EK-DZ110-UG-002, 3.3.7 and Table 3-1 bit 15), so CSR in the
// handler has TRDY, TIE, MSE and TLINE 0 (100000 + 40000 + 40). The PC of
// the interrupt is in the main program after the CSR write at 1013.
#[test]
fn dz11_transmit_interrupt_once() {
    let p = &device_programs()[1];
    for fill in FILLS {
        let m = run(p, fill);
        assert_eq!(word(&m, 0o1300), 1, "one interrupt");
        assert_eq!(word(&m, 0o1210), 0, "no receiver interrupt");
        assert_eq!(word(&m, 0o1301), 0o140040, "CSR in the handler");
        let pc = word(&m, 0o1200);
        assert!((0o1014..=0o1016).contains(&pc), "the PC {pc:o}");
    }
}

// The 8080 prints "A" after the doorbell, clears word 33 and interrupts the
// KS10 (hcore.m80, CTYONLY, TTOCOM, POKE10): RDAPR has flag 31 (8080
// INTERRUPT, bit 31 of the right half) and not flag 25, which a WRAPR that
// sets it also clears (ksrefRev4, RDAPR; inout.50, `WRAPR2`).
#[test]
fn cty_output_after_the_doorbell() {
    let p = &device_programs()[2];
    for fill in FILLS {
        let m = run(p, fill);
        assert_eq!(m.cty.output, b"A");
        assert_eq!(word(&m, 0o33), 0);
        let apr = word(&m, 0o1100);
        assert_ne!(apr & 0o20, 0, "flag 31 in {apr:o}");
        assert_eq!(apr & 0o2000, 0, "flag 25 in {apr:o}");
    }
}

// The NOT RUN case (archive/ucode-core/docs/pl-core.md, decision 50): IORD of 0,,100 is an I/O
// read of controller 0 that is neither the console register nor the memory
// status register, and the model stops there (ks10_machine::bus::read).
#[test]
fn the_not_run_case_stops_the_model() {
    let haltlp = label("HALTLP");
    for c in not_run_cases() {
        for fill in FILLS {
            let mut m = machine(fill);
            run_until(&mut m, 100_000, |m| m.upc == haltlp && m.csl.halt_loop).unwrap();
            m.memory.set(CODE, W36::wrap(c.inst));
            m.memory.set(E, W36::wrap(c.mem[0]));
            m.alu.reg[symbol("A", "PC")] = alu::d_input(W36::wrap(CODE as u64));
            m.csl.cont = true;
            let end = run_until(&mut m, 20_000, |m| {
                m.upc == haltlp && m.cycles > 0 && !m.csl.cont
            });
            let text = end.expect_err("the model stops");
            assert!(
                text.contains("I/O read of controller 0"),
                "{}: {text}",
                c.name
            );
        }
    }
}
