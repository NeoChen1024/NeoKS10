//! The stop conditions of the operator: one breakpoint, one watch
//! address, and a stop at an instruction count (docs/emulator.md,
//! "Debug stops"; docs/memory-word.md, "Watch registers").
//!
//! The guest cannot see them: a stop changes no guest state, and the
//! instruction count does not move while the processor is stopped. The
//! processors call the functions of [`Debug`] only if [`Debug::on`] is
//! true, so that a run without stops does no work for them.

use crate::memory::Memory;
use pdp10::W36;

/// The processor mode in which a breakpoint on the PC matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Any,
    Exec,
    User,
}

/// The breakpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Break {
    /// The PC (18 bits) of the next instruction, in a mode.
    Pc { pc: u32, mode: Mode },
    /// The physical address of the fetch of the next instruction.
    Phys(u32),
}

/// The watch address: a physical memory address and the kinds of
/// reference that match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    pub addr: u32,
    pub read: bool,
    pub write: bool,
}

/// Why the processor stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The breakpoint, before the instruction at `pc`.
    Break { pc: u32 },
    /// The watch address: a reference of the instruction at `pc`, or a
    /// device write that changed the word (`device`).
    Watch {
        addr: u32,
        write: bool,
        device: bool,
        pc: u32,
    },
    /// The instruction count reached the stop count.
    Count(u64),
}

impl std::fmt::Display for Hit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Hit::Break { pc } => write!(f, "breakpoint at PC {pc:06o}"),
            Hit::Watch {
                addr, device: true, ..
            } => write!(f, "watch: a device wrote {addr:o}"),
            Hit::Watch {
                addr, write, pc, ..
            } => {
                let kind = if write { "write" } else { "read" };
                write!(
                    f,
                    "watch: {kind} of {addr:o} by the instruction at PC {pc:06o}"
                )
            }
            Hit::Count(n) => write!(f, "stop at instruction {n}"),
        }
    }
}

/// An accumulator is not memory: a reference to the addresses 0 to 17
/// does not match (docs/emulator.md, "Debug stops").
const FIRST_MEMORY: u32 = 0o20;

/// The bus cycle of an I/O instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoCycle {
    pub address: u32,
    pub write: bool,
    pub byte: bool,
    /// C(AC), also for a read.
    pub word: W36,
}

#[derive(Clone, Debug, Default)]
pub struct Debug {
    pub brk: Option<Break>,
    pub watch: Option<Watch>,
    /// Stop before the instruction with this count (the count of the
    /// instructions done).
    pub stop_at: Option<u64>,
    /// The last stop, until the processor runs again.
    pub hit: Option<Hit>,
    /// The data references of the program since the last take, if the log
    /// is on ([`Debug::log_refs`]): the physical address, and true for a
    /// write.
    pub refs: Option<Vec<(u32, bool)>>,
    /// The writes of the processor itself to physical addresses (the
    /// process tables, the ITS page table), if [`Debug::log_phys`] turned
    /// the log on.
    pub phys: Option<Vec<u32>>,
    /// The last bus cycle of an I/O instruction, for a comparison.
    pub io: Option<IoCycle>,
    /// The word that it gave: the new C(AC).
    pub io_answer: Option<W36>,
    /// A stop condition is set, or the log is on.
    pub on: bool,
    /// The count of the last breakpoint stop: the instruction at that
    /// count runs when the processor continues.
    skip_at: Option<u64>,
    /// The watched word at the start of the instruction, and whether the
    /// processor wrote it since then.
    word: W36,
    cpu_wrote: bool,
    /// The PC of the instruction that runs.
    pc: u32,
}

impl Debug {
    fn update(&mut self) {
        self.on = self.brk.is_some()
            || self.watch.is_some()
            || self.stop_at.is_some()
            || self.refs.is_some();
    }

    pub fn set_break(&mut self, b: Option<Break>) {
        self.brk = b;
        self.skip_at = None;
        self.update();
    }

    pub fn set_watch(&mut self, w: Option<Watch>) {
        self.watch = w;
        self.update();
    }

    pub fn set_stop_at(&mut self, n: Option<u64>) {
        self.stop_at = n;
        self.update();
    }

    /// Log the data references of the program into [`Debug::refs`]. The
    /// caller takes them out after each instruction.
    pub fn log_refs(&mut self, on: bool) {
        self.refs = on.then(Vec::new);
        self.update();
    }

    /// Log the physical writes into [`Debug::phys`].
    pub fn log_phys(&mut self, on: bool) {
        self.phys = on.then(Vec::new);
    }

    /// The processor is at an instruction boundary: `count` instructions
    /// are done, the next one is at `pc` in user mode if `user`, and its
    /// fetch reads the physical address `fetch` (if the processor knows
    /// it before the fetch). `word` is the watched word. Returns the stop,
    /// if there is one; the instruction then does not run.
    pub fn boundary(
        &mut self,
        count: u64,
        pc: u32,
        user: bool,
        fetch: Option<u32>,
        word: W36,
    ) -> Option<Hit> {
        if self.stop_at.is_some_and(|n| count >= n) {
            self.set_stop_at(None);
            return self.stop(Hit::Count(count));
        }
        if self.skip_at != Some(count) {
            let matched = match self.brk {
                Some(Break::Pc { pc: b, mode }) => {
                    b == pc
                        && match mode {
                            Mode::Any => true,
                            Mode::Exec => !user,
                            Mode::User => user,
                        }
                }
                Some(Break::Phys(a)) => fetch == Some(a),
                None => false,
            };
            if matched {
                self.skip_at = Some(count);
                return self.stop(Hit::Break { pc });
            }
        }
        (self.word, self.cpu_wrote, self.pc) = (word, false, pc);
        None
    }

    fn stop(&mut self, h: Hit) -> Option<Hit> {
        self.hit = Some(h);
        Some(h)
    }

    /// A memory reference of the program (not the fetch, not a reference
    /// of the processor to the page tables or the interrupt vectors).
    pub fn data_ref(&mut self, addr: u32, write: bool) {
        if let Some(r) = &mut self.refs {
            r.push((addr, write));
        }
        let Some(w) = self.watch else { return };
        if addr != w.addr || addr < FIRST_MEMORY {
            return;
        }
        self.cpu_wrote |= write;
        if (write && w.write || !write && w.read) && self.hit.is_none() {
            self.hit = Some(Hit::Watch {
                addr,
                write,
                device: false,
                pc: self.pc,
            });
        }
    }

    /// The fetch of an instruction from `addr`, for a processor that
    /// knows the address only at the fetch. Returns the stop.
    pub fn fetch_ref(&mut self, count: u64, addr: u32, pc: u32) -> Option<Hit> {
        if self.brk == Some(Break::Phys(addr)) && self.skip_at != Some(count) {
            self.skip_at = Some(count);
            return self.stop(Hit::Break { pc });
        }
        None
    }

    /// The end of the instruction: the watched word is now `word`. A
    /// change that the processor did not write is a device write. Returns
    /// the stop of the instruction, if there is one.
    pub fn end(&mut self, word: W36) -> Option<Hit> {
        if let Some(w) = self.watch
            && w.write
            && word != self.word
            && !self.cpu_wrote
            && self.hit.is_none()
        {
            self.hit = Some(Hit::Watch {
                addr: w.addr,
                write: true,
                device: true,
                pc: self.pc,
            });
        }
        self.hit
    }

    /// The watched word, from the memory of a processor.
    pub fn watched(&self, mem: &Memory) -> W36 {
        self.watch
            .and_then(|w| mem.get(w.addr as usize))
            .unwrap_or(W36::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The breakpoint stops before the instruction once: the processor
    // then continues with it at the same count.
    #[test]
    fn a_breakpoint_stops_once_at_a_count() {
        let mut d = Debug::default();
        d.set_break(Some(Break::Pc {
            pc: 0o1000,
            mode: Mode::Exec,
        }));
        assert!(d.on);
        assert_eq!(
            d.boundary(5, 0o1000, true, None, W36::ZERO),
            None,
            "user mode"
        );
        let h = d.boundary(5, 0o1000, false, None, W36::ZERO);
        assert_eq!(h, Some(Hit::Break { pc: 0o1000 }));
        d.hit = None;
        assert_eq!(d.boundary(5, 0o1000, false, None, W36::ZERO), None);
        assert!(d.boundary(9, 0o1000, false, None, W36::ZERO).is_some());
        d.set_break(Some(Break::Phys(0o4000)));
        assert!(
            d.boundary(9, 0o1000, false, Some(0o4000), W36::ZERO)
                .is_some()
        );
    }

    // A watch matches the kinds of reference that it has, not an AC, and
    // a change of the word that the processor did not write.
    #[test]
    fn a_watch_matches_its_kinds_and_device_writes() {
        let mut d = Debug::default();
        d.set_watch(Some(Watch {
            addr: 0o200,
            read: false,
            write: true,
        }));
        d.boundary(0, 0o1000, false, None, W36::wrap(1));
        d.data_ref(0o200, false);
        assert_eq!(d.end(W36::wrap(1)), None, "a read");
        d.boundary(1, 0o1001, false, None, W36::wrap(1));
        d.data_ref(0o200, true);
        assert_eq!(
            d.end(W36::wrap(2)),
            Some(Hit::Watch {
                addr: 0o200,
                write: true,
                device: false,
                pc: 0o1001
            })
        );
        d.hit = None;
        d.boundary(2, 0o1002, false, None, W36::wrap(2));
        assert_eq!(
            d.end(W36::wrap(3)),
            Some(Hit::Watch {
                addr: 0o200,
                write: true,
                device: true,
                pc: 0o1002
            })
        );
        d.hit = None;
        d.set_watch(Some(Watch {
            addr: 0o17,
            read: true,
            write: true,
        }));
        d.boundary(3, 0o1003, false, None, W36::ZERO);
        d.data_ref(0o17, true);
        assert_eq!(d.end(W36::ZERO), None, "an AC");
    }

    #[test]
    fn the_log_has_each_reference_in_order() {
        let mut d = Debug::default();
        d.data_ref(0o200, false);
        d.log_refs(true);
        assert!(d.on);
        assert_eq!(d.boundary(0, 0o1000, false, None, W36::ZERO), None);
        d.data_ref(0o200, false);
        d.data_ref(0o17, true);
        assert_eq!(d.end(W36::ZERO), None);
        assert_eq!(d.refs, Some(vec![(0o200, false), (0o17, true)]));
        d.log_refs(false);
        assert!(!d.on);
    }

    #[test]
    fn the_stop_count_stops_once() {
        let mut d = Debug::default();
        d.set_stop_at(Some(10));
        assert_eq!(d.boundary(9, 0, false, None, W36::ZERO), None);
        assert_eq!(
            d.boundary(10, 0, false, None, W36::ZERO),
            Some(Hit::Count(10))
        );
        assert!(!d.on);
    }
}
