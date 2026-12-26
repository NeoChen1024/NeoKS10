//! Short programs on the Verilator model of the logic (`KS10_PL_MODEL`), with
//! `ks10-core-soft` as the reference: the parts of the driver that the ITS boot
//! seldom or never uses.
//!
//! With `KS10_PL_MODEL=board`, they run on the board: then the tests must run one
//! after the other (`--test-threads=1`).

use std::path::Path;

use ks10_core_pl::{Error, Machine};
use ks10_core_soft::Machine as Soft;
use ks10_core_soft::flags::Flags;
use ks10_machine::debug::{Break, Mode};
use pdp10::{Half, W36};

const NOP: u64 = 0o300000_000000; // CAI

/// The same machine two times: a program at 1000, words in memory, and the ACs
/// from 1 on.
fn both(program: &[u64], words: &[(usize, u64)], acs: &[u64]) -> Option<(Soft, Machine)> {
    let Ok(model) = std::env::var("KS10_PL_MODEL") else {
        println!("SKIPPED: KS10_PL_MODEL is not set");
        return None;
    };
    let mut a = Soft::new();
    let mut b = match model.as_str() {
        "board" => Machine::on_board().unwrap(),
        _ => Machine::on_model(Path::new(&model)).unwrap(),
    };
    b.sync();
    let set = |m: &mut Soft| {
        for k in 0..64 {
            m.mem.set(0o1000 + k, W36::wrap(NOP));
        }
        for (k, &w) in program.iter().enumerate() {
            m.mem.set(0o1000 + k, W36::wrap(w));
        }
        for &(at, w) in words {
            m.mem.set(at, W36::wrap(w));
        }
        for (k, &w) in acs.iter().enumerate() {
            m.ac[k + 1] = W36::wrap(w);
        }
        // The page fail of an I/O instruction takes its new PC from here.
        for k in 0..8 {
            m.mem.set(0o442 + 3 * k, W36::wrap(0o2000));
        }
        for k in 0..64 {
            m.mem.set(0o2000 + k, W36::wrap(NOP));
        }
        m.pc = Half::wrap(0o1000);
    };
    set(&mut a);
    set(&mut b);
    Some((a, b))
}

/// The machine of [`both`] for a test of the panel. On the board, the lamps of the
/// test before it need the time to go out: 10 time constants.
fn with_dark_lamps(program: &[u64], words: &[(usize, u64)], acs: &[u64]) -> Option<Machine> {
    let (_, b) = both(program, words, acs)?;
    if std::env::var("KS10_PL_MODEL").is_ok_and(|m| m == "board") {
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Some(b)
}

/// Run the program at 1000 for `count` instructions from the state of `set`, and
/// give the brightness of the lamps of the front panel. The time constant of the
/// filter is 3 million clocks, so the lamps are not at their end.
fn lamps_after(
    b: &mut Machine,
    count: u64,
    set: impl Fn(&mut Machine),
) -> [u8; ks10_panel::table::LAMPS] {
    set(b);
    let end = b.count + count;
    while b.count < end {
        b.step_idle(end).unwrap();
    }
    let mut lamps = [0; ks10_panel::table::LAMPS];
    b.brightness(&mut lamps);
    lamps
}

/// The lamps of a signal that are on for at least a third of the time of RUN.
fn on(lamps: &[u8], s: ks10_panel::Signal) -> u64 {
    let least = lamps[ks10_panel::table::RUN.first] / 3;
    assert!(least > 5, "{lamps:?}");
    lamps[s.first..s.first + s.count]
        .iter()
        .fold(0, |v, &l| v << 1 | u64::from(l > least))
}

// The front panel. The values are those of the program and of the state, worked out
// by hand.
#[test]
fn the_lamps_of_the_panel() {
    use ks10_panel::table::*;
    use plio::regmap::core::panel;
    // MOVE 3,@100(2) and JRST 1000: C(105) is 200.
    let program = [0o200162_000100, 0o254000_001000];
    let words = [(0o105, 0o200), (0o200, 0o123456_765432)];
    let Some(mut b) = with_dark_lamps(&program, &words, &[0, 5]) else {
        return;
    };
    let ps = [
        (RUN, panel::RUN, 1),
        (DISK, panel::DISK, 0x81),
        (TAPE, panel::TAPE, 2),
        (LINES, panel::LINES, 0o403),
        (CHAOS, panel::CHAOS, 1),
        (IMP, panel::IMP, 2),
        (STOP, panel::STOP, 1),
    ];
    let v = ps.iter().fold(0, |v, &(_, f, x)| v | x << f.lsb);
    let first = lamps_after(&mut b, 1_000_000, |b| {
        b.set_panel(v);
        b.flags = Flags(Flags::CRY0 | Flags::FXU | Flags::USERIO | Flags::USER);
        // Flag 30 is that of the interval timer, which comes on by itself.
        b.apr.flags = 0o203;
        b.pi.active = 0o123;
        b.pi.requested = 0o41;
    });
    for (s, _, x) in ps {
        assert_eq!(on(&first, s), u64::from(x));
    }
    // OV CRY0 CRY1 FOV FXU DCK FPD UIO TR2 TR1
    assert_eq!(on(&first, FLAGS), 0b01_0010_0100);
    let got = [MODE, APR_FLAGS, AC_BLOCK, PAGING, POWER].map(|s| on(&first, s));
    assert_eq!(got, [0b01, 0o203, 0, 0, 1]);
    let pi = [PI_ACTIVE, PI_IN_PROGRESS, PI_ON, PI_REQUEST, BUS_PI_REQUEST];
    assert_eq!(pi.map(|s| on(&first, s)), [0o123, 0, 0, 0o41, 0]);
    assert!(!pi_ok(&first));
    // The MOVE has two references of the memory, so it has most of the time of the core.
    // While the PS works, the lamps show the last one of the two.
    let got = [PC, ACCUMULATOR, INDIRECT, INDEX].map(|s| on(&first, s));
    assert_eq!(got, [0o1000, 3, 1, 2]);
    assert_eq!(on(&first, INSTRUCTION) & !0o254, 0);
    assert_eq!(on(&first, MEMORY_DATA), 0o123456_765432);
    // Bit 3 is only in the JRST. The address has 1000 of the JRST and 200 of the MOVE.
    let (both, jrst) = (first[INSTRUCTION.first + 1], first[INSTRUCTION.first + 3]);
    assert!(0 < jrst && jrst < both, "JRST {jrst}, both {both}");
    let e = |k| first[ADDRESS.first + k - 18];
    assert!(e(26) > 0 && e(28) > 0 && e(18) == 0, "the address");
    // The lamps go out slowly.
    let later = lamps_after(&mut b, 500_000, |b| b.set_panel(0));
    assert!(later[RUN.first] < first[RUN.first] && later[RUN.first] > 0);
    assert!(later[POWER.first] >= first[POWER.first]);
}

/// PI OK is on since the reset, as POWER.
fn pi_ok(lamps: &[u8]) -> bool {
    use ks10_panel::table::{PI_OK, POWER};
    lamps[PI_OK.first] >= lamps[POWER.first].saturating_sub(1)
}

// PI OK needs no level in progress and no request, and the block is that of UBR.
#[test]
fn the_pi_lamps_of_the_panel() {
    use ks10_panel::table::*;
    use plio::regmap::core::panel;
    for (in_progress, block) in [(0o24, 0), (0, 5)] {
        let Some(mut b) = with_dark_lamps(&[0o254000_001000], &[], &[]) else {
            return;
        };
        let lamps = lamps_after(&mut b, 1_000_000, |b| {
            b.set_panel(panel::RUN.mask());
            b.pi.in_progress = in_progress;
            b.ubr = W36::wrap(block << 27);
        });
        let got = [PI_IN_PROGRESS, AC_BLOCK, MODE].map(|s| on(&lamps, s));
        assert_eq!(got, [u64::from(in_progress), block, 0b10]);
        assert_eq!(pi_ok(&lamps), in_progress == 0);
    }
}

fn same(a: &mut Soft, b: &mut Machine, count: u64) {
    while b.count < count {
        b.step_idle(count).unwrap();
    }
    while a.count < count {
        a.step_idle(count).unwrap();
    }
    b.sync();
    assert_eq!((a.count, a.pc), (b.count, b.pc));
    assert_eq!(a.processor_state(), b.processor_state());
    assert!(a.mem == b.mem, "the memory");
}

#[test]
fn io_instructions() {
    let program = [
        0o714040_763001, // IOWRI 1,763001: the page RAM of adapter 3
        0o710100_763001, // IORDI 2,763001
        0o201140_000005, // MOVEI 3,5
        0o202140_003000, // MOVEM 3,3000
        0o710200_760012, // IORDI 4,760012: the DZ11
        0o713040_003001, // IOWR 1,@3001
        0o712240_003001, // IORD 5,@3001
        0o713340_003002, // IOWR 7,@3002: PAR ERR (bit 3) of the memory status register
        0o712300_003002, // IORD 6,@3002
        0o725040_760014, // IOWRBQ 1,760014, no device there
    ];
    let words = [(0o3001, 1 << 18 | 0o763002), (0o3002, 0o100000)];
    let Some((mut a, mut b)) = both(&program, &words, &[0o40123, 0, 0, 0, 0, 0, 1 << 32]) else {
        return;
    };
    same(&mut a, &mut b, 9);
    assert_eq!(b.counts.io, 7);
    assert_eq!(b.counts.on_the_ps, 0);
    assert_ne!(b.ac[2], W36::ZERO);
    assert_ne!(b.ac[6].get() >> 32, 0);
    // A word with bits 0 to 3 clear, after the answer with them.
    for m in [&mut a, &mut *b] {
        m.blocks[4][4] = W36::wrap(3);
    }
    same(&mut a, &mut b, 14);
    assert_eq!((b.counts.io, b.counts.on_the_ps), (8, 1), "the page fail");
}

// The trace has the PC words after the last instructions.
#[test]
fn the_trace() {
    let program = [
        0o120100_003000, // DMOVE 2,3000: more than one pass
        0o254000_001010, // JRST 1010
    ];
    let Some((mut a, mut b)) = both(&program, &[], &[]) else {
        return;
    };
    same(&mut a, &mut b, 4);
    let t: Vec<_> = b.trace().iter().map(|x| x.1).collect();
    assert_eq!(t[t.len() - 4..], [0o1001, 0o1010, 0o1011, 0o1012]);
}

// An address without an end, and an XCT of itself: the core stops for the
// request, and `ks10-core-soft` decides.
#[test]
fn an_instruction_without_an_end() {
    for w in [0o200060_001000, 0o256000_001000] {
        let Some((mut a, mut b)) = both(&[w], &[], &[]) else {
            return;
        };
        b.patience = 20_000;
        same(&mut a, &mut b, 2);
        assert_eq!(b.counts.on_the_ps, 2);
    }
}

// `ks10-core-soft` does the instructions while a breakpoint, a force check bit
// or ECC OFF is active, and the core goes on after it.
#[test]
fn the_ps_takes_over() {
    let program = [
        0o201040_000001, // MOVEI 1,1
        0o350000_003000, // AOS 3000
        0o254000_001000, // JRST 1000
    ];
    let Some((mut a, mut b)) = both(&program, &[], &[]) else {
        return;
    };
    same(&mut a, &mut b, 30);
    let logic = b.counts.logic;
    assert_eq!(logic, 30);
    b.debug.brk = Some(Break::Pc {
        pc: 0o1001,
        mode: Mode::Exec,
    });
    b.debug.on = true;
    let stop = loop {
        if let Err(e) = b.step_idle(1000) {
            break e;
        }
    };
    assert!(matches!(stop, Error::Stop(_)), "{stop:?}");
    b.sync();
    assert_eq!(b.pc, Half::wrap(0o1001));
    b.debug.brk = None;
    b.debug.on = false;
    same(&mut a, &mut b, 60);
    assert!(b.counts.logic > logic);
    let logic = b.counts.logic;
    for m in [&mut a, &mut *b] {
        m.mem.write_status(0o2); // one force check bit
    }
    same(&mut a, &mut b, 90);
    assert_eq!(b.counts.logic, logic);
    assert_eq!(a.mem.wrong_words().count(), 1);
    for m in [&mut a, &mut *b] {
        m.mem.write_status(0);
    }
    // The core reads the word with the wrong check bit: the PS does this
    // instruction, which corrects the word and stores it.
    same(&mut a, &mut b, 120);
    assert!(b.counts.logic > logic);
    assert_eq!(b.mem.wrong_words().count(), 0);
}

// The stop at an instruction count is exact, for each distance.
#[test]
fn each_limit() {
    let program = [
        0o271040_000001, // ADDI 1,1
        0o302040_000003, // CAIE 1,3
        0o254000_001000, // JRST 1000
        0o251100_003010, // BLT 2,3010
        0o400040_000000, // SETZ 1,
        0o201100_003000, // MOVEI 2,3000
        0o254000_001000, // JRST 1000
    ];
    let Some((mut a, mut b)) = both(&program, &[], &[0, 0o1000 << 18 | 0o3000]) else {
        return;
    };
    let mut count = 0;
    for n in (1..24).chain([1, 1, 2, 9, 40]) {
        count += n;
        same(&mut a, &mut b, count);
    }
}

// The operator changes a word that the cache of the core has, the PC, the flags
// and an AC of another block.
#[test]
fn changes_at_a_stop() {
    let program = [
        0o200040_003000, // MOVE 1,3000
        0o254000_001000, // JRST 1000
    ];
    let Some((mut a, mut b)) = both(&program, &[(0o3000, 5)], &[]) else {
        return;
    };
    same(&mut a, &mut b, 20);
    for m in [&mut a, &mut *b] {
        m.mem.set(0o3000, W36::wrap(0o123456_654321));
        m.mem.set(0o1002, W36::wrap(0o202040_003001)); // MOVEM 1,3001
        m.mem.set(0o1001, W36::wrap(NOP));
        m.blocks[3][7] = W36::wrap(0o777777_000001);
        m.ac[0] = W36::wrap(0o707070_123123);
        m.flags.set(Flags::AROV);
        m.pc = Half::wrap(0o1000);
    }
    same(&mut a, &mut b, 25);
    assert_eq!(b.mem.get(0o3001), Some(W36::wrap(0o123456_654321)));
}

/// The PS writes a word that the core has in its cache. The core must see the new
/// word at the next start, in each way of the cache and with each tag.
#[test]
fn writes_of_the_ps() {
    for at in [0o3000, 0o23000, 0o5000, 0o43000] {
        let program = [
            0o200040_000000 | at, // MOVE 1,at
            0o254000_001000,      // JRST 1000
        ];
        let Some((_, mut b)) = both(&program, &[(at as _, 5)], &[]) else {
            return;
        };
        for n in 100..120 {
            b.sync();
            b.pc = Half::wrap(0o1000);
            b.mem.set(at as usize, W36::wrap(n));
            let c = b.count;
            b.step_idle(c + 2).unwrap();
            b.sync();
            assert_eq!(b.ac[1].get(), n, "the word at {at:o}");
        }
    }
}

/// The logic keeps its counters when a program ends. The next one starts from 0.
#[test]
fn clocks_of_this_machine() {
    let Some((_, mut b)) = both(&[0o254000_001000], &[], &[]) else {
        return;
    };
    assert_eq!(b.clocks(), (0, 0));
    b.sync();
    b.pc = Half::wrap(0o1000);
    let c = b.count;
    b.step_idle(c + 1000).unwrap();
    let (clocks, io) = b.clocks();
    assert!((1000..10_000).contains(&clocks), "{clocks} clocks");
    assert_eq!(io, 0);
}

/// Without input and I/O, the core stops only at the ticks of the 1 ms clock.
#[test]
fn starts_without_work_of_the_ps() {
    let Some((_, mut b)) = both(&[0o254000_001000], &[], &[]) else {
        return;
    };
    b.sync();
    b.pc = Half::wrap(0o1000);
    b.timer.per_ms = 25_000;
    let (c, starts) = (b.count, b.counts.starts);
    b.step_idle(c + 250_000).unwrap();
    let starts = b.counts.starts - starts;
    assert!((10..=12).contains(&starts), "{starts} starts");
}

/// After a short work, the processor comes back to the idle loop of ITS. The core
/// does not do the passes of the loop up to the next tick.
#[test]
fn the_idle_loop_after_a_short_work() {
    const AOJA: u64 = 0o344040_000003; // AOJA 1,3 in AC 3
    let program = [0o201100_000005, 0o254000_000003]; // MOVEI 2,5 / JRST 3
    let Some((_, mut b)) = both(&program, &[], &[]) else {
        return;
    };
    b.timer.per_ms = 25_000;
    for _ in 0..3 {
        b.sync();
        b.ac[3] = W36::wrap(AOJA);
        b.pc = Half::wrap(3);
        let c = b.count;
        assert!(b.step_idle(c + 1000).unwrap() > 900);
        b.sync();
        b.pc = Half::wrap(0o1000);
        let (c, logic) = (b.count, b.counts.logic);
        b.step_idle(c + 20_000).unwrap();
        let logic = b.counts.logic - logic;
        assert!(
            (2..=256).contains(&logic),
            "{logic} instructions in the logic"
        );
        b.sync();
        assert_eq!((b.count, b.ac[2].get()), (c + 20_000, 5));
    }
}
