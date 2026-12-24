//! The stop service of the PS (docs/pl-core.md, decision 56): the
//! functions of "Run loop" at the stops of the core that wait for the PS,
//! with the devices of the PS. `cases` and `lockstep` use it, and so does
//! `FakeKs10` through the same registers.
//!
//! The devices of the PS are its own (`PsBus` and a `Console` of
//! `ks10_machine`), and they are the authority, as in `neoks10 --cpu pl`:
//! a session compares their effects with the record of the model, which
//! runs beside them with its own devices.
//!
//! - An I/O stop (decisions 34 and 44): `bus::read` or `bus::write` at
//!   STOP_TIME; then BUS_REQ, DEADLINE and CTY_WATCH if they changed;
//!   then IO_REPLY_LO and IO_REPLY_HI.
//! - A DOORBELL stop (decision 46): `Console::doorbell` at STOP_TIME; the
//!   new DEADLINE; DEV_REPLY with INT10 0.
//! - A DEADLINE or CTY stop (decision 45): `Console::run` with STOP_TIME
//!   and INSTRUCTIONS − 1, `Io::poll`, and `Io::run_events` if events are
//!   pending; the device writes through GUEST; BUS_REQ, DEADLINE and
//!   CTY_WATCH if they changed; DEV_REPLY with INT10 = the result of
//!   `Console::run`.
//!
//! The memory of the PS devices is a copy until step R3 ("Verification",
//! "The lockstep mode"): before `Console::run` the PS reads words 32, 33
//! and 35 from GUEST, and while host input waits it reads word 32 before
//! each `Console::deadline`. A device that needs another word of memory
//! (DMA of the disk or the tape) ends the session as NOT RUN.

use ks10_machine::console::{CTYIN, CTYOT, Console, KLKOT};
use ks10_machine::unibus::Event;
use pdp10::W36;
use plio::Regs;
use plio::regmap::ks10 as rm;

use crate::core::{PlCore, StopRecord};
use crate::psbus::{PsBus, Reply, Request};

/// ENABLE of CTY_WATCH with the address of word 32 (decision 47).
pub const WATCH_CTYIN: u32 = 1 << 31 | CTYIN;

/// Why a stop could not be served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The core differs from what the PS can serve.
    Differ(String),
    /// The PS has no model of the function (a DMA device).
    NotRun(String),
}

/// An I/O stop that the PS served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoServed {
    pub request: Request,
    pub reply: Reply,
    pub stop_time: u64,
    /// BUS_REQ after the answer (`Io::requests` of the PS).
    pub bus_req: u8,
}

/// A device stop that the PS served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevServed {
    pub cause: u32,
    pub stop_time: u64,
    pub instructions: u64,
    /// DEV_REPLY.INT10.
    pub int10: bool,
    /// The device writes, in order: address and word.
    pub writes: Vec<(u32, W36)>,
    /// BUS_REQ after the devices.
    pub bus_req: u8,
}

/// The devices of the PS, and the values of BUS_REQ, DEADLINE and
/// CTY_WATCH that the core has.
pub struct Ps {
    pub bus: PsBus,
    /// The CTY service of the 8080.
    pub cty: Console,
    pub core_bus_req: u8,
    pub core_deadline: u64,
    pub core_watch: u32,
}

impl Ps {
    /// The PS at the power on of the core, with `words` words of memory.
    /// The core has the values of its configuration: BUS_REQ 0, DEADLINE
    /// all ones, CTY_WATCH 0.
    pub fn new(words: usize) -> Self {
        let mut bus = PsBus::new(words);
        bus.memory.log_device_writes(true);
        Ps {
            bus,
            cty: Console::default(),
            core_bus_req: 0,
            core_deadline: u64::MAX,
            core_watch: 0,
        }
    }

    /// The deadline and the watch of the devices of the PS (decisions 42
    /// and 47): the minimum of `Console::deadline` and `Io::deadline`,
    /// and the watch of word 32 while host input waits. Word 32 comes from
    /// GUEST while host input waits; else `Console::deadline` does not
    /// read it.
    pub fn deadline<R: Regs>(&mut self, core: &mut PlCore<R>) -> (u64, u32) {
        let (ctyin, watch) = if self.cty.input.is_empty() {
            (W36::ZERO, 0)
        } else {
            (core.examine(CTYIN as usize), WATCH_CTYIN)
        };
        (self.cty.deadline(ctyin).min(self.bus.io.deadline()), watch)
    }

    /// Write BUS_REQ, DEADLINE and CTY_WATCH of the devices of the PS, each
    /// only if the core has another value.
    pub fn update<R: Regs>(&mut self, core: &mut PlCore<R>) {
        let r = self.bus.io.requests();
        if r != self.core_bus_req {
            core.set_bus_req(r);
            self.core_bus_req = r;
        }
        let (d, w) = self.deadline(core);
        if d != self.core_deadline {
            core.set_deadline(d);
            self.core_deadline = d;
        }
        if w != self.core_watch {
            core.set_cty_watch(w);
            self.core_watch = w;
        }
    }

    /// CTRL.MASTER_RESET while the core is stopped and does not wait, and
    /// the bus RESET of the devices of the PS (`Machine::ctrl_master_reset`
    /// does the same to the devices of the model). The core clears
    /// BUS_REQ; the PS then writes its values (decision 48).
    pub fn master_reset<R: Regs>(&mut self, core: &mut PlCore<R>) {
        core.master_reset();
        self.bus.master_reset();
        self.core_bus_req = 0;
        self.update(core);
    }

    /// Host input for the CTY: the text goes into the console of the PS,
    /// and the PS writes DEADLINE and CTY_WATCH.
    pub fn input<R: Regs>(&mut self, core: &mut PlCore<R>, text: &[u8]) {
        self.cty.input.extend(text);
        self.update(core);
    }

    /// The I/O stop of the record `rec`: the answer of the devices of the
    /// PS at STOP_TIME, the device side, then IO_REPLY. A cycle that the
    /// devices do not cover (`bus::Unmodelled`) gets no answer: the model
    /// stops on the same cycle.
    pub fn serve_io<R: Regs>(
        &mut self,
        core: &mut PlCore<R>,
        rec: &StopRecord,
    ) -> Result<IoServed, Problem> {
        let request = rec
            .request
            .ok_or_else(|| Problem::Differ("an I/O stop without STATUS.IO_WAIT".to_string()))?;
        let reply = self.bus.answer(&request, rec.stop_time).unwrap_or(Reply {
            word: W36::ZERO,
            latch: false,
            answered: false,
        });
        self.update(core);
        core.reply(reply.word, reply.latch);
        Ok(IoServed {
            request,
            reply,
            stop_time: rec.stop_time,
            bus_req: self.core_bus_req,
        })
    }

    /// The device stop of the record `rec` (decisions 45 and 46), then
    /// DEV_REPLY.
    pub fn serve_device<R: Regs>(
        &mut self,
        core: &mut PlCore<R>,
        rec: &StopRecord,
    ) -> Result<DevServed, Problem> {
        use rm::status::cause;
        let now = rec.stop_time;
        let mut int10 = false;
        let mut writes = Vec::new();
        match rec.status.cause {
            cause::DOORBELL => self.cty.doorbell(now),
            cause::DEADLINE | cause::CTY => {
                for a in [CTYIN, CTYOT, KLKOT] {
                    let w = core.examine(a as usize);
                    self.bus.memory.set(a as usize, w);
                }
                int10 = self
                    .cty
                    .run(now, rec.instructions.wrapping_sub(1), &mut self.bus.memory);
                self.bus.io.poll(now);
                if !self.bus.io.events.is_empty() {
                    let dma = self.bus.io.events.iter().any(|(t, e)| {
                        *t <= now
                            && matches!(e, Event::Disk(..) | Event::Tape(_) | Event::Rewind(..))
                    });
                    if dma {
                        return Err(Problem::NotRun(format!(
                            "a disk or tape event at {now} ns: the memory of the PS devices is a copy until step R3"
                        )));
                    }
                    self.bus.io.run_events(&mut self.bus.memory, now);
                }
                for a in self.bus.memory.take_device_log() {
                    let w = self.bus.memory.get(a as usize).unwrap_or(W36::ZERO);
                    core.deposit(a as usize, w);
                    writes.push((a, w));
                }
            }
            c => {
                return Err(Problem::Differ(format!(
                    "STATUS.DEV_WAIT with CAUSE {c}, not a device stop"
                )));
            }
        }
        self.update(core);
        core.dev_reply(int10);
        Ok(DevServed {
            cause: rec.status.cause,
            stop_time: now,
            instructions: rec.instructions,
            int10,
            writes,
            bus_req: self.core_bus_req,
        })
    }
}
