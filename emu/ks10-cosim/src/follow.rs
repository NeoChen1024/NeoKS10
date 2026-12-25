//! `ks10-core-soft` follows the core: it does the instruction of each
//! record and compares the result (docs/core.md, "The comparison").

use std::collections::HashMap;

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

pub fn word_at(m: &Machine, a: Half) -> W36 {
    let a = a.get() as usize;
    if a < 16 { m.ac[a] } else { m.mem[a] }
}

/// Do the instruction of the record and compare all that it changed.
pub fn follow(m: &mut Machine, r: &Record) -> Result<(), String> {
    let word = word_at(m, m.pc);
    let old = m.ac;
    if (m.pc, word) != (r.pc, r.word) {
        return Err(format!(
            "{} {} in the core, {} {} here",
            r.pc,
            r.word.halves_text(),
            m.pc,
            word.halves_text()
        ));
    }
    let writes = step(m)?;
    compare(m, old, &writes, r)
}

/// Compare the state after an instruction with its record. `ac` has the ACs
/// before it.
fn compare(m: &Machine, mut ac: [W36; 16], writes: &[u32], r: &Record) -> Result<(), String> {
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
    // The last word of each address: IDPB can write one address twice.
    let end: HashMap<u32, W36> = r.mem.iter().copied().collect();
    let core: Vec<_> = r.mem.iter().map(|w| (w.0, end[&w.0])).collect();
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

/// The core had no stop in many clocks. That is correct only for an address
/// or an XCT without an end, or for a long BLT. `r` has the passes that are
/// done. Returns the words of memory that the core did not write.
pub fn endless(m: &mut Machine, r: Option<Record>) -> Result<Vec<(u32, W36)>, String> {
    let (pc, old) = (m.pc, m.ac);
    let i = instruction(m)?;
    let mut r = r.unwrap_or(Record {
        flags: m.flags.0 & Flags::ALL,
        ..Record::default()
    });
    let writes = step(m)?;
    if m.pc == pc {
        r.next = pc;
        compare(m, old, &writes, &r)?;
        return Ok(Vec::new());
    }
    let all: Vec<_> = writes.iter().map(|&a| (a, m.mem[a as usize])).collect();
    if i.field(0, 8) != 0o251 || !r.mem.iter().zip(&writes).all(|(x, y)| x.0 == *y) {
        return Err(format!("{pc} {}: no end", i.halves_text()));
    }
    Ok(all)
}

/// A reset came after some passes of an instruction: do them here.
pub fn divided(m: &mut Machine, r: &Record) {
    for &(a, w) in &r.mem {
        m.mem.set(a as usize, w);
    }
    for &(k, w) in &r.acs {
        m.ac[k] = w;
    }
    m.flags = Flags(r.flags);
}

/// The instruction at the PC, or the one that XCT gives.
pub fn instruction(m: &mut Machine) -> Result<W36, String> {
    let mut w = word_at(m, m.pc);
    for _ in 0..100 {
        if w.field(0, 8) != 0o256 {
            break;
        }
        match m.ea(w) {
            Ok(Some((e, _))) => w = word_at(m, e),
            _ => break,
        }
    }
    Ok(w)
}

/// Do a step with the devices, for the core. Returns the words of memory that
/// changed. MUUO, a trap and an interrupt write to physical addresses in the
/// process tables, which are not in the list of the references.
pub fn alone(m: &mut Machine) -> Result<Vec<(u32, W36)>, String> {
    let tables: Vec<_> = [m.ept_addr(0), m.upt_addr(0)]
        .iter()
        .flat_map(|&t| t..t + 512)
        .filter(|&a| a < 1 << 18)
        .map(|a| (a, m.mem[a as usize]))
        .collect();
    let mut writes = step(m)?;
    writes.extend(m.mem.take_device_log());
    let changed = tables.iter().filter(|&&(a, w)| m.mem[a as usize] != w);
    writes.extend(changed.map(|x| x.0));
    Ok(writes
        .iter()
        .filter(|a| (16..1 << 18).contains(*a))
        .map(|&a| (a, m.mem[a as usize]))
        .collect())
}

/// Do an instruction for the core, which stopped before it. Returns the
/// words of memory that it wrote.
pub fn for_the_core(m: &mut Machine) -> Result<Vec<(u32, W36)>, String> {
    let writes = step(m)?;
    Ok(writes.iter().map(|&a| (a, m.mem[a as usize])).collect())
}
