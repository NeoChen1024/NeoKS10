//! The core and `ks10-core-soft` on one program, with the devices and the 8080
//! of `ks10-core-soft`. The core runs up to the next event of a device, and
//! `ks10-core-soft` then follows each record. An event, and an instruction that
//! the logic does not have, are steps of `ks10-core-soft` alone. The core gets
//! their result.

use std::collections::BTreeMap;

use ks10_core_soft::Machine;
use ks10_machine::memory::Stored;
use pdp10::W36;

use crate::bench::{Bench, Cause, Run, State};
use crate::follow;

/// The most instructions of one run of the core.
const MOST: u64 = 1000;

pub struct Pair {
    pub m: Machine,
    pub b: Bench,
    out: Run,
    /// The instructions and the events in the logic, and their clocks.
    pub logic: u64,
    pub clocks: u64,
    /// The interrupts and the traps in the logic.
    pub events: u64,
    /// The steps that the PS did, but not in the idle loop.
    pub on_the_ps: u64,
    /// The steps that the PS did because the logic stopped, for each operation
    /// code. The key 1000 is an interrupt or a page fail.
    pub stops: BTreeMap<u64, u64>,
}

impl Pair {
    /// Start the core with the state and the memory of `m`.
    pub fn new(tb: &str, mut m: Machine) -> Result<Pair, String> {
        m.debug.log_refs(true);
        m.debug.log_phys(true);
        m.mem.log_device_writes(true);
        m.pager.clear_all();
        let mut b = Bench::new(tb, 1)?;
        for a in 0..m.mem.len() {
            if m.mem[a] != W36::ZERO {
                b.memory(a as u32, m.mem[a])?;
            }
        }
        Ok(Pair {
            m,
            b,
            out: Run::default(),
            logic: 0,
            clocks: 0,
            events: 0,
            on_the_ps: 0,
            stops: BTreeMap::new(),
        })
    }

    /// Go on, but not past the instruction count `limit`. Returns false if
    /// `ks10-core-soft` is at the PC `stop`: the core did more instructions.
    pub fn advance(&mut self, limit: u64, stop: Option<u64>) -> Result<bool, String> {
        let Pair { m, b, out, .. } = self;
        if m.idle() {
            self.give(|m| follow::idle(m, limit))?;
            return Ok(true);
        }
        let n = follow::most(m).min(limit.saturating_sub(m.count)).min(MOST);
        let mut core = State::of(m);
        if n == 0 {
            *out = Run::default();
        } else {
            b.load(&core)?;
            let cause = b.go(n, (0, 0), 1_000_000, out)?;
            let bus = m.io.requests();
            for r in &out.records {
                if stop == Some(m.pc.get()) {
                    return Ok(false);
                }
                follow::follow(m, r, bus).map_err(|e| format!("{e:?}"))?;
                self.events += u64::from(r.event);
            }
            self.logic += out.records.len() as u64;
            self.clocks += out.clocks;
            core = b.state()?;
            let here = State::of(m);
            if cause == Cause::Request {
                follow::inside(m, out)?;
            }
            if cause != Cause::Time && out.divided.is_none() && core != here {
                return Err(format!("the core, here: {}", core.differences(&here)));
            }
            match cause {
                Cause::Request => return Ok(true),
                Cause::Instruction => {}
                Cause::Time => return Err(format!("no stop at {}", m.pc)),
            }
            let event = follow::event(m, bus).is_some();
            let op = follow::instruction(m).field(0, 8);
            let key = if event || crate::in_logic(op) {
                0o1000
            } else {
                op
            };
            *self.stops.entry(key).or_default() += 1;
        }
        self.on_the_ps += 1;
        let Pair { m, b, out, .. } = self;
        let changed = follow::hand_over(m, b, &core, out).map_err(|e| format!("{e:?}"))?;
        self.give(|_| Ok(changed))?;
        Ok(true)
    }

    /// Give the core the words that a step of `ks10-core-soft` changed.
    fn give(
        &mut self,
        step: impl FnOnce(&mut Machine) -> Result<Vec<(u32, W36)>, String>,
    ) -> Result<(), String> {
        for (a, _) in step(&mut self.m)? {
            self.b.copy(&self.m, a)?;
        }
        self.b.sweep()
    }
}

/// Compare the memory of the core with that of `ks10-core-soft`, with the check
/// bits.
pub fn same_memory(m: &Machine, core: &[Stored]) -> Result<(), String> {
    match core
        .iter()
        .enumerate()
        .find(|(a, w)| m.mem.stored(*a) != **w)
    {
        Some((a, _)) => Err(format!("the word at {a:o} differs at the end")),
        None => Ok(()),
    }
}
