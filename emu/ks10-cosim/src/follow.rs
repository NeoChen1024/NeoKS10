//! `ks10-core-soft` follows the core: it does the instruction of each
//! record and compares the result (docs/core.md, "The comparison").

use ks10_core_soft::Machine;
use ks10_core_soft::flags::Flags;
use pdp10::{Half, W36};

use crate::bench::Record;

/// The writes of main memory of one step.
fn step(m: &mut Machine) -> Result<Vec<u32>, String> {
    if let Some(r) = &mut m.debug.refs {
        r.clear();
    }
    m.step()
        .map_err(|s| format!("ks10-core-soft stops: {s:?}"))?;
    let refs = m.debug.refs.as_deref().unwrap_or_default();
    Ok(refs.iter().filter(|r| r.1).map(|r| r.0).collect())
}

fn word_at(m: &Machine, a: Half) -> W36 {
    let a = a.get() as usize;
    if a < 16 { m.ac[a] } else { m.mem[a] }
}

/// Do the instruction of the record and compare all that it changed.
pub fn follow(m: &mut Machine, r: &Record) -> Result<(), String> {
    let word = word_at(m, m.pc);
    if (m.pc, word) != (r.pc, r.word) {
        return Err(format!(
            "{} {} in the core, {} {} here",
            r.pc,
            r.word.halves_text(),
            m.pc,
            word.halves_text()
        ));
    }
    let mut ac = m.ac;
    let writes = step(m)?;
    let mut bad = Vec::new();
    let flags = m.flags.0 & Flags::ALL;
    if (m.pc, flags) != (r.next, r.flags) {
        bad.push(format!(
            "next {} flags {:o} in the core, {} {flags:o} here",
            r.next, r.flags, m.pc
        ));
    }
    for &(k, w) in &r.acs {
        ac[k] = w;
    }
    for (k, (core, here)) in ac.iter().zip(&m.ac).enumerate() {
        if core != here {
            bad.push(format!(
                "AC {k:o}: {} in the core, {} here",
                core.halves_text(),
                here.halves_text()
            ));
        }
    }
    let here: Vec<_> = writes.iter().map(|&a| (a, m.mem[a as usize])).collect();
    let core: Vec<_> = r.mem.into_iter().collect();
    if core != here {
        let text = |v: &[(u32, W36)]| {
            v.iter()
                .map(|(a, w)| format!("{a:o}/{}", w.halves_text()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        bad.push(format!(
            "writes [{}] in the core, [{}] here",
            text(&core),
            text(&here)
        ));
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} {}: {}",
            r.pc,
            r.word.halves_text(),
            bad.join("; ")
        ))
    }
}

/// What an instruction of the PS changed.
pub struct Changes {
    pub acs: Vec<(usize, W36)>,
    pub mem: Vec<(u32, W36)>,
}

/// Do an instruction for the core, which stopped before it.
pub fn for_the_core(m: &mut Machine) -> Result<Changes, String> {
    let ac = m.ac;
    let writes = step(m)?;
    Ok(Changes {
        acs: (0..16)
            .filter(|&k| ac[k] != m.ac[k])
            .map(|k| (k, m.ac[k]))
            .collect(),
        mem: writes.iter().map(|&a| (a, m.mem[a as usize])).collect(),
    })
}
