//! A session of `ks10-pl cases` (docs/pl-core.md, step R1c): from one power
//! on of the core, the power-up and the single-instruction cases of
//! `ks10_core_uop::cases`, in sequence, on the core and on the model. The
//! model starts at the same power on, in device time, and gets each
//! console action at the same microcycle boundary (decision 21). Both
//! count the same device time (decision 36 of docs/pl-core.md): the model
//! with `Increment::default()`, the core with the increments of its
//! registers after the configuration (decision 62). So the 1 ms ticks of
//! the time base come at the same microcycle on both. After the power on,
//! the session reads TICK_MODE, the increments and the counters of the core
//! back: DEVICE, and the time base of the model (decision 68).
//!
//! - Pass `step` compares each field after each microcycle (CTRL.STEP).
//! - Pass `fast` runs each case at full speed (CTRL.RUN) to the halt rule,
//!   then compares the cause, the counts, the signature, the state, the
//!   four counters of the time base and memory. If the signature differs,
//!   the trace gives the first microcycle that differs.
//!
//! The stops of the core that wait for the PS (the I/O cycles of step R2d
//! and the device stops of step R2e) get the stop service of the PS
//! ([`crate::service`]), with the devices of the PS. At each such stop the
//! model steps to the microcycle of the stop ([`Pair::serve`]). The stop
//! must be one that the PS predicts from the record of the model, and its
//! request, STOP_TIME, INSTRUCTIONS and SIGNATURE must be those of the
//! model; the effects of the PS must be those of the record. Each
//! microcycle of the model in which the core does not wait must have no
//! I/O cycle and no device effect, and the PS must predict no device stop
//! there (docs/pl-core.md, decisions 54 and 56).
//!
//! After the cases, each pass runs the program cases of
//! `cases::programs` (paging and nonexistent memory, step R2c of
//! docs/pl-core.md; the I/O programs, step R2d) and of
//! `cases::device_programs` (step R2e). Before each program and after the
//! last one, both sides get the master reset of decision 37
//! (CTRL.MASTER_RESET and `Machine::ctrl_master_reset`), all ones in word
//! 0, and the run of the microcode to the halt loop, as `console_reset` of
//! the model does. The doorbell case runs after such a master reset too.
//! The model has the main memory of the core: MEM_WORDS words.
//!
//! A difference or a NOT RUN ends the sequence: the state of the core no
//! longer follows the model. The text output is the same on the board and
//! on the Verilator model of the same design. The value of BUILD and the
//! times go to the second writer: BUILD differs between the bitstream and
//! the Verilator model (`Options::build` checks it).

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write;

use ks10_core_uop::alu::{self, W40};
use ks10_core_uop::cases::{self, CODE, Case, E, FILLS, Program};
use ks10_core_uop::cram::ram_mask;
use ks10_core_uop::machine::{Increment, Machine};
use ks10_core_uop::sig;
use ks10_core_uop::ucycle::{Stepper, UCycle};
use pdp10::{Half, W36};
use plio::Regs;
use plio::regmap::ks10 as rm;

use crate::core::{Counters, PlCore, time_text};
use crate::lockstep::{compare, device_effect, record_text};
use crate::psbus::{Reply, Request};
use crate::regs::{Status, cause_name};
use crate::service::{Problem, Ps};

/// The microcycles of a case to the halt loop, at most.
pub const CASE_LIMIT: u32 = 20_000;
/// The microcycles until HALT LOOP falls after CONTINUE, at most.
pub const START_LIMIT: u32 = 50;
/// The microcycles of the power-up, at most.
pub const POWER_UP_LIMIT: u32 = 100_000;
/// The microcycles of a program case to the halt loop, at most.
pub const PROGRAM_LIMIT: u32 = 400_000;
/// The microcycles that the history of the model keeps (the trace depth).
pub const HISTORY: usize = 1024;

/// The model of a session: the microcode `cram` (the ITS microcode if
/// `None`), the fill, the increment of the core after the configuration
/// (`Increment::default()`, decision 62), and the main memory of the core
/// (MEM_WORDS of spec/regmap.toml).
pub fn new_model(fill: W40, cram: Option<&[u128]>) -> Machine {
    let mut m = match cram {
        None => Machine::its(fill),
        Some(c) => Machine::with_microcode(
            c.iter()
                .map(|&b| ks10_core_uop::cram::Microword::from_bits(b))
                .collect(),
            fill,
        ),
    };
    m.set_ucycle_ns(Increment::default());
    m.set_memory_words(rm::MEM_WORDS.reset as usize);
    m
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Step,
    Fast,
}

impl Pass {
    pub fn name(self) -> &'static str {
        match self {
            Pass::Step => "step",
            Pass::Fast => "fast",
        }
    }
}

/// The options of a session.
#[derive(Clone, Debug)]
pub struct Options {
    pub passes: Vec<Pass>,
    pub quick: bool,
    pub only: Option<String>,
    pub first: usize,
    pub count: Option<usize>,
    pub load_cram: bool,
    pub mem_wait: u32,
    /// The NOT RUN case (`cases::not_run_cases`) at the end of the cases:
    /// the session must not pass (the check that NOT RUN fails).
    pub not_run_case: bool,
    /// The expected value of the register BUILD: the session refuses a
    /// core with another value.
    pub build: Option<u32>,
    /// Run the program cases after the cases of each pass.
    pub programs: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            passes: vec![Pass::Step, Pass::Fast],
            quick: false,
            only: None,
            first: 0,
            count: None,
            load_cram: false,
            mem_wait: 0,
            not_run_case: false,
            build: None,
            programs: true,
        }
    }
}

/// The result of a session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub equal: usize,
    pub differ: usize,
    pub not_run: usize,
    /// The first line of the first difference or NOT RUN.
    pub first_problem: Option<String>,
}

impl Outcome {
    /// Everything equal and nothing NOT RUN (a skip is not a pass).
    pub fn passed(&self) -> bool {
        self.differ == 0 && self.not_run == 0
    }
}

/// How a step of a session ends.
pub(crate) enum End {
    Differ(String),
    NotRun(String),
}

impl From<Problem> for End {
    fn from(p: Problem) -> Self {
        match p {
            Problem::Differ(t) => End::Differ(t),
            Problem::NotRun(t) => End::NotRun(t),
        }
    }
}

pub(crate) type Step<T> = Result<T, End>;

/// The state of the model before a microcycle: the device time t0, the
/// APR flags, the instruction count, the signature and HALT LOOP.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Before {
    pub t0: u64,
    pub flags: u8,
    pub count: u64,
    pub chain: u32,
    pub halt: bool,
}

/// The microcycle of the model in which the core waits for the PS: its
/// record, the I/O cycles of the record that the core has not stopped for
/// yet, its device writes, and whether its device stop came.
struct Open {
    u: UCycle,
    b: Before,
    ios: VecDeque<IoEvent>,
    writes: Vec<(u32, W36)>,
    dev_done: bool,
}

/// The stops that waited for the PS, by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stops {
    pub io: u64,
    pub doorbell: u64,
    pub deadline: u64,
    pub cty: u64,
}

impl Stops {
    pub fn text(&self) -> String {
        format!(
            "stops for the PS: I/O {}, DOORBELL {}, DEADLINE {}, CTY {}",
            self.io, self.doorbell, self.deadline, self.cty
        )
    }
}

/// The end conditions of a program that the model shows at a microcycle
/// (the lockstep mode): the pass count, the PC of an end, and the stall
/// limit.
#[derive(Clone, Debug, Default)]
pub(crate) struct EndRule {
    /// PASCNT: the address and the iterations.
    pub pascnt: Option<(usize, u64)>,
    /// The 2901 register of the PC and the PC of the end.
    pub end_pc: Option<(usize, u64)>,
    /// The most microcycles without an instruction (0: no limit).
    pub stall: u64,
    /// The microcycle of the last instruction.
    pub last_instruction: u64,
    /// The microcycle at which an end condition held first.
    pub ended: Option<u64>,
    /// The microcycle at which the stall limit was passed.
    pub stalled: Option<u64>,
}

/// The core and the model, with the signature of the model and its last
/// records, and the devices of the PS.
pub(crate) struct Pair<'a, R: Regs> {
    pub core: &'a mut PlCore<R>,
    pub model: Stepper,
    pub chain: u32,
    pub last: UCycle,
    /// The model before the last microcycle.
    pub last_b: Before,
    pub history: VecDeque<(UCycle, u32)>,
    pub haltlp: u32,
    pub ps: Ps,
    open: Option<Open>,
    /// A processor write of the watched word since the last device stop
    /// of a NICOND word or master reset (decision 47).
    pending: bool,
    pub stops: Stops,
    pub end_rule: Option<EndRule>,
    /// MICROCYCLES at the start of the last CTRL.RUN or CTRL.STEP.
    run_start: u64,
}

/// An I/O cycle of a microcycle: the request and the answer. A microcycle
/// can have a write and then a read, WRU or vector cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IoEvent {
    /// The microcycle, from power on.
    cycle: u64,
    request: Request,
    reply: Reply,
}

impl IoEvent {
    /// The I/O cycles of the record of the model (`ks10_ucycle.io`).
    fn of_model(u: &UCycle) -> Vec<IoEvent> {
        let mut v = Vec::new();
        let bit = |n: u32| u.io >> n & 1 != 0;
        if bit(16) {
            v.push(IoEvent {
                cycle: u.cycles,
                request: Request {
                    address: u.io_write_address,
                    byte: bit(17),
                    level: 0,
                    write: true,
                    wru: false,
                    vector: false,
                    data: u.io_data,
                },
                reply: Reply {
                    word: W36::ZERO,
                    latch: bit(18),
                    answered: bit(18),
                },
            });
        }
        if bit(0) {
            v.push(IoEvent {
                cycle: u.cycles,
                request: Request {
                    address: u.io_address,
                    byte: bit(3),
                    level: (u.io >> 4 & 7) as u8,
                    write: false,
                    wru: bit(1),
                    vector: bit(2),
                    data: W36::ZERO,
                },
                reply: Reply {
                    word: u.io_word,
                    latch: bit(8),
                    answered: bit(7),
                },
            });
        }
        v
    }

    fn text(&self) -> String {
        let r = &self.request;
        let kind = if r.write {
            "write"
        } else if r.wru {
            "WRU"
        } else if r.vector {
            "vector"
        } else {
            "read"
        };
        format!(
            "microcycle {}: {kind} {:o}{} level {} data {}; answer {} latch {} answered {}",
            self.cycle,
            r.address,
            if r.byte { " byte" } else { "" },
            r.level,
            octal(r.data),
            octal(self.reply.word),
            u8::from(self.reply.latch),
            u8::from(self.reply.answered)
        )
    }
}

fn octal(w: W36) -> String {
    format!("{:012o}", w.get())
}

/// Device writes as "address word" in octal.
fn writes_text(w: &[(u32, W36)]) -> String {
    if w.is_empty() {
        return "none".into();
    }
    w.iter()
        .map(|(a, v)| format!("{a:o} {}", octal(*v)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The cause of a device stop that the PS predicts for the microcycle `u`
/// of the model (decisions 42, 46 and 47): a rise of APR flag 25, a NICOND
/// word at or after the deadline `d`, or a NICOND word with a pending hit
/// of the watch.
fn predict(u: &UCycle, b: &Before, d: u64, pending: bool) -> Option<u32> {
    use rm::status::cause;
    let nicond = u.instructions != b.count;
    if u.apr_flags & !u32::from(b.flags) & 0o100 != 0 {
        Some(cause::DOORBELL)
    } else if nicond && b.t0 >= d {
        Some(cause::DEADLINE)
    } else if nicond && pending {
        Some(cause::CTY)
    } else {
        None
    }
}

impl<'a, R: Regs> Pair<'a, R> {
    /// The pair at the power on of the core and of the model `m`.
    pub fn new(core: &'a mut PlCore<R>, m: Machine) -> Self {
        Pair {
            core,
            model: Stepper::new(m),
            chain: 0,
            last: UCycle::default(),
            last_b: Before::default(),
            history: VecDeque::with_capacity(HISTORY),
            haltlp: u32::from(cases::label("HALTLP")),
            ps: Ps::new(rm::MEM_WORDS.reset as usize),
            open: None,
            pending: false,
            stops: Stops::default(),
            end_rule: None,
            run_start: 0,
        }
    }

    /// One microcycle of the model, into the chain of the signature and
    /// the history.
    fn model_step(&mut self) -> Step<(UCycle, Before)> {
        let m = self.model.machine();
        let b = Before {
            t0: m.now(),
            flags: m.apr_flags,
            count: m.instructions,
            chain: self.chain,
            halt: m.csl.halt_loop,
        };
        match self.model.step() {
            Ok(u) => {
                self.chain = sig::next(self.chain, &u);
                if self.history.len() == HISTORY {
                    self.history.pop_front();
                }
                self.history.push_back((u, self.chain));
                self.last = u;
                self.last_b = b;
                self.end_check(&u, &b);
                Ok((u, b))
            }
            Err(t) => Err(End::NotRun(format!(
                "microcycle {}: the model stops: {t}",
                self.last.cycles + 1
            ))),
        }
    }

    /// The end conditions of [`EndRule`] after the microcycle `u`.
    fn end_check(&mut self, u: &UCycle, b: &Before) {
        let Some(e) = &mut self.end_rule else {
            return;
        };
        let inst = u.instructions != b.count;
        if inst {
            e.last_instruction = u.cycles;
        } else if e.stall != 0 && u.cycles - e.last_instruction > e.stall {
            e.stalled.get_or_insert(u.cycles);
        }
        if e.ended.is_some() {
            return;
        }
        if let Some((a, n)) = e.pascnt {
            let v = self.model.examine(a).map_or(0, W36::get);
            if v >= n && v >> 35 == 0 {
                e.ended = Some(u.cycles);
            }
        }
        if let Some((reg, pc)) = e.end_pc
            && inst
            && u.r[reg].get() >> 2 & 0o777777 == pc
        {
            e.ended = Some(u.cycles);
        }
    }

    fn differ(&self, u: &UCycle, what: String) -> End {
        End::Differ(format!("microcycle {} upc {:04o}: {what}", u.cycles, u.upc))
    }

    /// A processor write of the watched word in the microcycle `u`, with
    /// the CTY_WATCH that the core has.
    fn note_watch(&mut self, u: &UCycle) {
        let w = self.ps.core_watch;
        if w & rm::cty_watch::ENABLE.mask() != 0
            && u.writes & 2 != 0
            && u.mem_address == w & rm::cty_watch::ADDRESS.mask()
        {
            self.pending = true;
        }
    }

    /// A microcycle of the model in which the core does not wait for the
    /// PS: no I/O cycle, no device stop that the PS predicts, and no device
    /// effect.
    fn quiet(&mut self, u: &UCycle, b: &Before) -> Step<()> {
        self.note_watch(u);
        if u.events & 2 != 0 {
            return Err(self.corrected(u));
        }
        if u.io & (1 | 1 << 16) != 0 {
            let e = IoEvent::of_model(u);
            return Err(self.differ(
                u,
                format!(
                    "the core does not stop for the I/O cycle of the model: {}",
                    e[0].text()
                ),
            ));
        }
        if let Some(c) = predict(u, b, self.ps.core_deadline, self.pending) {
            return Err(self.differ(
                u,
                format!(
                    "the PS predicts a {} stop (t0 {} ns, DEADLINE {} ns), the core does not stop",
                    cause_name(c),
                    b.t0,
                    self.ps.core_deadline
                ),
            ));
        }
        if let Some(t) = device_effect(u, u32::from(self.ps.core_bus_req)) {
            return Err(self.differ(
                u,
                format!("the model ran devices, the core did not stop: {t}"),
            ));
        }
        Ok(())
    }

    fn corrected(&self, u: &UCycle) -> End {
        End::NotRun(format!(
            "microcycle {}: the model reads corrected data in a device (APR flag 29, decision 45)",
            u.cycles
        ))
    }

    /// Step the model to microcycle `c`; in each, the core does not wait.
    /// HALT LOOP rises only in microcycle `c`: else the core would have
    /// stopped there.
    fn quiet_to(&mut self, c: u64) -> Step<()> {
        if self.last.cycles > c {
            return Err(End::Differ(format!(
                "the core stops at microcycle {c}, the model is at {}",
                self.last.cycles
            )));
        }
        while self.last.cycles < c {
            let (u, b) = self.model_step()?;
            if !b.halt && u.csl & 0o200 != 0 && u.cycles < c {
                return Err(self.differ(
                    &u,
                    format!("the model reaches the halt loop, the core runs on to microcycle {c}"),
                ));
            }
            self.quiet(&u, &b)?;
        }
        Ok(())
    }

    /// The end of the microcycle of the waits: the I/O cycles and the
    /// device stop that the core did not give.
    fn close(&mut self) -> Step<()> {
        let Some(o) = self.open.take() else {
            return Ok(());
        };
        if let Some(e) = o.ios.front() {
            return Err(self.differ(
                &o.u,
                format!("the core does not stop for the I/O cycle: {}", e.text()),
            ));
        }
        if !o.dev_done {
            if let Some(c) = predict(&o.u, &o.b, self.ps.core_deadline, self.pending) {
                return Err(self.differ(
                    &o.u,
                    format!(
                        "the PS predicts a {} stop after the I/O stops, the core does not stop",
                        cause_name(c)
                    ),
                ));
            }
            if let Some(t) = device_effect(&o.u, u32::from(self.ps.core_bus_req)) {
                return Err(self.differ(
                    &o.u,
                    format!("the model ran devices, the core did not stop: {t}"),
                ));
            }
        }
        Ok(())
    }

    /// The microcycle `c` of a stop that waits: the model steps to it.
    fn enter(&mut self, c: u64) -> Step<()> {
        if let Some(o) = &self.open {
            if o.u.cycles == c {
                return Ok(());
            }
            if o.u.cycles > c {
                return Err(End::Differ(format!(
                    "the core waits at microcycle {c} after a wait at microcycle {}",
                    o.u.cycles
                )));
            }
            if !o.b.halt && o.u.csl & 0o200 != 0 {
                return Err(self.differ(
                    &o.u,
                    "the model reaches the halt loop, the core runs on".to_string(),
                ));
            }
            self.close()?;
        }
        if self.last.cycles >= c {
            return Err(End::Differ(format!(
                "the core waits at microcycle {c}, the model is at {}",
                self.last.cycles
            )));
        }
        self.quiet_to(c - 1)?;
        let (u, b) = self.model_step()?;
        if u.events & 2 != 0 {
            return Err(self.corrected(&u));
        }
        self.note_watch(&u);
        self.open = Some(Open {
            u,
            b,
            ios: IoEvent::of_model(&u).into(),
            writes: self.model.device_writes().to_vec(),
            dev_done: false,
        });
        Ok(())
    }

    /// One stop of the core that waits for the PS: the checks, the stop
    /// service, and the compare of the effects.
    fn serve_wait(&mut self) -> Step<()> {
        let rec = self.core.stop_record().map_err(End::Differ)?;
        let mc = self.core.microcycles();
        let write = rec.request.is_some_and(|r| r.write);
        // A write stops before the edge of its microcycle: MICROCYCLES does
        // not count it yet.
        let c = if write { mc + 1 } else { mc };
        self.enter(c)?;
        let o = self.open.as_ref().expect("enter opens the microcycle");
        let (u, b) = (o.u, o.b);
        let sig = self.core.signature();
        if sig != b.chain {
            let t = self.trace_report(sig, 1);
            return Err(self.differ(
                &u,
                format!("at the stop {}: {t}", cause_name(rec.status.cause)),
            ));
        }
        if rec.stop_time != b.t0 {
            return Err(self.differ(
                &u,
                format!(
                    "STOP_TIME at the stop {}: model {} core {}",
                    cause_name(rec.status.cause),
                    b.t0,
                    rec.stop_time
                ),
            ));
        }
        let ins = if write { b.count } else { u.instructions };
        if rec.instructions != ins {
            return Err(self.differ(
                &u,
                format!(
                    "INSTRUCTIONS at the stop {}: model {ins} core {}",
                    cause_name(rec.status.cause),
                    rec.instructions
                ),
            ));
        }
        if rec.status.io_wait {
            let o = self.open.as_mut().expect("open");
            let Some(want) = o.ios.pop_front() else {
                return Err(self.differ(
                    &u,
                    format!(
                        "the core stops for an I/O cycle that the model does not have: {:?}",
                        rec.request
                    ),
                ));
            };
            let last_io = o.ios.is_empty();
            let served = self.ps.serve_io(self.core, &rec)?;
            self.stops.io += 1;
            let got = IoEvent {
                cycle: c,
                request: served.request,
                reply: served.reply,
            };
            if got != want {
                return Err(self.differ(
                    &u,
                    format!(
                        "the I/O cycle: model {}; core and PS {}",
                        want.text(),
                        got.text()
                    ),
                ));
            }
            if last_io && u32::from(served.bus_req) != u.io_bus_req {
                return Err(self.differ(
                    &u,
                    format!(
                        "BUS_REQ after the I/O cycles: model {:03o} PS {:03o}",
                        u.io_bus_req, served.bus_req
                    ),
                ));
            }
            return Ok(());
        }
        // A device stop.
        let o = self.open.as_ref().expect("open");
        if let Some(e) = o.ios.front() {
            return Err(self.differ(
                &u,
                format!(
                    "a {} stop before the I/O cycle {}",
                    cause_name(rec.status.cause),
                    e.text()
                ),
            ));
        }
        if o.dev_done {
            return Err(self.differ(
                &u,
                format!("a second device stop, {}", cause_name(rec.status.cause)),
            ));
        }
        let want = predict(&u, &b, self.ps.core_deadline, self.pending);
        if want != Some(rec.status.cause) {
            return Err(self.differ(
                &u,
                format!(
                    "the stop check: the PS predicts {}, the core gives {} (t0 {} ns, DEADLINE {} ns, CTY_WATCH {:o}, a hit of the watch {})",
                    want.map_or("no device stop", cause_name),
                    cause_name(rec.status.cause),
                    b.t0,
                    self.ps.core_deadline,
                    self.ps.core_watch,
                    u8::from(self.pending)
                ),
            ));
        }
        let writes = o.writes.clone();
        let served = self.ps.serve_device(self.core, &rec)?;
        match rec.status.cause {
            rm::status::cause::DOORBELL => self.stops.doorbell += 1,
            rm::status::cause::DEADLINE => self.stops.deadline += 1,
            _ => self.stops.cty += 1,
        }
        if served.int10 != (u.events & 1 != 0) {
            return Err(self.differ(
                &u,
                format!(
                    "INT10 at the {} stop: model {} PS {}",
                    cause_name(rec.status.cause),
                    u.events & 1,
                    u8::from(served.int10)
                ),
            ));
        }
        if served.writes != writes {
            return Err(self.differ(
                &u,
                format!(
                    "the device writes at the {} stop: model {} PS {}",
                    cause_name(rec.status.cause),
                    writes_text(&writes),
                    writes_text(&served.writes)
                ),
            ));
        }
        if u32::from(served.bus_req) != u.bus_req {
            return Err(self.differ(
                &u,
                format!(
                    "BUS_REQ after the devices: model {:03o} PS {:03o}",
                    u.bus_req, served.bus_req
                ),
            ));
        }
        if u.instructions != b.count {
            self.pending = false;
        }
        self.open.as_mut().expect("open").dev_done = true;
        Ok(())
    }

    /// The stop `st` of a run or a step and the stops after it, to the
    /// stop that does not wait for the PS; the model steps to it. At that
    /// stop: BAD_WRITE 0, the cause against the halt rule of the model,
    /// MICROCYCLES, INSTRUCTIONS, STOP_TIME and SIGNATURE.
    pub fn serve(&mut self, st: Status) -> Step<Status> {
        let st = self.serve_to_end(st)?;
        self.check_signature()?;
        Ok(st)
    }

    /// SIGNATURE after the last microcycle against the chain of the model.
    fn check_signature(&mut self) -> Step<()> {
        let s = self.core.signature();
        if s != self.chain {
            return Err(End::Differ(self.trace_report(s, 0)));
        }
        Ok(())
    }

    /// [`Pair::serve`] without the check of SIGNATURE.
    fn serve_to_end(&mut self, mut st: Status) -> Step<Status> {
        loop {
            if st.bad_write {
                return Err(End::Differ(format!(
                    "STATUS.BAD_WRITE at the stop {} (microcycle {} of the model)",
                    cause_name(st.cause),
                    self.last.cycles
                )));
            }
            if !st.waits() {
                break;
            }
            self.serve_wait()?;
            st = self.core.wait_stop().map_err(End::Differ)?;
        }
        let rec = self.core.stop_record().map_err(End::Differ)?;
        let mc = self.core.microcycles();
        if let Some(o) = &self.open
            && o.u.cycles < mc
            && !o.b.halt
            && o.u.csl & 0o200 != 0
        {
            return Err(self.differ(
                &o.u,
                "the model reaches the halt loop, the core runs on".to_string(),
            ));
        }
        self.close()?;
        self.quiet_to(mc)?;
        let u = self.last;
        let rise = !self.last_b.halt && u.csl & 0o200 != 0;
        let halt = st.cause == rm::status::cause::HALT;
        if halt != rise && mc > self.run_start {
            return Err(End::Differ(format!(
                "microcycle {mc}: the core stops with {}, the model {} the halt loop",
                cause_name(st.cause),
                if rise { "reaches" } else { "does not reach" }
            )));
        }
        if rec.instructions != u.instructions {
            return Err(End::Differ(format!(
                "microcycle {mc}: INSTRUCTIONS at the stop {}: model {} core {}",
                cause_name(st.cause),
                u.instructions,
                rec.instructions
            )));
        }
        if mc > self.run_start && rec.stop_time != self.last_b.t0 {
            return Err(End::Differ(format!(
                "microcycle {mc}: STOP_TIME at the stop {}: model {} core {}",
                cause_name(st.cause),
                self.last_b.t0,
                rec.stop_time
            )));
        }
        Ok(st)
    }

    /// CTRL.RUN with RUN_LIMIT `limit`, to the stop that does not wait.
    pub fn run(&mut self, limit: u32) -> Step<Status> {
        self.run_start = self.last.cycles;
        let st = self.core.run(limit).map_err(End::Differ)?;
        self.serve(st)
    }

    /// One microcycle on both, with each field compared.
    fn step_both(&mut self) -> Step<UCycle> {
        let start = self.last.cycles;
        self.run_start = start;
        let st = self
            .core
            .step()
            .map_err(|e| End::Differ(format!("microcycle {}: {e}", start + 1)))?;
        self.serve_to_end(st)?;
        let u = self.last;
        if u.cycles != start + 1 {
            return Err(self.differ(
                &u,
                format!("CTRL.STEP ran {} microcycles", u.cycles - start),
            ));
        }
        let c = self.core.read_state().map_err(|e| self.differ(&u, e))?;
        if let Err(d) = compare(&u, &c) {
            return Err(self.differ(
                &u,
                format!(
                    "{} model {:o} core {:o}\n  model:{}\n  core: {}",
                    d.field,
                    d.model,
                    d.core,
                    record_text(&u),
                    record_text(&c)
                ),
            ));
        }
        let s = self.core.signature();
        if s != self.chain {
            let t = self.trace_report(s, 0);
            return Err(self.differ(&u, t));
        }
        Ok(u)
    }

    /// The halt rule: HALT LOOP goes from 0 to 1 in the microcycle.
    fn halt_rise(before: &UCycle, after: &UCycle) -> bool {
        before.csl & 0o200 == 0 && after.csl & 0o200 != 0
    }

    /// Step mode until `done`, at most `limit` microcycles.
    fn step_until(&mut self, limit: u32, done: impl Fn(&UCycle, &UCycle) -> bool) -> Step<()> {
        for _ in 0..limit {
            let before = self.last;
            let u = self.step_both()?;
            if done(&before, &u) {
                return Ok(());
            }
        }
        Err(End::Differ(format!(
            "microcycle {}: no end after {limit} microcycles",
            self.last.cycles
        )))
    }

    pub fn check_halt(&self) -> Step<()> {
        if self.last.upc != self.haltlp {
            return Err(End::Differ(format!(
                "microcycle {}: the halt rule at upc {:04o}, not HALTLP {:04o}",
                self.last.cycles, self.last.upc, self.haltlp
            )));
        }
        Ok(())
    }

    /// The console actions of a case (tb/ks10/tb_ks10.cpp, `single`), on
    /// both, in the same order.
    fn actions(&mut self, c: &Case) -> Step<()> {
        let cycles = self.core.microcycles();
        if cycles != self.last.cycles {
            return Err(End::Differ(format!(
                "MICROCYCLES {cycles} before the case, the model {}",
                self.last.cycles
            )));
        }
        let bad = |what: &str| End::NotRun(format!("the model takes no {what}"));
        for (a, &w) in c.ac.iter().enumerate() {
            let w = W36::wrap(w);
            if !self.model.set_ram_file(a, w) {
                return Err(bad("AC"));
            }
            self.core.set_ram_file(a, w);
        }
        for (a, w) in [(CODE, c.inst), (E, c.mem[0]), (E + 1, c.mem[1])] {
            let w = W36::wrap(w);
            if !self.model.deposit(a, w) {
                return Err(bad("word"));
            }
            self.core.deposit(a, w);
        }
        let pc = alu::d_input(W36::wrap(CODE as u64));
        let pc_reg = cases::symbol("A", "PC");
        self.model.set_alu(pc_reg, pc);
        self.core.set_alu(pc_reg, pc);
        self.model.millisecond();
        self.core.tick();
        let flags = ks10_core_uop::record::flag_half(ks10_core_uop::record::flags_of_half(
            Half::wrap(u64::from(c.flags)),
        ))
        .get() as u32;
        if !self.model.set_flags(Half::wrap(u64::from(flags))) {
            return Err(bad("flags"));
        }
        self.core.set_flags(flags);
        // The console command SI: CONTINUE without RUN.
        self.console(2);
        if self.core.status().bad_write {
            return Err(End::Differ(
                "STATUS.BAD_WRITE after the console actions".into(),
            ));
        }
        Ok(())
    }

    /// The console inputs on both (`ks10_ucycle.csl` bits 0 to 6); the PS
    /// answers a read of the console register with I/O DATA CYCLE (bit 6).
    pub fn console(&mut self, bits: u32) {
        self.model.set_console(bits);
        self.core.set_console(bits);
        self.ps.bus.console.io_data_cycle = bits & 0o100 != 0;
    }

    /// The memory words of a case: the halt code, the PC, the operands and
    /// the halt status block.
    fn check_memory(&mut self) -> Step<()> {
        let mut words = vec![0, 1, E, E + 1];
        words.extend(0o500..0o520);
        for a in words {
            let m = self.model.examine(a).unwrap_or(W36::ZERO);
            let c = self.core.examine(a);
            if m != c {
                return Err(End::Differ(format!(
                    "memory {a:o}: model {} core {}",
                    octal(m),
                    octal(c)
                )));
            }
        }
        let code = self.core.examine(0);
        if code.get() != 2 {
            return Err(End::Differ(format!("halt code {}", octal(code))));
        }
        Ok(())
    }

    /// A case in step mode.
    fn case_step(&mut self, c: &Case) -> Step<u64> {
        let start = self.last.cycles;
        self.actions(c)?;
        self.step_until(START_LIMIT, |_, u| u.csl & 0o200 == 0)?;
        self.step_until(CASE_LIMIT, Self::halt_rise)?;
        self.check_halt()?;
        self.check_memory()?;
        Ok(self.last.cycles - start)
    }

    /// A case at full speed.
    fn case_fast(&mut self, c: &Case) -> Step<u64> {
        let start = self.last.cycles;
        self.actions(c)?;
        self.fast_to_halt(CASE_LIMIT)?;
        self.check_halt()?;
        self.check_memory()?;
        Ok(self.last.cycles - start)
    }

    /// A run at full speed on both to the halt rule, at most `limit`
    /// microcycles; then the state.
    fn fast_to_halt(&mut self, limit: u32) -> Step<()> {
        let st = self.run(limit)?;
        if st.cause != rm::status::cause::HALT {
            return Err(End::Differ(format!(
                "microcycle {}: the core stops with CAUSE {} ({}), not HALT",
                self.last.cycles,
                st.cause,
                cause_name(st.cause)
            )));
        }
        self.check_state()
    }

    /// The state of the core after the last microcycle against the record
    /// of the model, and the four counters of the time base against those
    /// of the model (decision 68).
    pub fn check_state(&mut self) -> Step<()> {
        let u = self.last;
        let state = self.core.read_state().map_err(End::Differ)?;
        if let Err(d) = compare(&u, &state) {
            return Err(End::Differ(format!(
                "state at the stop (microcycle {}): {} model {:o} core {:o}",
                u.cycles, d.field, d.model, d.core
            )));
        }
        self.check_time("at the stop")
    }

    /// The four counters of the core (TIME, TIME_REM, MSEC, MSEC_REM)
    /// against the time base of the model after the last microcycle, at a
    /// stop that does not wait. `at` names the compare in the text. The
    /// signature has no time field, so this compare finds an error of a
    /// read or of a store before a tick or RDTIME moves (decision 68).
    pub fn check_time(&mut self, at: &str) -> Step<()> {
        let core = self.core.counters().map_err(End::Differ)?;
        let model = Counters::of(&self.model.machine().time);
        match Counters::difference(&model, &core) {
            Some(t) => Err(End::Differ(format!(
                "the time base {at} (microcycle {}): {t}",
                self.last.cycles
            ))),
            None => Ok(()),
        }
    }

    /// A change of the increment on both sides (decisions 64 and 68): the
    /// time base of the core against that of the model, the change of the
    /// core with `PlCore::change_increment` and of the model with
    /// `set_ucycle_ns`, then the result of the change and a new read of the
    /// core against the model. The text of the change, or the text of a
    /// difference.
    pub fn change_increment(&mut self, inc: Increment) -> Result<String, String> {
        let model = self.model.machine().time;
        let before = self.core.time_base()?;
        if before != model {
            return Err(format!(
                "the time base before the change: core {}; model {}",
                time_text(&before),
                time_text(&model)
            ));
        }
        let result = self.core.change_increment(inc)?;
        self.model.machine_mut().set_ucycle_ns(inc);
        let model = self.model.machine().time;
        if result != model {
            return Err(format!(
                "the result of the change: core {}; model {}",
                time_text(&result),
                time_text(&model)
            ));
        }
        let after = self.core.time_base()?;
        if after != model {
            return Err(format!(
                "the time base after the change: core {}; model {}",
                time_text(&after),
                time_text(&model)
            ));
        }
        let (_, _, d0) = before.inc.ns_parts();
        let (_, _, m0) = before.inc.msec_parts();
        let (_, _, d1) = after.inc.ns_parts();
        let (_, _, m1) = after.inc.msec_parts();
        Ok(format!(
            "ucycle_ns {inc} at microcycle {}: TIME {} ns, MSEC {:04o}; TIME_REM {} of {d0} to {} of {d1}, MSEC_REM {} of {m0} to {} of {m1}; equal",
            self.last.cycles,
            after.ns(),
            after.msec(),
            before.ns_rem(),
            after.ns_rem(),
            before.msec_rem(),
            after.msec_rem()
        ))
    }

    /// The master reset of decision 37 on both and on the devices of the
    /// PS, all ones in word 0, and the run of the microcode to the halt
    /// loop, in the mode of `pass` (`Machine::console_reset` without its
    /// last steps).
    pub fn master_reset(&mut self, pass: Pass) -> Step<()> {
        self.model.machine_mut().ctrl_master_reset();
        self.model.clear_stop();
        self.ps.master_reset(self.core);
        self.pending = false;
        let ones = W36::ONES;
        if !self.model.deposit(0, ones) {
            return Err(End::NotRun("the model takes no word 0".into()));
        }
        self.core.deposit(0, ones);
        if self.core.status().bad_write {
            return Err(End::Differ(
                "STATUS.BAD_WRITE after the master reset".into(),
            ));
        }
        match pass {
            Pass::Step => self.step_until(POWER_UP_LIMIT, Self::halt_rise)?,
            Pass::Fast => self.fast_to_halt(POWER_UP_LIMIT)?,
        }
        self.check_halt()
    }

    /// A program case (`cases::programs`, `cases::device_programs`) after
    /// a master reset: its words, the PC and the flags on both, then
    /// CONTINUE and RUN, to the halt rule. Then the halt code 1 and the PC
    /// of its HALT, its words, its check words and the page table.
    fn program(&mut self, p: &Program, pass: Pass) -> Step<u64> {
        self.master_reset(pass)?;
        let start = self.last.cycles;
        let bad = |what: &str| End::NotRun(format!("the model takes no {what}"));
        for &(a, w) in &p.words {
            let w = W36::wrap(w);
            if !self.model.deposit(a, w) {
                return Err(bad("word"));
            }
            self.core.deposit(a, w);
        }
        let pc = alu::d_input(W36::wrap(p.start as u64));
        let pc_reg = cases::symbol("A", "PC");
        self.model.set_alu(pc_reg, pc);
        self.core.set_alu(pc_reg, pc);
        let flags = ks10_core_uop::record::flag_half(ks10_core_uop::record::flags_of_half(
            Half::wrap(u64::from(p.flags)),
        ))
        .get() as u32;
        if !self.model.set_flags(Half::wrap(u64::from(flags))) {
            return Err(bad("flags"));
        }
        self.core.set_flags(flags);
        // The console command ST without its address: CONTINUE and RUN.
        self.console(3);
        if self.core.status().bad_write {
            return Err(End::Differ(
                "STATUS.BAD_WRITE after the program words".into(),
            ));
        }
        match pass {
            Pass::Step => {
                self.step_until(START_LIMIT, |_, u| u.csl & 0o200 == 0)?;
                self.step_until(PROGRAM_LIMIT, Self::halt_rise)?;
            }
            Pass::Fast => self.fast_to_halt(PROGRAM_LIMIT)?,
        }
        self.check_halt()?;
        let mut words = vec![0, 1];
        words.extend(p.words.iter().map(|&(a, _)| a));
        words.extend(&p.check);
        for a in words {
            let m = self.model.examine(a).unwrap_or(W36::ZERO);
            let c = self.core.examine(a);
            if m != c {
                return Err(End::Differ(format!(
                    "memory {a:o}: model {} core {}",
                    octal(m),
                    octal(c)
                )));
            }
        }
        let (code, pc) = (self.core.examine(0), self.core.examine(1));
        if code.get() != 1 || pc.get() & 0o777777 != p.halt as u64 {
            return Err(End::Differ(format!(
                "halt code {} PC {}, not the HALT at {:o}",
                octal(code),
                octal(pc),
                p.halt
            )));
        }
        self.check_page_table()?;
        Ok(self.last.cycles - start)
    }

    /// The 512 entries of the page table.
    pub fn check_page_table(&mut self) -> Step<()> {
        let core = self.core.page_table();
        for (k, (e, &c)) in self
            .model
            .machine()
            .page_table
            .iter()
            .zip(&core)
            .enumerate()
        {
            if e.value() != c {
                return Err(End::Differ(format!(
                    "page table {k:o}: model {:05o} core {c:05o}",
                    e.value()
                )));
            }
        }
        Ok(())
    }

    /// The first entry of the trace whose signature differs from the chain
    /// of the model. `skip` newest records of the model are not in the
    /// trace (1 in a wait after the edge: decision 49).
    fn trace_report(&mut self, core_sig: u32, skip: usize) -> String {
        let trace = self.core.trace();
        let hist: Vec<(UCycle, u32)> = self
            .history
            .iter()
            .take(self.history.len().saturating_sub(skip))
            .copied()
            .collect();
        let chain = hist.last().map_or(0, |h| h.1);
        let n = hist.len().min(trace.len());
        let last_cycle = hist.last().map_or(0, |h| h.0.cycles);
        let first_cycle = last_cycle + 1 - n as u64;
        let entries = &trace[trace.len() - n..];
        for (k, (e, (u, s))) in entries.iter().zip(&hist[hist.len() - n..]).enumerate() {
            if e[3] != *s {
                let [w0, w1, w2, _] = trace_entry(u, *s);
                let mut t = format!(
                    "SIGNATURE model {chain:08x} core {core_sig:08x}; the trace differs first at microcycle {} upc {:04o}",
                    first_cycle + k as u64,
                    u.upc
                );
                for (name, m, c) in [("w0", w0, e[0]), ("w1", w1, e[1]), ("w2", w2, e[2])] {
                    if m != c {
                        let _ = write!(t, "; {name} model {m:08x} core {c:08x}");
                    }
                }
                return t;
            }
        }
        format!("SIGNATURE model {chain:08x} core {core_sig:08x}; no entry of the trace differs")
    }

    /// All words of the RAM file and of the guest memory, the page table,
    /// and the CTY output of the PS against that of the model.
    pub fn check_all_memory(&mut self) -> Step<()> {
        let rf = self.core.ram_file_words();
        for (a, &c) in rf.iter().enumerate() {
            let m = self.model.machine().ram_file[a];
            if m != c {
                return Err(End::Differ(format!(
                    "RAM file {a:o}: model {} core {}",
                    octal(m),
                    octal(c)
                )));
            }
        }
        let n = rm::MEM_WORDS.reset as usize;
        let g = self.core.guest_words(n);
        for (a, &c) in g.iter().enumerate() {
            let m = self.model.examine(a).unwrap_or(W36::ZERO);
            if m != c {
                return Err(End::Differ(format!(
                    "guest memory {a:o}: model {} core {}",
                    octal(m),
                    octal(c)
                )));
            }
        }
        self.check_page_table()?;
        let (p, m) = (&self.ps.cty.output, self.model.cty_output());
        if p.as_slice() != m {
            return Err(End::Differ(format!(
                "the CTY output: model {:?} PS {:?}",
                String::from_utf8_lossy(m),
                String::from_utf8_lossy(p)
            )));
        }
        Ok(())
    }
}

/// An item of a pass.
#[derive(Clone)]
pub enum Item {
    Case(Case),
    Program(Program),
    /// The master reset of decision 37 and the run to the halt loop.
    Reset,
}

/// The normal cases of a session, by the options. The doorbell case
/// (`cases::scope_cases`) joins them after a master reset, and the NOT RUN
/// case comes last.
pub fn selected(opts: &Options) -> Vec<Case> {
    let mut all = cases::all_cases();
    all.extend(cases::cosim_only_cases());
    let mut v: Vec<Case> = all
        .into_iter()
        .enumerate()
        .filter(|(i, c)| {
            (!opts.quick || i % 8 == 0) && opts.only.as_ref().is_none_or(|t| c.name.contains(t))
        })
        .map(|(_, c)| c)
        .skip(opts.first)
        .collect();
    if let Some(n) = opts.count {
        v.truncate(n);
    }
    v
}

/// The cases that run after a master reset: the doorbell case, unless
/// `count` or `only` leaves it out.
pub fn reset_cases(opts: &Options) -> Vec<Case> {
    if opts.count.is_some() {
        return Vec::new();
    }
    cases::scope_cases()
        .into_iter()
        .filter(|c| opts.only.as_ref().is_none_or(|t| c.name.contains(t)))
        .collect()
}

/// The program cases of a pass: none without `programs` or with `count`,
/// else those of `cases::programs` and `cases::device_programs` whose name
/// contains `only`. With `quick`, pass `step` leaves the device programs
/// out: the CTY program alone has about 25 000 microcycles (1 ms of device
/// time), each a CTRL.STEP with the read of the state.
pub fn selected_programs(opts: &Options, pass: Pass) -> Vec<Program> {
    if !opts.programs || opts.count.is_some() {
        return Vec::new();
    }
    let mut all = cases::programs();
    if !(opts.quick && pass == Pass::Step) {
        all.extend(cases::device_programs());
    }
    all.into_iter()
        .filter(|p| opts.only.as_ref().is_none_or(|t| p.name.contains(t)))
        .collect()
}

/// The items of a pass, with their names: the cases, the reset cases each
/// after a master reset, the NOT RUN case, the programs, and a master
/// reset after the last program, from which the next pass starts.
pub fn items(opts: &Options, pass: Pass) -> Vec<(String, Item)> {
    let mut v: Vec<(String, Item)> = selected(opts)
        .into_iter()
        .map(|c| (c.name.clone(), Item::Case(c)))
        .collect();
    for c in reset_cases(opts) {
        v.push(("master reset".into(), Item::Reset));
        v.push((c.name.clone(), Item::Case(c)));
    }
    if opts.not_run_case {
        v.extend(
            cases::not_run_cases()
                .into_iter()
                .map(|c| (c.name.clone(), Item::Case(c))),
        );
    }
    let progs = selected_programs(opts, pass);
    let any = !progs.is_empty();
    v.extend(
        progs
            .into_iter()
            .map(|p| (format!("program: {}", p.name), Item::Program(p))),
    );
    if any {
        v.push(("master reset".into(), Item::Reset));
    }
    v
}

/// The check of the control RAM and of the dispatch ROM of the core
/// against the ITS microcode of the model (read only).
pub fn check_rom<R: Regs>(core: &mut PlCore<R>, out: &mut dyn Write) -> Result<bool, String> {
    let m = Machine::its(W40::ZERO);
    let mask = ram_mask();
    let cram = core.cram_words();
    let mut ok = true;
    for (a, (&c, w)) in cram.iter().zip(m.cram()).enumerate() {
        if c != w.bits() & mask {
            let _ = writeln!(
                out,
                "DIFFER control RAM {a:04o}: model {:027x} core {c:027x}",
                w.bits() & mask
            );
            ok = false;
            break;
        }
    }
    let drom = core.drom_words();
    for (a, (&c, &w)) in drom.iter().zip(&m.drom).enumerate() {
        if c != w {
            let _ = writeln!(
                out,
                "DIFFER dispatch ROM {a:03o}: model {w:012o} core {c:012o}"
            );
            ok = false;
            break;
        }
    }
    if let Some(f) = core.regs.fault() {
        return Err(f);
    }
    let _ = writeln!(
        out,
        "rom: control RAM {} words, dispatch ROM {} words: {}",
        cram.len(),
        drom.len(),
        if ok { "equal" } else { "DIFFER" }
    );
    Ok(ok)
}

/// Write the control RAM through the port: the complement of each word of
/// `words` (the ITS microcode if `None`), a read back, then the words and a
/// read back. `what` names the words in the text.
pub fn load_cram<R: Regs>(
    core: &mut PlCore<R>,
    words: Option<&[u128]>,
    what: &str,
    out: &mut dyn Write,
) -> Result<bool, String> {
    let mask = ram_mask();
    let want: Vec<u128> = match words {
        Some(w) => w.iter().map(|&b| b & mask).collect(),
        None => Machine::its(W40::ZERO)
            .cram()
            .iter()
            .map(|w| w.bits() & mask)
            .collect(),
    };
    for want in [want.iter().map(|w| !w & mask).collect::<Vec<_>>(), want] {
        for (a, &w) in want.iter().enumerate() {
            core.set_cram(a, w);
        }
        let got = core.cram_words();
        if let Some(f) = core.regs.fault() {
            return Err(f);
        }
        if let Some(a) = (0..want.len()).find(|&a| got[a] != want[a]) {
            let _ = writeln!(
                out,
                "DIFFER load of the control RAM {a:04o}: written {:027x} read {:027x}",
                want[a], got[a]
            );
            return Ok(false);
        }
    }
    let _ = writeln!(
        out,
        "load of the control RAM: the complement and the {what} words, equal"
    );
    Ok(true)
}

/// The checks of a core at its power on: ID and VERSION, FRESH and
/// MICROCYCLES 0, BUILD against `build`, and a fill of the tests. BUILD
/// goes to `times`.
pub fn power_on<R: Regs>(
    core: &mut PlCore<R>,
    build: Option<u32>,
    times: &mut dyn Write,
) -> Result<(crate::core::Info, W40), String> {
    let info = core.info()?;
    let st = core.status();
    let (cycles, _) = core.counts();
    if !st.fresh || cycles != 0 {
        return Err(format!(
            "the core is not at its power on (FRESH {}, MICROCYCLES {cycles}): load the bitstream again",
            u8::from(st.fresh)
        ));
    }
    if let Some(b) = build
        && b != info.build
    {
        return Err(format!(
            "BUILD {:08x}, not {b:08x}: load the bitstream of that build",
            info.build
        ));
    }
    let fill = FILLS
        .into_iter()
        .find(|f| f.get() == info.fill)
        .ok_or_else(|| format!("FILL {:o} is not a fill of the tests", info.fill))?;
    let _ = writeln!(times, "BUILD {:08x}", info.build);
    Ok((info, fill))
}

/// The time base of the core at its power on against that of the model
/// `m` (decision 68): TICK_MODE DEVICE, and the increments and the counters
/// of the model. The text of a difference.
pub fn check_time_base<R: Regs>(
    core: &mut PlCore<R>,
    m: &Machine,
) -> Result<Option<String>, String> {
    let mode = core.tick_mode();
    core.regs.fault().map_or(Ok(()), Err)?;
    if mode != rm::tick_mode::mode::DEVICE {
        return Ok(Some(format!(
            "DIFFER the time base at power on: TICK_MODE {mode}, not DEVICE ({})",
            rm::tick_mode::mode::DEVICE
        )));
    }
    Ok(match core.time_base() {
        Err(e) => Some(format!("DIFFER the time base at power on: {e}")),
        Ok(t) if t != m.time => Some(format!(
            "DIFFER the time base at power on: core {}; model {}",
            time_text(&t),
            time_text(&m.time)
        )),
        Ok(_) => None,
    })
}

/// The guest memory at power on: the fill word in each word.
pub fn check_fill<R: Regs>(core: &mut PlCore<R>, fill: W40) -> Option<String> {
    let n = rm::MEM_WORDS.reset as usize;
    let fill_word = alu::word(fill);
    core.guest_words(n)
        .iter()
        .position(|&w| w != fill_word)
        .map(|a| format!("DIFFER guest memory {a:o} at power on: not the fill word"))
}

/// The power-up in step mode (decision 21), after the PS wrote its
/// BUS_REQ, DEADLINE and CTY_WATCH.
pub(crate) fn power_up<R: Regs>(pair: &mut Pair<'_, R>) -> Step<()> {
    pair.ps.update(pair.core);
    pair.step_until(POWER_UP_LIMIT, Pair::<R>::halt_rise)
}

/// A session of `ks10-pl cases`. `out` gets the text that must be the same
/// on the board and on the Verilator model; `times` gets BUILD and the wall
/// times.
pub fn run<R: Regs>(
    core: &mut PlCore<R>,
    opts: &Options,
    out: &mut dyn Write,
    times: &mut dyn Write,
) -> Result<Outcome, String> {
    let t0 = std::time::Instant::now();
    let (info, fill) = power_on(core, opts.build, times)?;
    let _ = writeln!(
        out,
        "ks10-pl cases: CYCLE_CLOCKS {} FILL {:o} MEM_WORDS {:o} MEM_WAIT {} passes {}{}",
        info.cycle_clocks(),
        info.fill,
        info.mem_words,
        opts.mem_wait,
        opts.passes
            .iter()
            .map(|p| p.name())
            .collect::<Vec<_>>()
            .join(","),
        if opts.load_cram {
            " (control RAM loaded)"
        } else {
            ""
        }
    );
    let mut outcome = Outcome::default();
    if !check_rom(core, out)? || (opts.load_cram && !load_cram(core, None, "ITS", out)?) {
        outcome.differ += 1;
        outcome.first_problem = Some("control RAM or dispatch ROM".into());
        return Ok(outcome);
    }
    if let Some(t) = check_fill(core, fill) {
        let _ = writeln!(out, "{t}");
        outcome.differ += 1;
        outcome.first_problem = Some("guest memory at power on".into());
        return Ok(outcome);
    }
    let model = new_model(fill, None);
    if let Some(t) = check_time_base(core, &model)? {
        let _ = writeln!(out, "{t}");
        outcome.differ += 1;
        outcome.first_problem = Some(t);
        return Ok(outcome);
    }
    core.set_mem_wait(opts.mem_wait);
    if opts.passes.iter().all(|&p| items(opts, p).is_empty()) {
        return Err("no case is selected".into());
    }
    let mut pair = Pair::new(core, model);
    match power_up(&mut pair) {
        Ok(()) => {
            let _ = writeln!(out, "power-up: {} microcycles, equal", pair.last.cycles);
        }
        Err(End::Differ(t)) | Err(End::NotRun(t)) => {
            let _ = writeln!(out, "DIFFER [power-up] {t}");
            outcome.differ += 1;
            outcome.first_problem = Some(format!("power-up: {t}"));
            return Ok(outcome);
        }
    }
    let mut ended = false;
    for &pass in &opts.passes {
        let tp = std::time::Instant::now();
        let start_cycles = pair.last.cycles;
        let start_clocks = pair.core.run_clocks();
        let start_stops = pair.stops;
        let mut cases_run = 0;
        let mut compared = 0u64;
        for (name, item) in &items(opts, pass) {
            if ended {
                let _ = writeln!(out, "not run (sequence ended) [{name}]");
                continue;
            }
            let r = match (item, pass) {
                (Item::Case(c), Pass::Step) => pair.case_step(c),
                (Item::Case(c), Pass::Fast) => pair.case_fast(c),
                (Item::Program(p), _) => pair.program(p, pass),
                (Item::Reset, _) => pair.master_reset(pass).map(|()| 0),
            };
            cases_run += 1;
            match r {
                Ok(n) => {
                    compared += if pass == Pass::Step { n } else { 0 };
                    outcome.equal += 1;
                    let _ = writeln!(out, "equal [{name}]");
                }
                Err(e) => {
                    ended = true;
                    let (kind, t) = match e {
                        End::Differ(t) => {
                            outcome.differ += 1;
                            ("DIFFER", t)
                        }
                        End::NotRun(t) => {
                            outcome.not_run += 1;
                            ("NOT RUN", t)
                        }
                    };
                    let line = format!("{kind} [{name}] {t}");
                    let _ = writeln!(out, "{line}");
                    outcome.first_problem.get_or_insert(line);
                }
            }
        }
        if !ended && let Err(End::Differ(t) | End::NotRun(t)) = pair.check_all_memory() {
            ended = true;
            outcome.differ += 1;
            let line = format!("DIFFER [end of pass {}] {t}", pass.name());
            let _ = writeln!(out, "{line}");
            outcome.first_problem.get_or_insert(line);
        }
        let (mc, ins) = pair.core.counts();
        let clocks = pair.core.run_clocks() - start_clocks;
        let micro = pair.last.cycles - start_cycles;
        let mut line = format!(
            "pass {}: {cases_run} cases, {compared} microcycles compared one by one; MICROCYCLES {mc} INSTRUCTIONS {ins}; RUN_CLOCKS of the pass {clocks}",
            pass.name()
        );
        if pass == Pass::Fast && micro > 0 {
            let _ = write!(
                line,
                " for {micro} microcycles ({}.{:03} clocks each)",
                clocks / micro,
                clocks % micro * 1000 / micro
            );
        }
        let _ = writeln!(out, "{line}");
        let s = pair.stops;
        let d = Stops {
            io: s.io - start_stops.io,
            doorbell: s.doorbell - start_stops.doorbell,
            deadline: s.deadline - start_stops.deadline,
            cty: s.cty - start_stops.cty,
        };
        let _ = writeln!(out, "pass {}: {}", pass.name(), d.text());
        let _ = writeln!(
            times,
            "pass {}: {:.1} s",
            pass.name(),
            tp.elapsed().as_secs_f64()
        );
    }
    let _ = writeln!(
        out,
        "ks10-pl cases: {} equal, {} differ, {} not run",
        outcome.equal, outcome.differ, outcome.not_run
    );
    let _ = writeln!(times, "session: {:.1} s", t0.elapsed().as_secs_f64());
    Ok(outcome)
}

/// The entry of the trace of the microcycle `u` with the signature `chain`
/// after it (decision 23; ks10_sig).
pub(crate) fn trace_entry(u: &UCycle, chain: u32) -> [u32; 4] {
    [
        u.upc | u.sp << 12 | u.writes << 16 | u.csl << 20 | (u.e603 & 1) << 28,
        u.dp.get() as u32,
        (u.dp.get() >> 32) as u32 | u.mem_address << 4 | (u.e603 >> 1 & 0o17) << 26,
        chain,
    ]
}
