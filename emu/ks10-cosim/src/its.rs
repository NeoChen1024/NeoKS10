//! The boot of ITS, a login and an assembly with MIDAS on the core, with
//! `ks10-core-soft` as the reference. The work has some parts, which run at
//! the same time. `ks10-core-soft` alone goes to the start of each part, so a
//! part starts from a state of the real program.

use std::path::Path;

use ks10_core_soft::Machine;
use ks10_machine::boot;
use ks10_machine::console::Script;

use crate::pair::{Pair, same_memory};

/// More instructions than the work has.
const LIMIT: u64 = 1_000_000_000;
/// The distance of the possible starts of a part, in instructions that are not
/// in the idle loop.
const GRAIN: u64 = 10_000;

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

fn text(m: &Machine) -> String {
    String::from_utf8_lossy(&m.console.output).replace('\r', "")
}

fn done(m: &Machine) -> bool {
    text(m).contains(":KILL")
}

/// A machine with its own copy of the disk image.
struct Its {
    m: Machine,
    script: Script,
}

impl Its {
    fn new(disk: &Path, copy: &Path) -> Result<Its, String> {
        let io = |e: std::io::Error| format!("the copy of the disk: {e}");
        std::fs::copy(disk, copy).map_err(io)?;
        let f = std::fs::File::options()
            .read(true)
            .write(true)
            .open(copy)
            .map_err(io)?;
        // The file goes away when the machine does.
        std::fs::remove_file(copy).map_err(io)?;
        let mut m = Machine::new();
        m.io.disk.attach(0, f, false);
        boot::boot_disk(&mut m, 0).map_err(|e| format!("the boot: {e:?}"))?;
        Ok(Its {
            m,
            script: script(),
        })
    }

    /// Go on with `ks10-core-soft` alone. Returns 1 if the step was not in the
    /// idle loop.
    fn step(&mut self, limit: u64) -> Result<u64, String> {
        self.script.tick(self.m.count, &mut self.m.console);
        let due = self.script.due(&self.m.console).unwrap_or(u64::MAX);
        let work = !self.m.idle();
        self.m
            .step_idle(limit.min(due))
            .map_err(|e| format!("ks10-core-soft: {e:?}"))?;
        Ok(u64::from(work))
    }
}

/// The instruction counts at which the parts start, and that of the end.
fn starts(mut its: Its, parts: usize) -> Result<Vec<u64>, String> {
    let (mut work, mut marks, mut seen) = (0, Vec::new(), 0);
    loop {
        if work >= GRAIN * marks.len() as u64 {
            marks.push(its.m.count);
        }
        if its.m.console.output.len() != seen {
            seen = its.m.console.output.len();
            if done(&its.m) {
                break;
            }
        }
        if its.m.count >= LIMIT {
            return Err(format!("no end\n{}", text(&its.m)));
        }
        work += its.step(LIMIT)?;
    }
    let mut starts: Vec<_> = (0..parts).map(|k| marks[marks.len() * k / parts]).collect();
    starts.push(its.m.count);
    Ok(starts)
}

/// One part, from the count `from` to the count `to`, or to the end of the
/// work for the last one.
fn part(tb: &str, mut its: Its, from: u64, to: Option<u64>) -> Result<Pair, String> {
    while its.m.count < from {
        its.step(from)?;
    }
    let Its { m, mut script } = its;
    let mut p = Pair::new(tb, m)?;
    let end = to.unwrap_or(LIMIT);
    while p.m.count < end && !(to.is_none() && done(&p.m)) {
        script.tick(p.m.count, &mut p.m.console);
        let due = script.due(&p.m.console).unwrap_or(u64::MAX);
        p.advance(due.min(end), None)
            .map_err(|e| format!("at {}: {e}\n{}", p.m.count, text(&p.m)))?;
    }
    if to.is_none() && !done(&p.m) {
        return Err(format!("no end\n{}", text(&p.m)));
    }
    let core = p.b.dump(p.m.mem.len())?;
    same_memory(&p.m, &core)?;
    Ok(p)
}

/// Run the work in `parts` parts. The copies of `disk` are in `dir`.
pub fn all(tb: &str, disk: &Path, dir: &Path, parts: usize) -> Result<(), String> {
    let machine = |k: usize| Its::new(disk, &dir.join(format!("rp0-{k}.dsk")));
    let starts = starts(machine(parts)?, parts)?;
    let machine = &machine;
    let results: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..parts)
            .map(|k| {
                let (from, to) = (starts[k], starts[k + 1]);
                let to = (k + 1 < parts).then_some(to);
                s.spawn(move || part(tb, machine(k)?, from, to))
            })
            .collect();
        let end = |r: std::thread::Result<_>| r.unwrap_or(Err("a thread ended".into()));
        threads.into_iter().map(|t| end(t.join())).collect()
    });
    let mut failed = 0;
    let (mut logic, mut clocks, mut events, mut on_the_ps) = (0, 0, 0, 0);
    let mut stops = std::collections::BTreeMap::<u64, u64>::new();
    for (k, r) in results.into_iter().enumerate() {
        match r {
            Ok(p) => {
                logic += p.logic;
                clocks += p.clocks;
                events += p.events;
                on_the_ps += p.on_the_ps;
                for (op, n) in &p.stops {
                    *stops.entry(*op).or_default() += n;
                }
                println!(
                    "part {k}: equal to {}, {} in the logic, {} on the PS, {:.3} clocks for each one in the logic",
                    p.m.count,
                    p.logic,
                    p.on_the_ps,
                    p.clocks as f64 / p.logic as f64
                );
            }
            Err(e) => {
                failed += 1;
                println!("part {k}: FAIL {e}");
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} parts fail"));
    }
    println!(
        "the boot, the login and MIDAS: {logic} instructions and events in the logic, {events} of them events, {on_the_ps} steps on the PS, {:.3} clocks for each one in the logic",
        clocks as f64 / logic as f64
    );
    let mut stops: Vec<_> = stops.into_iter().collect();
    stops.sort_by_key(|s| std::cmp::Reverse(s.1));
    let name = |op: u64| match op {
        0o1000 => "a page fail or an event".to_string(),
        _ => format!("{op:03o}"),
    };
    let stops: Vec<_> = stops
        .iter()
        .map(|s| format!("{} {}", name(s.0), s.1))
        .collect();
    println!("the logic stopped at: {}", stops.join(", "));
    Ok(())
}
