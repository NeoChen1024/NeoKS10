//! `ks10-core-soft` follows the core: it does the instruction of each
//! record and compares the result (docs/core.md, "The comparison").

use std::collections::HashMap;

use ks10_core_soft::apr::Pi;
use ks10_core_soft::flags::Flags;
use ks10_core_soft::{Machine, Stop};
use pdp10::{Half, W36};

use crate::bench::{Bench, Record, Run};

/// The writes of memory of one step.
fn step(m: &mut Machine) -> Result<Vec<u32>, Stop> {
    if let Some(r) = &mut m.debug.refs {
        r.clear();
    }
    if let Some(r) = &mut m.debug.phys {
        r.clear();
    }
    let end = m.step();
    let refs = m.debug.refs.as_deref().unwrap_or_default();
    let mut writes: Vec<u32> = refs.iter().filter(|r| r.1).map(|r| r.0).collect();
    writes.extend(m.debug.phys.iter().flatten());
    end.map(|()| writes)
}

/// The most instructions that the core can do before `ks10-core-soft` must do
/// the work of a device. After the request to stop, the instructions in A to W
/// still end.
pub fn most(m: &Machine) -> u64 {
    const IN_FLIGHT: u64 = 4;
    m.plain_until()
        .map_or(0, |t| t.saturating_sub(m.count + IN_FLIGHT))
}

fn stops(s: Stop) -> String {
    format!("ks10-core-soft stops: {s:?}")
}

pub fn word_at(m: &Machine, a: Half) -> W36 {
    let a = a.get() as usize;
    if a < 16 { m.ac[a] } else { m.mem[a] }
}

/// The interrupt before the next instruction: its level, and true if one of
/// the requests `bus` of the devices has this level.
pub fn interrupt(m: &Machine, bus: u8) -> Option<bool> {
    let apr = if m.apr.requesting() && m.apr.level != 0 {
        Pi::level_bit(m.apr.level)
    } else {
        0
    };
    let n = m.pi.accept(apr | bus)?;
    Some(bus & Pi::level_bit(n) != 0)
}

/// Do the instruction of the record and compare all that it changed. The core
/// has the requests `bus`.
pub fn follow(m: &mut Machine, r: &Record, bus: u8) -> Result<(), String> {
    let word = word_at(m, m.pc);
    let old = (m.cur_block, m.ac);
    let event = interrupt(m, bus);
    if event == Some(true) || event.is_some() != r.event {
        return Err(format!(
            "{}: interrupt {} in the core, {event:?} here",
            r.pc, r.event
        ));
    }
    if (m.pc, word) != (r.pc, r.word) {
        return Err(format!(
            "{} {} in the core, {} {} here",
            r.pc,
            r.word.halves_text(),
            m.pc,
            word.halves_text()
        ));
    }
    let writes = step(m).map_err(stops)?;
    compare(m, old, &writes, r)
}

/// The core stopped inside an LUUO, before the instruction at 41: take back
/// its store at 40. The next start does the LUUO again.
pub fn inside(m: &Machine, b: &mut Bench, out: &Run) -> Result<(), String> {
    match out.divided {
        Some(_) => b.memory(0o40, m.mem[0o40]),
        None => Ok(()),
    }
}

/// Compare the state after an instruction with its record. `block` and `ac`
/// have the ACs before it.
fn compare(
    m: &Machine,
    (block, mut ac): (u8, [W36; 16]),
    writes: &[u32],
    r: &Record,
) -> Result<(), String> {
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
    let now = if m.cur_block == block {
        &m.ac
    } else {
        &m.blocks[usize::from(block)]
    };
    for (k, (core, here)) in ac.iter().zip(now).enumerate() {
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
    let (pc, old) = (m.pc, (m.cur_block, m.ac));
    let i = instruction(m);
    let mut r = r.unwrap_or(Record {
        flags: m.flags.0 & Flags::ALL,
        ..Record::default()
    });
    let writes = step(m).map_err(stops)?;
    if m.pc == pc {
        r.next = pc;
        // An LUUO whose instruction is an LUUO.
        if r.mem.iter().all(|w| w.0 == 0o40) && writes.iter().all(|&a| a == 0o40) {
            r.mem = vec![(0o40, m.mem[0o40]); writes.len()];
        }
        compare(m, old, &writes, &r)?;
        // The two stopped at different LUUOs.
        return Ok(vec![(0o40, m.mem[0o40])]);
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
fn instruction(m: &mut Machine) -> W36 {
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
    w
}

/// Do a step with the devices, for the core. Returns the words of memory that
/// changed.
pub fn alone(m: &mut Machine) -> Result<Vec<(u32, W36)>, Stop> {
    let mut writes = step(m)?;
    writes.extend(m.mem.take_device_log());
    Ok(writes
        .iter()
        .filter(|a| (**a as usize) < m.mem.len())
        .map(|&a| (a, m.mem[a as usize]))
        .collect())
}
