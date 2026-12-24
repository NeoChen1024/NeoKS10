//! A trace of the main memory cycles of the ITS boot on the model
//! (docs/mem-path-experiment.md, Part A).
//!
//! Usage: `mem_trace DISK COPY TRACE`. The program copies the disk image
//! DISK of the ITS build to COPY, boots ITS from it with the answers of
//! `tests/its_boot.rs` (a login and `:listf sys;`), and writes the trace
//! to TRACE: one entry of 8 bytes, least significant byte first, for each
//! entry of `Machine::trace` (`ks10_core_uop::machine::trace_entry`).
//!
//! The trace has the cycles on the bus: an AC reference is not in it. The
//! model has no cache of the KS10 (archive/ucode-core/docs/pl-core.md, decision 29), so each
//! other read is in it. The passes of the idle loop that
//! `Machine::step_idle` does at once are not in it.

use std::io::Write;
use std::path::Path;

use ks10_core_uop::alu::W40;
use ks10_core_uop::machine::Machine;
use ks10_machine::boot;
use ks10_machine::console::Script;

/// The longest run, in instructions.
const LIMIT: u64 = 1_000_000_000;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, disk, copy, out] = args.as_slice() else {
        return Err("usage: mem_trace DISK COPY TRACE".into());
    };
    std::fs::copy(disk, copy).map_err(|e| format!("{disk} to {copy}: {e}"))?;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(copy)
        .map_err(|e| format!("{copy}: {e}"))?;
    let mut w = std::io::BufWriter::new(
        std::fs::File::create(Path::new(out)).map_err(|e| format!("{out}: {e}"))?,
    );
    let mut m = Machine::its(W40::ZERO);
    m.io.disk.attach(0, f, false);
    boot::boot_disk(&mut m, 0).map_err(|e| format!("BT: {e:?}"))?;
    m.trace = Some(Vec::new());
    m.memory.log_device_writes(true);

    let mut script = Script::default();
    script.answer("DSKDMP", "its\r");
    script.answer("\r", "\x1bg");
    script.answer("DELRNM", "\x1a");
    script.answer("Fair", ":login neoks\r");
    script.answer("LOGIN  NEOKS", ":listf sys;\r");
    let mut seen = 0;
    let mut entries = 0u64;
    let mut skipped = 0u64;
    let mut last = u64::MAX;
    let mut marks = Vec::new();
    loop {
        if m.instructions >= LIMIT {
            return Err(format!("no listing after {LIMIT} instructions"));
        }
        if m.instructions != last {
            last = m.instructions;
            script.tick(m.instructions, &mut m.cty);
            if m.cty.output.len() > seen {
                seen = m.cty.output.len();
                let text = String::from_utf8_lossy(&m.cty.output).into_owned();
                for t in ["IN OPERATION", "FREE BLOCKS"] {
                    if text.contains(t) && !marks.iter().any(|&(x, _)| x == t) {
                        marks.push((t, m.instructions));
                    }
                }
                if text.contains("FREE BLOCKS") {
                    break;
                }
            }
        }
        let limit = script.due(&m.cty).unwrap_or(u64::MAX);
        skipped += m.step_idle(limit).map_err(|e| e.to_string())?;
        if let Some(t) = &mut m.trace
            && t.len() >= 1 << 20
        {
            entries += t.len() as u64;
            for e in t.drain(..) {
                w.write_all(&e.to_le_bytes()).map_err(|e| e.to_string())?;
            }
        }
    }
    if let Some(t) = m.trace.take() {
        entries += t.len() as u64;
        for e in t {
            w.write_all(&e.to_le_bytes()).map_err(|e| e.to_string())?;
        }
    }
    w.flush().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(copy);
    println!(
        "{} instructions ({skipped} as idle passes at once), {} microcycles, {entries} entries",
        m.instructions, m.cycles
    );
    for (t, n) in marks {
        println!("{t:?} after {n} instructions");
    }
    Ok(())
}
