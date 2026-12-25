//! The DEC diagnostics on the core, with `ks10-core-soft` as the reference
//! (docs/core.md, "The comparison"). `ks10-core-soft` has the devices and the
//! 8080.

use ks10_core_soft::Machine;
use ks10_machine::console::Script;
use ks10_machine::diag::{self, DSKCG_END_PC, DSKCG_FIXTURE, DSKCG_LH, How};
use pdp10::{Half, W36};

use crate::pair::{Pair, same_memory};

/// A program that does not end sooner stops here, without an error.
const LIMIT: u64 = 3_000_000;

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
    let mut p = Pair::new(tb, m)?;
    let mut seen = 0;
    let mut past_end = false;
    let text = |m: &Machine| String::from_utf8_lossy(&m.console.output).replace('\r', "");
    let fail = |m: &Machine, e: String| format!("{name}: {e}\n{}", text(m));
    let done = loop {
        let m = &mut p.m;
        match &end {
            End::Count(n) if m.mem[PASCNT].get() >= *n && !m.mem[PASCNT].bit(0) => break true,
            End::Pc(pc) if m.pc.get() == *pc => break true,
            End::Text(t) if m.console.output.len() != seen => {
                seen = m.console.output.len();
                if text(m).contains(t) {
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
        let stop = match end {
            End::Pc(pc) => Some(pc),
            _ => None,
        };
        if !p.advance(limit, stop).map_err(|e| fail(&p.m, e))? {
            // The core did the next instructions too.
            past_end = true;
            break true;
        }
    };
    let (m, logic) = (&p.m, p.logic);
    if text(m).contains("ERROR") {
        return Err(fail(m, "an error message".into()));
    }
    let m = &p.m;
    if !past_end {
        p.b.dump(m.mem.len())
            .and_then(|d| same_memory(m, &d))
            .map_err(|e| fail(m, e))?;
    }
    Ok(format!(
        "{name}: {} {} instructions, {logic} in the logic, {} on the PS; {:.3} clocks for each one in the logic",
        if done { "passes," } else { "no error in" },
        m.count,
        p.on_the_ps,
        p.clocks as f64 / logic as f64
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
