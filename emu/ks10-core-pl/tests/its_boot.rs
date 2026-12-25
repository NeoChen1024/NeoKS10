//! The ITS boot, a login and an assembly with MIDAS on the Verilator model of the
//! logic, with `ks10-core-soft` as the reference: `make its-boot-pl`. The two
//! machines must have the same state at the same instruction count.
//!
//! The work has some parts, which run at the same time. `ks10-core-soft` alone
//! goes to the start of each part.
//!
//! `KS10_PL_MODEL` is the model (`tb/core/tb_pl.cpp`), `KS10_ITS_DISK` the disk
//! image (the test uses copies), `KS10_PL_PARTS` the number of parts. With
//! `KS10_PL_MODEL=board`, the core is that of the board, and the test has one part:
//! up to the instruction count `KS10_PL_LIMIT`, with a comparison each
//! `KS10_PL_GRAIN` instructions.

use std::path::Path;

use ks10_core_pl::Machine;
use ks10_core_pl::machine::Counts;
use ks10_core_soft::Machine as Soft;
use ks10_machine::boot;
use ks10_machine::console::Script;

/// More instructions than the work has.
const LIMIT: u64 = 1_000_000_000;

fn var(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

fn number(k: &str, default: u64) -> u64 {
    var(k).map_or(default, |v| v.parse().unwrap())
}

fn attach(m: &mut Soft, disk: &Path, name: &str) {
    // The directory of the build does not exist on the board.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let dir = if dir.is_dir() { dir } else { Path::new(".") };
    let copy = dir.join(name);
    std::fs::copy(disk, &copy).unwrap();
    let f = std::fs::File::options()
        .read(true)
        .write(true)
        .open(&copy)
        .unwrap();
    std::fs::remove_file(copy).unwrap();
    m.io.disk.attach(0, f, false);
    boot::boot_disk(m, 0).unwrap();
}

/// The input of `tests/mips/mips.script`.
fn script() -> Script {
    let mut s = Script::default();
    s.answer("DSKDMP", "its\r");
    s.answer("\r", "\x1bg");
    s.answer("DELRNM", "\x1a");
    s.answer("Fair", ":login neoks\r");
    s.answer("LOGIN  NEOKS", ":midas sys1;ts stink_sysen2;stink\r");
    s
}

/// The limit of the next step, after the input that is due.
fn next(m: &mut Soft, s: &mut Script, limit: u64) -> u64 {
    s.tick(m.count, &mut m.console);
    let due = s.due(&m.console).unwrap_or(u64::MAX);
    limit.min(due.max(m.count + 1))
}

fn go_to(m: &mut Soft, s: &mut Script, count: u64) {
    while m.count < count {
        let limit = next(m, s, count);
        m.step_idle(limit).unwrap();
    }
}

/// The counts at which the parts start, and the end of the work. Each part has
/// the same number of steps outside the idle loop.
fn starts(disk: &Path, parts: usize) -> Vec<u64> {
    let (mut m, mut s) = (Soft::new(), script());
    attach(&mut m, disk, "pl-starts.dsk");
    let (mut marks, mut work, mut seen) = (vec![], 0u64, 0);
    loop {
        if work.is_multiple_of(10_000) {
            marks.push(m.count);
        }
        if m.console.output.len() != seen {
            seen = m.console.output.len();
            if m.console.output.windows(5).any(|w| w == b":KILL") {
                break;
            }
        }
        assert!(m.count < LIMIT, "no end");
        work += u64::from(!m.idle());
        let limit = next(&mut m, &mut s, LIMIT);
        m.step_idle(limit).unwrap();
    }
    let mut v: Vec<_> = (0..parts).map(|k| marks[marks.len() * k / parts]).collect();
    v.push(m.count);
    v
}

/// Do one part. Returns what the PS did, and the clocks of the core.
fn part(model: &Path, disk: &Path, k: usize, from: u64, to: u64) -> (Counts, u64) {
    let mut a = Soft::new();
    let mut b = match model.to_str() {
        Some("board") => Machine::on_board().unwrap(),
        _ => Machine::on_model(model).unwrap(),
    };
    // The distance of two comparisons of the complete state.
    let grain = number("KS10_PL_GRAIN", 100_000);
    attach(&mut a, disk, &format!("pl-a{k}.dsk"));
    attach(&mut b, disk, &format!("pl-b{k}.dsk"));
    let (mut sa, mut sb) = (script(), script());
    go_to(&mut a, &mut sa, from);
    // `ks10-core-soft` inside the machine, on the memory of the core.
    go_to(&mut b, &mut sb, from);
    let mut check = from;
    loop {
        let (x, y) = (&a.console.output, &b.console.output);
        assert!(x == y, "part {k}: the output at {}", a.count);
        if b.count >= check {
            check = b.count + grain;
            b.sync();
            let (x, y) = (a.processor_state(), b.processor_state());
            assert!(x == y, "part {k}, at {}:\n{x:?}\n{y:?}", a.count);
        }
        if b.count >= to {
            break;
        }
        let limit = next(&mut b, &mut sb, to.min(check));
        b.step_idle(limit)
            .unwrap_or_else(|e| panic!("part {k}: {e:?} at {}", b.count));
        go_to(&mut a, &mut sa, b.count);
        assert_eq!(a.count, b.count);
    }
    assert!(a.mem.data() == b.mem.data(), "part {k}: the memory");
    let (clocks, _) = b.clocks();
    println!("part {k}: equal from {from} to {to}, {:?}", b.counts);
    (b.counts, clocks)
}

#[test]
fn the_same_state_at_the_same_count() {
    let (Some(model), Some(disk)) = (var("KS10_PL_MODEL"), var("KS10_ITS_DISK")) else {
        println!("SKIPPED: KS10_PL_MODEL and KS10_ITS_DISK are not set");
        return;
    };
    let (model, disk) = (Path::new(&model), Path::new(&disk));
    let at = match model.to_str() {
        Some("board") => vec![0, number("KS10_PL_LIMIT", 1_000_000)],
        _ => starts(disk, number("KS10_PL_PARTS", 8) as usize),
    };
    let results: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = at
            .windows(2)
            .enumerate()
            .map(|(k, w)| (k, w[0], w[1]))
            .map(|(k, from, to)| s.spawn(move || part(model, disk, k, from, to)))
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let sum = |f: fn(&Counts) -> u64| results.iter().map(|r| f(&r.0)).sum::<u64>();
    let logic = sum(|c| c.logic);
    let clocks: u64 = results.iter().map(|r| r.1).sum();
    println!(
        "the boot, the login and MIDAS: {logic} instructions and events in the logic, {} I/O instructions, {} steps on the PS, {} starts, {:.3} clocks for each one in the logic",
        sum(|c| c.io),
        sum(|c| c.on_the_ps),
        sum(|c| c.starts),
        clocks as f64 / logic as f64
    );
}
