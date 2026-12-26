//! What the operator sees of the processor: the stops, the memory, the microcode.

use std::path::Path;

use ks10_machine::debug::{Break, Mode, Watch};
use serde_json::{Value, json};

use super::{Engine, Reply};
use crate::cmd::Space;

/// The source of the control RAM of a new model.
pub(super) const BUILT_IN: &str = "the ITS microcode built into the program";

/// The note of a boot or a load of the control RAM.
pub(super) fn microcode_note(its: Option<bool>) -> &'static str {
    match its {
        Some(false) => ", not the ITS microcode",
        _ => "",
    }
}

pub(super) fn break_text(b: Break) -> String {
    match b {
        Break::Phys(a) => format!("the fetch from {a:o}"),
        Break::Pc { pc, mode } => {
            let m = match mode {
                Mode::Any => "",
                Mode::Exec => "exec:",
                Mode::User => "user:",
            };
            format!("PC {m}{pc:06o}")
        }
    }
}

pub(super) fn watch_text(w: Watch) -> String {
    let kind = match (w.read, w.write) {
        (true, true) => "reads and writes",
        (true, false) => "reads",
        _ => "writes",
    };
    format!("{kind} of {:o}", w.addr)
}

impl Engine {
    /// Continue after a stop of the operator; with `steps`, stop again
    /// after that number of instructions.
    pub(super) fn debug_resume(&mut self, steps: Option<u64>) -> Reply {
        let count = self.m.count();
        let d = self.m.debug();
        d.hit = None;
        if let Some(n) = steps {
            d.set_stop_at(Some(count.saturating_add(n)));
        }
        self.start_running();
        Reply::ok(format!("running from PC {}", self.m.pc()), Value::Null)
    }

    pub(super) fn stop_at(&mut self, n: u64) -> Result<String, String> {
        let count = self.m.count();
        if n <= count {
            return Err(format!(
                "cpu stop-at: {count} instructions are done already"
            ));
        }
        self.m.debug().set_stop_at(Some(n));
        Ok(format!("stop before instruction {n}"))
    }

    pub(super) fn break_set(&mut self, space: Space, addr: u32) -> Result<String, String> {
        let b = match space {
            Space::Phys => Break::Phys(addr),
            Space::Exec | Space::User if addr > 0o777777 => {
                return Err(format!("break set: {addr:o} is not an 18-bit PC"));
            }
            Space::Exec => Break::Pc {
                pc: addr,
                mode: Mode::Exec,
            },
            Space::User => Break::Pc {
                pc: addr,
                mode: Mode::User,
            },
        };
        self.m.debug().set_break(Some(b));
        Ok(format!("breakpoint: {}", break_text(b)))
    }

    pub(super) fn watch_set(
        &mut self,
        space: Space,
        addr: u32,
        read: bool,
        write: bool,
    ) -> Result<String, String> {
        if space != Space::Phys {
            return Err("watch set: give a physical address".into());
        }
        if addr < 0o20 {
            return Err("watch set: an AC is not memory (docs/memory-word.md)".into());
        }
        self.m.debug().set_watch(Some(Watch { addr, read, write }));
        Ok(format!(
            "watch: {}",
            watch_text(Watch { addr, read, write })
        ))
    }

    /// The physical address of `a` in `space`; `None` if the page table
    /// gives no access.
    pub(super) fn physical(&self, space: Space, a: u32) -> Result<Option<u32>, String> {
        match space {
            Space::Phys => Ok(Some(a)),
            Space::Exec | Space::User => self.m.peek(a, space == Space::User),
        }
    }

    pub(super) fn cpu_show(&self) -> Reply {
        let state = if self.running {
            "running".to_string()
        } else {
            format!(
                "stopped ({})",
                self.stopped.as_deref().unwrap_or("not started")
            )
        };
        let (more, fields) = self.m.show();
        let d = self.m.debug_ref();
        let stops = [
            d.brk.map(|b| format!("breakpoint {}", break_text(b))),
            d.watch.map(|w| format!("watch {}", watch_text(w))),
            d.stop_at.map(|n| format!("stop at instruction {n}")),
        ];
        let stops: Vec<String> = stops.into_iter().flatten().collect();
        let stops = if stops.is_empty() {
            "none".to_string()
        } else {
            stops.join(", ")
        };
        let text = format!(
            "PC {}  {state}  processor {}\ninstructions {} ({} idle passes at once)  {more}\nstops: {stops}",
            self.m.pc(),
            self.m.kind().name(),
            self.m.count(),
            self.skipped,
        );
        let mut result = json!({
            "pc": format!("{:06o}", self.m.pc().get()),
            "cpu": self.m.kind().name(),
            "running": self.running,
            "stopped": self.stopped,
            "instructions": self.m.count(),
            "idle_skipped": self.skipped,
            "stops": stops,
        });
        for (k, v) in fields {
            result[k] = v;
        }
        Reply::ok(text, result)
    }

    pub(super) fn examine(&self, space: Space, a: u32, b: u32) -> Reply {
        let mut text = String::new();
        let mut words = Vec::new();
        for v in a..=b {
            let p = match self.physical(space, v) {
                Ok(p) => p,
                Err(e) => return Reply::err(e),
            };
            let (shown, w) = match p {
                // A virtual address below 20 is an AC.
                Some(_) if space != Space::Phys && v < 0o20 => {
                    ("ac".into(), Some(self.m.ac(v as usize)))
                }
                Some(p) => (format!("{p:o}"), self.m.phys_read(p)),
                None => ("-".into(), None),
            };
            let mut wt = w.map_or("no access".to_string(), |w| w.halves_text());
            // A word whose check bits are not those of its data.
            let code = p
                .filter(|&p| w.is_some() && (p as usize) < self.m.memory().len())
                .map(|p| self.m.memory().stored(p as usize).code())
                .filter(|&c| c != 0 && !(space != Space::Phys && v < 0o20));
            if let Some(c) = code {
                wt += &format!("  correction code {c:03o}");
            }
            if space == Space::Phys {
                text += &format!("{v:06o}/ {wt}\n");
            } else {
                text += &format!("{v:06o} ({shown})/ {wt}\n");
            }
            let mut j = json!({
                "addr": format!("{v:o}"),
                "phys": shown,
                "word": w.map(|w| format!("{:012o}", w.get())),
            });
            if let Some(c) = code {
                j["code"] = json!(format!("{c:03o}"));
            }
            words.push(j);
        }
        Reply::ok(text, json!({"words": words}))
    }

    /// `microcode show`: where the control RAM came from, the SHA-256 of
    /// its RAM file (8-byte little-endian words, as the test of the ITS
    /// microcode computes it), and whether it is the ITS microcode.
    pub(super) fn microcode_show(&self) -> Reply {
        let Some(cram) = self.m.control_ram() else {
            return Reply::err("the software processor has no control RAM");
        };
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for w in ks10_core_uop::cram::ram_file_of(cram) {
            h.update(w.get().to_le_bytes());
        }
        let sha: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let its = self.m.its_microcode() == Some(true);
        Reply::ok(
            format!(
                "control RAM from {}\nSHA-256 of its RAM file: {sha}\nthe ITS microcode: {}\n",
                self.microcode,
                if its {
                    "yes"
                } else {
                    "no (no checkpoints, no idle passes at once)"
                }
            ),
            json!({"source": self.microcode, "sha256": sha, "its": its}),
        )
    }

    /// `microcode verify FILE`: the words of the control RAM that differ
    /// from those of the file (8080 VD and VT compare with a disk or a
    /// tape; this command compares with a file of the host).
    pub(super) fn microcode_verify(&self, path: &Path) -> Reply {
        let Some(cram) = self.m.control_ram() else {
            return Reply::err("the software processor has no control RAM");
        };
        let result = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| ks10_core_uop::cram::cram_from_file(&b));
        let want = match result {
            Ok((c, _)) => c,
            Err(e) => return Reply::err(format!("{}: {e}", path.display())),
        };
        let differ: Vec<usize> = (0..cram.len()).filter(|&a| cram[a] != want[a]).collect();
        let mut text = format!(
            "{} of {} words differ from {}\n",
            differ.len(),
            cram.len(),
            path.display()
        );
        for a in differ.iter().take(8) {
            text += &format!(
                "  {a:04o}: {:036o}, the file has {:036o}\n",
                cram[*a].bits(),
                want[*a].bits()
            );
        }
        Reply {
            ok: differ.is_empty(),
            text,
            result: json!({"differ": differ}),
        }
    }
}
