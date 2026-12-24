//! Memory errors on the model, with the ITS microcode
//! (docs/memory-word.md).
//!
//! The program turns on paging, maps ITS page 2 (4000-5777) to the same
//! page, and reads or writes word 4000 after an injection. The expected
//! values come from the microcode, KSDEFS and the manual:
//!
//! - Bad data: the page fail dispatch gives code 3, and `BADDATA` stores
//!   `IO DATA` in `WORK[BADW0]`, "AC BLK 7 WORD 0" (ks10, `BADW0=160`).
//!   The word of `PFD` code 3 has DBM 7 and the number field 0, and the
//!   DBM mixer gives the number field for DBM 7 (MP00540 DPM1, DPM2 rev
//!   B), so the word is 0, not the bad word (docs/discrepancies.md).
//!   `HARD`
//!   `HARD` makes the page fail word from 040000,,0 (4.6) and the user
//!   bit, the physical bit, the I/O bits and the address of the VMA
//!   (itspag, `PFD`, `BADDATA`, `HARD`). EPTPFW is EPT + 440, the PC word
//!   441, the new PC 442 (ksdefs; itspag, `PFTRAP1`).
//! - APR flag 28 is RDAPR 1.8, flag 29 RDAPR 1.7 (ksdefs, RDAPR).
//! - One wrong data bit is corrected (EK-OKS10-TM-002 Table 5-6). Each
//!   check bit has even parity (page 5-64), so the check bits of 0 are 0.
//! - With RPW, the controller writes nothing after an uncorrectable read
//!   (EK-OKS10-TM-002 5.7.6).

mod common;

use common::{FILLS, label, machine, symbol};
use ks10_core_uop::alu::W40;
use ks10_core_uop::machine::{Machine, Stop};
use ks10_machine::boot::Processor;
use pdp10::W36;

fn run_to_halt(m: &mut Machine, haltlp: u16) -> Result<bool, Stop> {
    Ok(m.run_until(100, |m| !m.csl.halt_loop)?
        && m.run_until(100_000, |m| m.upc == haltlp && m.csl.halt_loop)?)
}

/// The program around the instruction at 1003: paging on, then the
/// instruction; at 1004 a store of AC 1 into 1201, RDAPR 1200 and a halt
/// at 1006. A page fail goes to 1100: RDAPR 1200 and a halt at 1101.
const PROGRAM: [(usize, u64); 16] = [
    (0o1000, 0o702_540_003_000), // LDBR4 3000: exec low table
    (0o1001, 0o702_400_003_100), // LDBR1 3100: user low table
    (0o1002, 0o701_200_020_000), // WREBR 20000: pager on, EPT at 0
    (0o1004, 0o202_040_001_201), // MOVEM 1,1201
    (0o1005, 0o700_240_001_200), // RDAPR 1200
    (0o1006, 0o254_200_001_006), // HALT 1006
    (0o1010, 0o200_040_004_000), // user: MOVE 1,4000
    (0o1011, 0o254_200_001_011), // HALT 1011 (not reached)
    // Each table: ITS page 0 to page 0, ITS page 2 to page 2, read and
    // write (2.9 and 2.8).
    (0o3000, 0o600_000_000_000),
    (0o3001, 0o600_002_000_000),
    (0o3100, 0o600_000_000_000),
    (0o3101, 0o600_002_000_000),
    (0o442, 0o1100),             // new PC
    (0o1100, 0o700_240_001_200), // RDAPR 1200
    (0o1101, 0o254_200_001_101), // HALT 1101
    (0o1007, 0o010_000_001_010), // USER flag (bit 5),,1010
];

const WORD: u64 = 0o123456_701234;

/// DEC bit n.
fn bit(n: u32) -> W36 {
    W36::wrap(1 << (35 - n))
}

/// The model after the program with `insn` at 1003 and the injection of
/// `data` and `check` into word 4000 (WORD); the halt PC.
fn run(fill: W40, insn: u64, data: W36, check: u8) -> (Machine, u64) {
    let haltlp = label("HALTLP");
    let mut m = machine(fill);
    m.master_reset();
    for &(a, w) in &PROGRAM {
        m.memory.set(a, W36::wrap(w));
    }
    m.memory.set(0o1003, W36::wrap(insn));
    m.memory.set(0o1200, W36::ZERO);
    m.ram_file[0o160] = W36::ONES;
    m.memory.set(0o4000, W36::wrap(WORD));
    assert!(m.memory.inject(0o4000, data, check));
    m.start_at(0o1000);
    assert_eq!(run_to_halt(&mut m, haltlp), Ok(true));
    let pc = m.memory[1].get() & 0o777777;
    (m, pc)
}

#[test]
fn bad_data_page_fails_with_the_word_in_ac_block_7() {
    assert_eq!(symbol("WORK", "BADW0"), 0o160, "ks10, BADW0");
    let two = W36::wrap(bit(0).get() | bit(1).get());
    let stored = WORD ^ two.get();
    // Exec read, user read (JRST 2,@1007 to 1010), and AOS (a
    // read-pause-write).
    let cases: [(&str, u64, u64, u64); 3] = [
        ("exec read", 0o200_040_004_000, 0o040_000_004_000, 0o1003),
        ("user read", 0o254_120_001_007, 0o440_000_004_000, 0o1010),
        ("AOS", 0o350_000_004_000, 0o040_000_004_000, 0o1003),
    ];
    for (name, insn, pfw, pc) in cases {
        for fill in FILLS {
            let at = format!("{name}, fill {:o}", fill.get());
            let (m, halt) = run(fill, insn, two, 0);
            assert_eq!(halt, 0o1101, "halt PC, {at}");
            let got = [m.memory[0o440].get(), m.memory[0o441].get() & 0o777777];
            assert_eq!(
                got.map(|w| format!("{w:o}")),
                [pfw, pc].map(|w| format!("{w:o}")),
                "440, 441, {at}"
            );
            assert_eq!(m.ram_file[0o160], W36::ZERO, "BADW0, {at}");
            assert_eq!(m.memory[0o1200].get() & 0o200, 0o200, "RDAPR 1.8, {at}");
            assert!(!m.bad_data_err, "BAD DATA ERR after ABORT MEM CYCLE, {at}");
            // The word stays as it was: no write after the read.
            assert_eq!(m.memory[0o4000].get(), stored, "4000, {at}");
            assert_eq!(m.memory.stored(0o4000).code(), 0o003, "{at}");
            let st = m.memory.status().read();
            assert_eq!(st >> 34, 3, "HOLD, BAD DATA, {at}");
            assert_eq!(st & 0o17777777, 0o4000, "error address, {at}");
        }
    }
}

#[test]
fn one_wrong_bit_is_corrected_and_sets_flag_29() {
    // Data bit 25 (code 052), and check bit C40 alone.
    for (data, check, code) in [(bit(25), 0, 0o052), (W36::ZERO, 0o40, 0o040)] {
        for fill in FILLS {
            let at = format!("code {code:o}, fill {:o}", fill.get());
            let (m, halt) = run(fill, 0o200_040_004_000, data, check);
            assert_eq!(halt, 0o1006, "halt PC, {at}");
            assert_eq!(m.memory[0o1201].get(), WORD, "AC 1, {at}");
            assert_eq!(m.memory[0o1200].get() & 0o300, 0o100, "RDAPR 1.7, {at}");
            let st = m.memory.status().read();
            assert_eq!(st >> 34, 2, "HOLD, {at}");
            assert_eq!(st >> 24 & 0o177, code, "the code, {at}");
        }
    }
}

#[test]
fn a_write_makes_the_word_correct() {
    let two = W36::wrap(bit(0).get() | bit(1).get());
    for fill in FILLS {
        // MOVEM 1,4000 with AC 1 from the fill: no read, no error.
        let (m, halt) = run(fill, 0o202_040_004_000, two, 0);
        assert_eq!(halt, 0o1006);
        assert_eq!(m.memory.stored(0o4000).code(), 0);
        assert_eq!(m.memory[0o1200].get() & 0o300, 0);
        assert!(!m.memory.status().hold);
    }
}

#[test]
fn force_check_bits_apply_to_the_writes_of_the_program() {
    let haltlp = label("HALTLP");
    // IOWR (ksdefs: IO(C(E)) <- C(AC)) to the memory status register with
    // the force bits 052 (bits 28-34), a store, IOWR of 0, a load.
    let words: [(usize, u64); 15] = [
        (0o1000, 0o200_040_001_301), // MOVE 1,1301
        (0o1001, 0o200_100_001_302), // MOVE 2,1302
        (0o1002, 0o713_100_001_300), // IOWR 2,1300
        (0o1003, 0o202_040_004_000), // MOVEM 1,4000
        (0o1004, 0o400_140_000_000), // SETZ 3,
        (0o1005, 0o713_140_001_300), // IOWR 3,1300
        (0o1006, 0o200_200_004_000), // MOVE 4,4000
        (0o1007, 0o700_240_001_200), // RDAPR 1200
        (0o1010, 0o202_200_001_201), // MOVEM 4,1201
        (0o1011, 0o254_200_001_011), // HALT 1011
        (0o1200, 0),
        (0o1201, 0),
        (0o1300, 0o100000),
        (0o1301, WORD),
        (0o1302, 0o052 << 1),
    ];
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for (a, w) in words {
            m.memory.set(a, W36::wrap(w));
        }
        m.start_at(0o1000);
        assert_eq!(run_to_halt(&mut m, haltlp), Ok(true));
        assert_eq!(m.memory[1].get() & 0o777777, 0o1011);
        // Code 052 is data bit 25: the read complements it.
        assert_eq!(m.memory[0o1201].get(), WORD ^ bit(25).get());
        assert_eq!(m.memory[0o1200].get() & 0o300, 0o100, "RDAPR 1.7");
        assert_eq!(m.memory.stored(0o4000).code(), 0o052);
        assert_eq!(m.memory.status().force, 0);
    }
}

/// `ks10-core-soft` after the same program as [`run`]: the halt PC.
fn run_soft(insn: u64, data: W36, check: u8) -> (ks10_core_soft::Machine, u64) {
    let mut m = ks10_core_soft::Machine::new();
    for &(a, w) in &PROGRAM {
        m.mem.set(a, W36::wrap(w));
    }
    m.mem.set(0o1003, W36::wrap(insn));
    m.mem.set(0o4000, W36::wrap(WORD));
    assert!(m.mem.inject(0o4000, data, check));
    m.start_at(0o1000);
    match m.run(100) {
        ks10_core_soft::Stop::Halt { pc, .. } => (m, pc.get()),
        s => panic!("{insn:012o}: {s:?}"),
    }
}

/// An instruction that does not read E does not fail on it: SETZM writes
/// over a word with bad data, and SETZ does not look at E. The model gives
/// which opcodes read E. `ks10-core-soft` must fail in the same ones, with
/// the same page fail word: once with bad data at E, and once with E in a
/// page that the tables do not have (ITS page 4).
#[test]
fn the_software_processor_reads_e_in_the_same_opcodes() {
    let two = W36::wrap(bit(0).get() | bit(1).get());
    let mut failed = [0, 0];
    let mut differ = Vec::new();
    let octal = |x: [u64; 3]| x.map(|w| format!("{w:o}")).join(" ");
    // Not in the list: BLT writes over the program; 257 is a UUO; POP traps
    // with the stack pointer 0; the calls and returns go to a word that is
    // not an instruction of the program.
    let other = |op: &u64| matches!(op, 0o251 | 0o257 | 0o260 | 0o262..=0o264 | 0o266 | 0o267);
    for op in (0o200..0o700u64).filter(|op| !other(op)) {
        for (k, e) in [0o4000, 0o10000].into_iter().enumerate() {
            let insn = op << 27 | 1 << 23 | e;
            let (model, a) = run(W40::ZERO, insn, two, 0);
            let (soft, b) = run_soft(insn, two, 0);
            failed[k] += u32::from(a == 0o1101);
            // MOVNM: the microcode changes the flags before it takes the page
            // fail (simple.42, MOVN), and the software processor does not
            // (docs/emulator.md, "Open items").
            let pc = if op == 0o212 { 0o777777 } else { W36::MASK };
            let model = [a, model.memory[0o440].get(), model.memory[0o441].get() & pc];
            let soft = [b, soft.mem[0o440].get(), soft.mem[0o441].get() & pc];
            if model != soft {
                differ.push(format!(
                    "{op:o} {e:o}: {}, soft {}",
                    octal(model),
                    octal(soft)
                ));
            }
        }
    }
    // The two groups are not empty and not all opcodes.
    assert!(failed.iter().all(|n| (100..300).contains(n)), "{failed:?}");
    assert!(differ.is_empty(), "{}\n{}", differ.len(), differ.join("\n"));
}
