//! The console start on the model: the console command ST reads JRST from
//! the console instruction register with an I/O cycle (cmds.m80, STINT,
//! EXINT, COCMD).
//!
//! The expected values come from the 8080 program and from the
//! instructions: JRST to the address, MOVEI, and HALT, which stops with
//! halt code 1 (ks10, `HALT/HALT=1`) and the PC of E (DECsystem-10/20
//! Processor Reference Manual, JRST 4,).
//!
//! Two more tests run the ITS I/O instructions on the Unibus adapters and
//! an APR interrupt. Their expected values come from the register formats
//! of `spec/devices.toml` and of KSDEFS (`ksdefs.194`, RDAPR, RDPI).

mod common;

use common::{FILLS, label, machine};
use ks10_core_uop::machine::{Machine, PageEntry, Stop};
use ks10_machine::boot::Processor;
use ks10_machine::devregs;
use pdp10::W36;

/// After ST the microcode is still in the halt loop: it leaves the loop
/// when it sees CONTINUE. Run until it leaves and comes back.
fn run_to_halt(m: &mut Machine, haltlp: u16) -> Result<bool, Stop> {
    Ok(m.run_until(100, |m| !m.csl.halt_loop)?
        && m.run_until(100_000, |m| m.upc == haltlp && m.csl.halt_loop)?)
}

#[test]
fn start_runs_the_program_at_the_address() {
    let haltlp = label("HALTLP");
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        assert_eq!(m.pending_stop, None);
        // MOVEI 1,123 at 1000 and HALT 1002 (JRST 4,1002) at 1001.
        m.memory.set(0o1000, W36::wrap(0o201_040_000_123));
        m.memory.set(0o1001, W36::wrap(0o254_200_001_002));
        m.start_at(0o1000);
        assert_eq!(m.pending_stop, None);
        assert!(m.csl.run && !m.csl.execute);
        let r = run_to_halt(&mut m, haltlp);
        println!("fill {:o}: {} cycles, {r:?}", fill.get(), m.cycles);
        assert_eq!(r, Ok(true));
        assert_eq!(m.ram_file[1], W36::wrap(0o123));
        assert_eq!(m.memory[0], W36::wrap(1), "halt code");
        assert_eq!(m.memory[1].get() & 0o777777, 0o1002, "PC");
    }
}

/// A program of ITS I/O instructions at 1000 (ksdefs, IORDI to IOWRQ;
/// inout, "ITS IO INSTRUCTIONS"), and a HALT at its end. AC n + 1 gets the
/// result of step n.
fn io_program() -> Vec<u64> {
    let sta = u64::from(devregs::uba::STA);
    let wc = u64::from(devregs::DISK.base) + 0o2;
    let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
    vec![
        i(0o201, 1, 0o13),        // MOVEI 1,13: PIH 1, PIL 3
        i(0o714, 1, sta),         // IOWRI 1,UBASTA (adapter 3)
        i(0o710, 2, sta),         // IORDI 2,UBASTA
        i(0o201, 3, 0o123456),    // MOVEI 3,123456
        i(0o715, 3, wc),          // IOWRQ 3,WC of the disk RH11 (adapter 1)
        i(0o711, 4, wc),          // IORDQ 4,WC
        i(0o201, 5, 0o201),       // MOVEI 5,201
        i(0o725, 5, wc + 1),      // IOWRBQ 5,WC+1: the high byte
        i(0o711, 6, wc),          // IORDQ 6,WC
        i(0o721, 7, wc + 1),      // IORDBQ 7,WC+1: the high byte
        i(0o721, 8, wc),          // IORDBQ 10,WC: the low byte
        i(0o254, 4, 0o1000 + 12), // HALT
    ]
}

/// The ACs of the program: AC 1 to AC 10.
/// - UBASTA reads back PIH and PIL. The write clears PWR, and no device
///   requests an interrupt, so the other bits are 0 (spec/devices.toml,
///   `STA`).
/// - WC is a 16-bit register: the word reads back. A byte write changes
///   only its byte, and a byte read gives one byte (IOWRBQ, IORDBQ:
///   ksdefs, "ITS IO INSTRUCTIONS").
const IO_ACS: [u64; 8] = [
    0o13,
    0o13,
    0o123456,
    0o123456,
    0o201,
    0o201 << 8 | 0o056,
    0o201,
    0o056,
];

#[test]
fn io_instructions() {
    let haltlp = label("HALTLP");
    let program = io_program();
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for (k, w) in program.iter().enumerate() {
            m.memory.set(0o1000 + k, W36::wrap(*w));
        }
        m.start_at(0o1000);
        let r = run_to_halt(&mut m, haltlp);
        assert_eq!(r, Ok(true), "fill {:o}", fill.get());
        let block = usize::from(m.cur_block & 7) << 4;
        for (k, want) in (1..=8).zip(IO_ACS) {
            assert_eq!(
                m.ram_file[block + k].get(),
                want,
                "AC {k:o}, fill {:o}",
                fill.get()
            );
        }
    }
}

/// The words of IOWAIT that an I/O read or write runs, from the word after
/// the one that sends the command or the data (inout, `IOWAIT` to `IOW4`).
/// An answered cycle sets I/O LATCH at the clock of that word, and
/// `SKIP/-IO BUSY` reads the copy from the end of the previous
/// microcycle (archive/ucode-core/docs/pl-core.md, decision 34). So IOWAIT still sees 0 and
/// goes to the loop word (IOW1 + 1), which sees the latch and goes to IOW1.
/// IOW1 clears the latch; IOW2 still sees the copy 1 and goes to IOW3,
/// IOW3 clears again, and IOW4 sees 0 and goes to the `RETURN [1]` at
/// IOW3 + 1.
fn iowait_words() -> Vec<u16> {
    let (iow1, iow3) = (label("IOW1"), label("IOW3"));
    vec![
        label("IOWAIT"),
        iow1 + 1,
        iow1,
        label("IOW2"),
        iow3,
        label("IOW4"),
        iow3 + 1,
    ]
}

/// The microcode addresses of each pass through IOWAIT, from IOWAIT to the
/// return, while the model runs the program at 1000 to its halt.
fn iowait_passes(m: &mut Machine, haltlp: u16) -> Vec<Vec<u16>> {
    let (start, iow1) = (label("IOWAIT"), label("IOW1"));
    let words = iowait_words();
    let inside = |a: u16| words.contains(&a) || (iow1..iow1 + 4).contains(&a);
    let mut passes: Vec<Vec<u16>> = Vec::new();
    let mut open = false;
    assert_eq!(m.run_until(100, |m| !m.csl.halt_loop), Ok(true));
    for _ in 0..100_000 {
        if m.upc == haltlp && m.csl.halt_loop {
            return passes;
        }
        if m.upc == start {
            passes.push(Vec::new());
            open = true;
        }
        if open {
            passes.last_mut().unwrap().push(m.upc);
            // The word after IOW4 that skips: the return.
            open = inside(m.upc) && m.upc != label("IOW3") + 1;
        }
        m.step().expect("a step");
    }
    panic!("no halt");
}

#[test]
fn an_answered_io_cycle_passes_iowait_in_seven_words() {
    let haltlp = label("HALTLP");
    let sta = u64::from(devregs::uba::STA);
    let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
    let program = [
        i(0o201, 1, 0o13),   // MOVEI 1,13
        i(0o714, 1, sta),    // IOWRI 1,UBASTA (adapter 3)
        i(0o710, 2, sta),    // IORDI 2,UBASTA
        i(0o254, 4, 0o1003), // HALT
    ];
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for (k, w) in program.iter().enumerate() {
            m.memory.set(0o1000 + k, W36::wrap(*w));
        }
        m.start_at(0o1000);
        let octal = |p: &Vec<u16>| p.iter().map(|a| format!("{a:04o}")).collect::<Vec<_>>();
        let passes: Vec<_> = iowait_passes(&mut m, haltlp).iter().map(octal).collect();
        let want = octal(&iowait_words());
        assert_eq!(passes, vec![want.clone(), want], "fill {:o}", fill.get());
        let block = usize::from(m.cur_block & 7) << 4;
        assert_eq!(m.ram_file[block + 2].get(), 0o13, "the read");
    }
}

/// An I/O read and an I/O write of an address with no device on adapter 3
/// (3,,100): no controller answers, so I/O LATCH stays 0, IOWAIT times out
/// and goes to IOW5, and the microcode gives a page fail with %PFNXI
/// (inout, `IOW5`; itspag, `HARD`). With no PI level in progress, the page
/// fail word goes to 440 and the new PC comes from 442 (itspag, `PFTD00`;
/// EBR 0). The page fail word has the bits of ksdefs: %PFNXI (200000),
/// %PFPHY (001000) and %PFIO (000200) of VMA IO READ and VMA IO WRITE
/// (ks10, PHYSICAL/1, IO CYCLE/1), and the I/O address 3,,000100 (bits 3.4
/// to 1.1).
#[test]
fn an_io_cycle_with_no_answer_page_fails_with_pfnxi() {
    let haltlp = label("HALTLP");
    let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
    for op in [0o710, 0o714] {
        for fill in FILLS {
            let mut m = machine(fill);
            m.master_reset();
            m.memory.set(0o1000, W36::wrap(i(op, 1, 0o100))); // IORDI or IOWRI 1,100
            m.memory.set(0o1001, W36::wrap(i(0o254, 4, 0o1001))); // HALT
            m.memory.set(0o442, W36::wrap(0o1010)); // the new PC
            m.memory.set(0o1010, W36::wrap(i(0o254, 4, 0o1010))); // HALT
            m.start_at(0o1000);
            assert_eq!(
                run_to_halt(&mut m, haltlp),
                Ok(true),
                "{op:o}, fill {:o}",
                fill.get()
            );
            assert!(!m.bus.io_latch);
            assert_eq!(m.memory[1].get() & 0o777777, 0o1010, "halt PC");
            assert_eq!(
                format!("{:o}", m.memory[0o440].get()),
                "201203000100",
                "the page fail word of {op:o}, fill {:o}",
                fill.get()
            );
        }
    }
}

/// IORD and IOWR of the memory status register, 0,,100000 (ksdefs,
/// KSECCS, IORD, IOWR). The values come from EK-OKS10-TM-002 figure 5-30,
/// with bits from the left: 3 PAR ERR, 4 ECC ON, 12 POWER FAIL, 14-35 the
/// error address. RESET turns on ECC, the power-up sets POWER FAIL, and
/// the error address is that of the read (M8618-0-MMC3 E131, MMC5 E58,
/// E48). The write sets PAR ERR (bit 3) and ECC OFF (bit 35).
#[test]
fn memory_status_register() {
    let haltlp = label("HALTLP");
    let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
    let program: [(usize, u64); 7] = [
        (0o1000, i(0o712, 1, 0o1100)), // IORD 1,1100
        (0o1001, i(0o200, 2, 0o1101)), // MOVE 2,1101
        (0o1002, i(0o713, 2, 0o1100)), // IOWR 2,1100
        (0o1003, i(0o712, 3, 0o1100)), // IORD 3,1100
        (0o1004, i(0o254, 4, 0o1004)), // HALT
        (0o1100, 0o100000),
        (0o1101, 0o040_000_000_001),
    ];
    let want: [u64; 2] = [0o020_040_100_000, 0o040_040_100_000];
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for &(a, w) in &program {
            m.memory.set(a, W36::wrap(w));
        }
        m.start_at(0o1000);
        assert_eq!(
            run_to_halt(&mut m, haltlp),
            Ok(true),
            "fill {:o}",
            fill.get()
        );
        assert_eq!(m.memory[1].get() & 0o777777, 0o1004, "halt PC");
        let block = usize::from(m.cur_block & 7) << 4;
        let got = [1, 3].map(|k| format!("{:o}", m.ram_file[block + k].get()));
        assert_eq!(
            got,
            want.map(|w| format!("{w:o}")),
            "AC 1, AC 3, fill {:o}",
            fill.get()
        );
    }
}

/// WRUBR ends with SWEEP, which invalidates the whole page table: SET
/// SWEEP and PAGE WRITE with DP 18 0, for two entries at a time
/// (EK-OKS10-TM-002 5.6.3; inout, `WRUBR`, `SWEEP`). The ITS microcode
/// decodes WRUBR as 701 with AC 3 (inout, dispatch 1723).
#[test]
fn wrubr_invalidates_the_page_table() {
    let haltlp = label("HALTLP");
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        // Every entry valid before the sweep, so that an entry the sweep
        // does not write stays valid.
        for e in m.page_table.iter_mut() {
            *e = PageEntry {
                valid: true,
                writeable: true,
                user: false,
                page: 1,
            };
        }
        // WRUBR 1010 with 0 in 1010 (no AC blocks, no base address), then
        // HALT.
        m.memory.set(0o1000, W36::wrap(0o701_140_001_010));
        m.memory.set(0o1001, W36::wrap(0o254_200_001_002));
        m.memory.set(0o1010, W36::ZERO);
        m.start_at(0o1000);
        assert_eq!(
            run_to_halt(&mut m, haltlp),
            Ok(true),
            "fill {:o}",
            fill.get()
        );
        assert_eq!(m.memory[0], W36::wrap(1), "halt code");
        let pages: Vec<usize> = (0..512).filter(|&k| m.page_table[k].valid).collect();
        assert_eq!(pages, Vec::<usize>::new(), "fill {:o}", fill.get());
    }
}

/// An APR interrupt: WRPI turns on the PI system and all levels. WRAPR
/// sets flag 24 without its enable, then sets and enables the interval
/// flag (30) on level 1. The interrupt
/// takes the instruction at 40 + 2 n (inout, `PI10`: no adapter answers
/// the WRU cycle), a JSR. The interrupt program reads the APR and PI
/// words, clears the flag and returns with `JRST 12,@`. The formats are
/// those of KSDEFS (ksdefs, WRAPR, RDAPR, WRPI, RDPI):
///
/// - RDAPR: flag 30 enabled (3.6), flags 24 and 30 set (2.3 and 1.6),
///   the request (1.4) and level 1: 000040,,004051.
/// - RDPI: level 1 in progress (2.6), the system on (1.8) and all levels
///   on (1.7 to 1.1): 0,,040377.
///
/// The PC word that the JSR stores is the one of the microcode
/// (docs/microcode-model.md, "Interrupt timing"). The PRM allows the
/// interrupt before 1003; the model takes it before 1004
/// **[manual]**: WRAPR loads the APR enables two words before `DONE`,
/// DPEB E167 latches the bus request at the next clock, and INTERRUPT REQ
/// at the clock after it (M8620-0-DPEB rev B). `DONE` starts the fetch of
/// 1003 and latches INT in DPM6 E16 one clock too early (ks10, `DONE`;
/// inout, `WRAPR1`). The fetch of 1004 then page-fails.
#[test]
fn an_apr_interrupt() {
    let haltlp = label("HALTLP");
    let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
    let program: Vec<(usize, u64)> = vec![
        (0o1000, i(0o700, 0o14, 0o2377)),  // WRPI 2377: on, levels on
        (0o1001, i(0o700, 0o4, 0o014001)), // WRAPR: set 24, level 1
        (0o1002, i(0o700, 0o4, 0o110041)), // WRAPR: enable, set 30, level 1
        (0o1003, i(0o201, 2, 1)),          // MOVEI 2,1
        (0o1004, i(0o201, 3, 1)),          // MOVEI 3,1
        (0o1005, i(0o254, 4, 0o1005)),     // HALT
        (0o42, i(0o264, 0, 0o1100)),       // JSR 1100
        (0o1101, i(0o700, 0o5, 0o1200)),   // RDAPR 1200
        (0o1102, i(0o700, 0o4, 0o024041)), // WRAPR: clear 24 and 30, level 1
        (0o1103, i(0o700, 0o15, 0o1201)),  // RDPI 1201
        (0o1104, i(0o254, 0o12, 0o1100) | 1 << 22), // JRST 12,@1100
    ];
    let want = [0o000040_004051, 0o040377];
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for &(a, w) in &program {
            m.memory.set(a, W36::wrap(w));
        }
        m.start_at(0o1000);
        assert_eq!(
            run_to_halt(&mut m, haltlp),
            Ok(true),
            "fill {:o}",
            fill.get()
        );
        assert_eq!(m.memory[0], W36::wrap(1), "halt code");
        assert_eq!(m.memory[1].get() & 0o777777, 0o1005, "halt PC");
        let got = [0o1200, 0o1201].map(|a| m.memory[a].get());
        let octal = |v: [u64; 2]| v.map(|w| format!("{w:o}")).join(" ");
        assert_eq!(octal(got), octal(want), "1200, 1201, fill {:o}", fill.get());
        assert_eq!(
            m.memory[0o1100].get() & 0o777777,
            0o1004,
            "the interrupted PC"
        );
        // The program writes AC 2 and AC 3 only.
        let block = usize::from(m.cur_block & 7) << 4;
        for k in [2, 3] {
            assert_eq!(m.ram_file[block + k].get(), 1, "AC {k}");
        }
    }
}
