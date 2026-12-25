//! The DEC diagnostics on the core, with `ks10-core-soft` as the reference
//! (docs/core.md, "The comparison"). `ks10-core-soft` has the devices and the
//! 8080. The core runs up to the next event of `ks10-core-soft`, which then
//! follows each record. An event, and an instruction that the logic does not
//! have, are steps of `ks10-core-soft` alone. The core gets their result.

use ks10_core_soft::Machine;
use ks10_core_soft::flags::Flags;
use ks10_machine::console::Script;
use ks10_machine::diag::{self, DSKCG_END_PC, DSKCG_FIXTURE, DSKCG_LH, How};
use pdp10::{Half, W36};

use crate::bench::{Bench, Cause, Run};
use crate::follow;

/// A program that does not end sooner stops here, without an error.
const LIMIT: u64 = 3_000_000;

/// After the request to stop, the instructions in A to W still end.
const IN_FLIGHT: u64 = 4;

/// How a program ends.
enum End {
    /// Word 30047 counts the passes.
    Count(u64),
    Text(String),
    Pc(u64),
}

/// The word that counts the passes (docs/verification.md, "Diagnostics").
const PASCNT: usize = 0o30047;

fn one(tb: &str, name: &str, how: &How, rh: &str, passes: u64) -> Result<String, String> {
    let d = diag::dir().ok_or("KS10_DIAG_DIR is not set")?;
    let mut m = Machine::new();
    let mut script = Script::default();
    let mut subsm = |m: &mut Machine, lh: &str| {
        diag::load(m, &d, "subsm");
        script.answer("TTY SWITCH CONTROL", "Y\r");
        script.answer("LH SWITCHES", &format!("{lh}\r"));
        script.answer("RH SWITCHES", &format!("{rh}\r"));
    };
    let end = match how {
        How::Skip(why) => return Ok(format!("{name}: not run, it tests {why}")),
        How::Alone => End::Count(passes),
        How::Subsm(lh) => {
            subsm(&mut m, lh);
            End::Text(format!("END PASS {passes}."))
        }
        How::Dskcg => {
            subsm(&mut m, DSKCG_LH);
            End::Pc(DSKCG_END_PC)
        }
    };
    diag::load(&mut m, &d, &name.to_lowercase());
    if let How::Dskcg = how {
        m.mem.set(DSKCG_FIXTURE.0, W36::wrap(DSKCG_FIXTURE.1));
    }
    m.pc = Half::wrap(0o30000);
    m.debug.log_refs(true);
    m.mem.log_device_writes(true);

    let mut b = Bench::new(tb, 1)?;
    for a in 16..1u32 << 18 {
        let w = m.mem[a as usize];
        if w != W36::ZERO {
            b.memory(a, w)?;
        }
    }
    let (mut logic, mut on_the_ps, mut clocks, mut seen) = (0u64, 0u64, 0, 0);
    let mut past_end = false;
    let mut out = Run::default();
    let mut given = false; // the core has the state of `m`
    let text = |m: &Machine| String::from_utf8_lossy(&m.console.output).replace('\r', "");
    let fail = |m: &Machine, e: String| format!("{name}: {e}\n{}", text(m));
    let done = loop {
        match &end {
            End::Count(n) if m.mem[PASCNT].get() >= *n && !m.mem[PASCNT].bit(0) => break true,
            End::Pc(pc) if m.pc.get() == *pc => break true,
            End::Text(t) if m.console.output.len() != seen => {
                seen = m.console.output.len();
                if text(&m).contains(t) {
                    break true;
                }
            }
            _ => {}
        }
        if m.count >= LIMIT {
            break false;
        }
        script.tick(m.count, &mut m.console);
        let limit = script.due(&m.console).unwrap_or(u64::MAX);
        let n = m.plain_until().map_or(0, |t| {
            t.min(limit).saturating_sub(m.count + IN_FLIGHT).min(200)
        });
        if n > 0 {
            if !given {
                for k in 0..16 {
                    b.ac(k, m.ac[k])?;
                }
                b.pc(m.pc)?;
                b.flags(m.flags.0 & Flags::ALL)?;
                given = true;
            }
            let cause = b.go(n, (0, 0), 1_000_000, &mut out)?;
            for r in &out.records {
                if matches!(end, End::Pc(pc) if m.pc.get() == pc) {
                    // The core did the next instructions too.
                    past_end = true;
                    break;
                }
                follow::follow(&mut m, r).map_err(|e| fail(&m, e))?;
            }
            if past_end {
                break true;
            }
            logic += out.records.len() as u64;
            clocks += out.clocks;
            match cause {
                Cause::Request => continue,
                Cause::Instruction => on_the_ps += 1,
                Cause::Time => return Err(fail(&m, format!("no stop at {}", m.pc))),
            }
            // The next event can be at this instruction.
        }
        for (a, w) in follow::alone(&mut m).map_err(|e| fail(&m, e))? {
            b.memory(a, w)?;
        }
        given = false;
    };
    if text(&m).contains("ERROR") {
        return Err(fail(&m, "an error message".into()));
    }
    for (a, w) in b.dump()?.into_iter().enumerate().skip(16) {
        if w != m.mem[a] && !past_end {
            return Err(fail(&m, format!("the word at {a:o} differs at the end")));
        }
    }
    Ok(format!(
        "{name}: {} {} instructions, {logic} in the logic, {on_the_ps} on the PS; {:.3} clocks for each one in the logic",
        if done { "passes," } else { "no error in" },
        m.count,
        clocks as f64 / logic as f64
    ))
}

/// Run each program of the run file for `passes` passes at most.
pub fn all(tb: &str, passes: u64) -> Result<(), String> {
    let d = diag::dir().ok_or("KS10_DIAG_DIR is not set")?;
    let list = diag::run_file(&d);
    let results: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = list
            .iter()
            .map(|(name, rh, n)| {
                s.spawn(move || {
                    let how = diag::how(name, "the cache").ok_or(format!("{name}: no decision"))?;
                    one(tb, name, &how, rh, passes.min(*n))
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().unwrap_or(Err("a thread ended".into())))
            .collect()
    });
    let mut failed = 0;
    for r in results {
        match r {
            Ok(t) => println!("{t}"),
            Err(e) => {
                failed += 1;
                println!("FAIL {e}");
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} programs fail"));
    }
    Ok(())
}
