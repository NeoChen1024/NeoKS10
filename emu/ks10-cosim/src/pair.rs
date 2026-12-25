//! The core and `ks10-core-soft` on one program, with the devices and the 8080
//! of `ks10-core-soft`. The core runs up to the next event of a device, and
//! `ks10-core-soft` then follows each record. An event, and an instruction that
//! the logic does not have, are steps of `ks10-core-soft` alone. The core gets
//! their result.

use std::collections::BTreeMap;

use ks10_core_soft::Machine;
use ks10_machine::memory::Stored;
use pdp10::W36;

use crate::bench::{Bench, Cause, Run};
use crate::follow;
use ks10_core_pl::state::State;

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
        let clears = m.pager.clears;
        if m.idle() {
            let changed = follow::idle(m, limit)?;
            self.give(&changed, clears)?;
            return Ok(true);
        }
        let n = follow::most(m).min(limit.saturating_sub(m.count)).min(MOST);
        let mut core = State::of(m);
        if n == 0 {
            *out = Run::default();
        } else {
            b.load(&core)?;
            let way = follow::Way {
                n,
                wait: (0, 0),
                clocks: 1_000_000,
                stop,
            };
            let mut bus = m.io.requests();
            let cause = follow::run(m, b, &way, &mut bus, out, |r| {
                self.logic += 1;
                self.events += u64::from(r.event);
            });
            let Some(cause) = cause.map_err(|e| format!("{e:?}"))? else {
                return Ok(false);
            };
            self.clocks += out.clocks;
            core = b.state()?;
            if let Some(changed) = out.failed.take() {
                self.on_the_ps += 1;
                self.give(&changed, clears)?;
                return Ok(true);
            }
            let here = State::of(m);
            if cause == Cause::Limit {
                follow::inside(m, out)?;
            }
            if cause != Cause::Time && out.divided.is_none() && core != here {
                return Err(format!("the core, here: {}", core.differences(&here)));
            }
            match cause {
                Cause::Limit => return Ok(true),
                Cause::Instruction => {}
                _ => return Err(format!("no stop at {}: {cause:?}", m.pc)),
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
        let clears = m.pager.clears;
        let changed = follow::hand_over(m, b, &core, out).map_err(|e| format!("{e:?}"))?;
        self.give(&changed, clears)?;
        Ok(true)
    }

    /// Give the core what a step of `ks10-core-soft` changed: the words, and an
    /// empty page table if the step cleared it. `clears` is the number of clears
    /// before the step.
    fn give(&mut self, changed: &[(u32, W36)], clears: u64) -> Result<(), String> {
        for (a, _) in changed {
            self.b.copy(&self.m, *a)?;
        }
        if self.m.pager.clears != clears {
            self.m.pager.clear_all();
            self.b.sweep()?;
        }
        Ok(())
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
