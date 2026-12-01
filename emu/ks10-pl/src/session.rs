//! A session of `ks10-pl cases` (docs/pl-core.md, step R1c): from one power
//! on of the core, the power-up and the single-instruction cases of
//! `ks10_core_uop::cases`, in sequence, on the core and on the model. The
//! model starts at the same power on, in device time, and gets each
//! console action at the same microcycle boundary (decision 21). Both
//! count the same device time (decision 36 of docs/pl-core.md): the model
//! with ucycle_ns [`UCYCLE_NS`], the core with the increments of the
//! parameters of `ks10_sys`. So the 1 ms ticks of the time base come at the
//! same microcycle on both.
//!
//! - Pass `step` compares each field after each microcycle (CTRL.STEP).
//! - Pass `fast` runs each case at full speed (CTRL.RUN) to the halt rule,
//!   then compares the cause, the counts, the signature, the state and
//!   memory. If the signature differs, the trace gives the first microcycle
//!   that differs.
//!
//! The I/O cycles of the core stop it (step R2d of docs/pl-core.md). The
//! session answers them as `neoks10` does, with the devices of the PS
//! ([`PsBus`], `ks10_machine::bus`). In pass `step` each request and each
//! answer must be those of the record of the model in that microcycle; in
//! pass `fast` the I/O cycles of a run, in order, must be those of the
//! model.
//!
//! After the cases, each pass runs the program cases of
//! `cases::programs` (paging and nonexistent memory, step R2c of
//! docs/pl-core.md; the I/O programs, step R2d). Before each program and after the last one, both
//! sides get the master reset of decision 37 (CTRL.MASTER_RESET and
//! `Machine::ctrl_master_reset`), all ones in word 0, and the run of the
//! microcode to the halt loop, as `console_reset` of the model does. The
//! model has the main memory of the core: MEM_WORDS words.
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

use crate::core::PlCore;
use crate::lockstep::{compare, in_scope, record_text};
use crate::psbus::{PsBus, Reply, Request};
use crate::regs::{Status, cause_name, io_cause};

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
/// ucycle_ns of the core in device time: the parameters UCYCLE_Q,
/// UCYCLE_R and UCYCLE_D of rtl/ks10/ks10_sys.sv, until the register block
/// has the increments (step R2f of docs/pl-core.md).
pub const UCYCLE_NS: u64 = 40;

/// The model of a session: the ITS microcode, the fill, the ucycle_ns of
/// the core, and the main memory of the core (MEM_WORDS of
/// spec/regmap.toml).
pub fn new_model(fill: W40) -> Machine {
    let mut m = Machine::its(fill);
    m.set_ucycle_ns(Increment::ns(UCYCLE_NS).expect("UCYCLE_NS is a ucycle_ns"));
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

/// A case that must leave the scope of step R2d (`cases::scope_cases`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeCase {
    /// The doorbell of the 8080 (WRAPR): scope bit 1.
    Doorbell,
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
    pub scope_case: Option<ScopeCase>,
    /// A scope case at the end of the list of normal cases: the session
    /// must not pass (the check that NOT RUN fails).
    pub scope_as_normal: Option<ScopeCase>,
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
            scope_case: None,
            scope_as_normal: None,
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
    /// The case of `scope_case` ended as expected.
    pub scope_ok: bool,
    /// The first line of the first difference or NOT RUN.
    pub first_problem: Option<String>,
}

impl Outcome {
    /// Everything equal and nothing NOT RUN (a skip is not a pass).
    pub fn passed(&self, scope_case: bool) -> bool {
        self.differ == 0 && self.not_run == 0 && (!scope_case || self.scope_ok)
    }
}

/// How a step of a case ends.
enum End {
    Differ(String),
    NotRun(String),
    /// The expected end of the scope of a scope case.
    Scope(String),
}

type Step<T> = Result<T, End>;

/// The core and the model, with the signature of the model and its last
/// records, and the devices of the PS.
struct Pair<'a, R: Regs> {
    core: &'a mut PlCore<R>,
    model: Stepper,
    chain: u32,
    last: UCycle,
    history: VecDeque<(UCycle, u32)>,
    expect_scope: Option<u32>,
    haltlp: u32,
    ps: PsBus,
    /// The I/O cycles of the core in a run at full speed.
    core_io: Vec<IoEvent>,
}

/// An I/O cycle of a microcycle, for the comparison of a run at full
/// speed: the request and the answer. A microcycle can have a write and
/// then a read, WRU or vector cycle.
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

impl<R: Regs> Pair<'_, R> {
    fn model_step(&mut self) -> Step<UCycle> {
        match self.model.step() {
            Ok(u) => {
                self.chain = sig::next(self.chain, &u);
                if self.history.len() == HISTORY {
                    self.history.pop_front();
                }
                self.history.push_back((u, self.chain));
                Ok(u)
            }
            Err(t) => Err(End::NotRun(format!(
                "microcycle {}: the model stops: {t}",
                self.last.cycles + 1
            ))),
        }
    }

    fn differ(&self, u: &UCycle, what: String) -> End {
        End::Differ(format!(
            "microcycle {} upc {:04o}: {what}",
            u.cycles, self.last.upc
        ))
    }

    /// The scope checks of a stop of the core after the microcycle `u` of
    /// the model; `before` is the microcycle of the model before it. The
    /// expected scope bit of a scope case is the end of that case only if
    /// the model has the same event in the same microcycle
    /// ([`model_scope`]).
    fn scope(&self, before: &UCycle, u: &UCycle, st: &Status) -> Step<()> {
        let model_out = in_scope(u).err();
        if model_out.is_some() || st.scope != 0 {
            let text = format!(
                "microcycle {}: scope {:02o} of the core{}",
                u.cycles,
                st.scope,
                model_out.map_or(String::new(), |t| format!("; {t}"))
            );
            if let Some(bit) = self.expect_scope
                && st.scope & bit != 0
            {
                if model_scope(before, u) & bit == 0 {
                    return Err(self.differ(
                        u,
                        format!(
                            "scope {:02o} of the core; the model has no {} in this microcycle",
                            st.scope,
                            scope_event(bit)
                        ),
                    ));
                }
                return Err(End::Scope(text));
            }
            return Err(End::NotRun(text));
        }
        Ok(())
    }

    /// The I/O stops of the core from the stop `st` on: the PS answers each
    /// with its devices, until the core stops for another cause. With
    /// `model`, the record of the model of the microcycle of the stops (pass
    /// `step`): each request and each answer must be those of the record.
    /// Without it (a run), the cycles go to `core_io`.
    fn answer_io(&mut self, mut st: Status, model: Option<&UCycle>) -> Step<Status> {
        let mut seen = Vec::new();
        while io_cause(st.cause) {
            let request = self.core.io_request();
            let (cycles, _) = self.core.counts();
            // The device time of the model at the cycle is that before the
            // time event of its microcycle (`Machine::now`): a write stops
            // before the edge of its microcycle, a read after it.
            let cycle = if request.write { cycles + 1 } else { cycles };
            let now = (cycle - 1) * UCYCLE_NS;
            // A cycle that the devices do not cover gets no answer here: the
            // model stops on the same cycle first, so a request of the core
            // that differs from the model ends in the comparison below.
            let reply = self.ps.answer(&request, now).unwrap_or(Reply {
                word: W36::ZERO,
                latch: false,
                answered: false,
            });
            let e = IoEvent {
                cycle,
                request,
                reply,
            };
            if model.is_some() {
                seen.push(e);
            } else {
                self.core_io.push(e);
            }
            self.core.reply(reply.word, reply.latch);
            st = self.core.wait_stop().map_err(End::Differ)?;
        }
        if let Some(u) = model {
            let want = IoEvent::of_model(u);
            if seen != want {
                return Err(self.differ(u, io_difference(&want, &seen)));
            }
        }
        Ok(st)
    }

    /// One microcycle on both, with each field compared.
    fn step_both(&mut self) -> Step<UCycle> {
        let before = self.last;
        let u = self.model_step()?;
        let st = self.core.step().map_err(|e| self.differ(&u, e))?;
        let st = self.answer_io(st, Some(&u))?;
        self.scope(&before, &u, &st)?;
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
            return Err(self.differ(
                &u,
                format!("SIGNATURE model {:08x} core {s:08x}", self.chain),
            ));
        }
        self.last = u;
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

    fn check_halt(&self) -> Step<()> {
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
        let (cycles, _) = self.core.counts();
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
    fn console(&mut self, bits: u32) {
        self.model.set_console(bits);
        self.core.set_console(bits);
        self.ps.console.io_data_cycle = bits & 0o100 != 0;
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
    /// microcycles; then the cause, the counts, the signature and the
    /// state.
    fn fast_to_halt(&mut self, limit: u32) -> Step<()> {
        self.core_io.clear();
        let st = self.core.run(limit).map_err(End::Differ)?;
        let st = self.answer_io(st, None)?;
        // The model: the same stop rule, with the scope checks, and its
        // I/O cycles.
        let mut model_end = None;
        let mut model_io = Vec::new();
        let mut before = self.last;
        for _ in 0..limit {
            before = self.last;
            let u = self.model_step()?;
            self.last = u;
            model_io.extend(IoEvent::of_model(&u));
            if let Err(t) = in_scope(&u) {
                model_end = Some(t);
                break;
            }
            if Self::halt_rise(&before, &u) {
                break;
            }
        }
        let u = self.last;
        if st.cause == rm::status::cause::SCOPE || model_end.is_some() {
            self.scope(&before, &u, &st)?;
            return Err(End::NotRun(format!(
                "microcycle {}: the model leaves the scope{}, the core stops with {}",
                u.cycles,
                model_end.map_or(String::new(), |t| format!(" ({t})")),
                cause_name(st.cause)
            )));
        }
        if model_io != self.core_io {
            return Err(End::Differ(format!(
                "the I/O cycles of the run: {}",
                io_difference(&model_io, &self.core_io)
            )));
        }
        if st.cause != rm::status::cause::HALT {
            return Err(End::Differ(format!(
                "the core stops with CAUSE {} ({}), not HALT",
                st.cause,
                cause_name(st.cause)
            )));
        }
        let (cycles, instructions) = self.core.counts();
        let s = self.core.signature();
        if (cycles, instructions) != (u.cycles, u.instructions) {
            return Err(End::Differ(format!(
                "counts at the halt: model MICROCYCLES {} INSTRUCTIONS {}, core {cycles} {instructions}",
                u.cycles, u.instructions
            )));
        }
        if s != self.chain {
            return Err(End::Differ(self.trace_report(s)));
        }
        let state = self.core.read_state().map_err(End::Differ)?;
        if let Err(d) = compare(&u, &state) {
            return Err(End::Differ(format!(
                "state at the halt (microcycle {}): {} model {:o} core {:o}",
                u.cycles, d.field, d.model, d.core
            )));
        }
        Ok(())
    }

    /// The master reset of decision 37 on both, all ones in word 0, and
    /// the run of the microcode to the halt loop, in the mode of `pass`
    /// (`Machine::console_reset` without its last steps).
    fn master_reset(&mut self, pass: Pass) -> Step<()> {
        self.core.master_reset();
        self.model.machine_mut().ctrl_master_reset();
        self.ps.master_reset();
        self.model.clear_stop();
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

    /// A program case (`cases::programs`) after a master reset: its words,
    /// the PC and the flags on both, then CONTINUE and RUN, to the halt
    /// rule. Then the halt code 1 and the PC of its HALT, its words, its
    /// check words and the page table.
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
    fn check_page_table(&mut self) -> Step<()> {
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
    /// of the model.
    fn trace_report(&mut self, core_sig: u32) -> String {
        let trace = self.core.trace();
        let n = self.history.len().min(trace.len());
        let first_cycle = self.last.cycles + 1 - n as u64;
        let entries = &trace[trace.len() - n..];
        for (k, (e, (u, s))) in entries.iter().zip(self.history.iter()).enumerate() {
            if e[3] != *s {
                let [w0, w1, w2, _] = trace_entry(u, *s);
                let mut t = format!(
                    "SIGNATURE at the halt: model {:08x} core {core_sig:08x}; the trace differs first at microcycle {} upc {:04o}",
                    self.chain,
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
        format!(
            "SIGNATURE at the halt: model {:08x} core {core_sig:08x}; no entry of the trace differs",
            self.chain
        )
    }

    /// All words of the RAM file and of the guest memory.
    fn check_all_memory(&mut self) -> Step<()> {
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
        self.check_page_table()
    }
}

/// The cases of a session, by the options.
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
    if let Some(sc) = opts.scope_as_normal {
        v.push(cases::scope_cases()[scope_index(sc)].clone());
    }
    v
}

fn scope_index(sc: ScopeCase) -> usize {
    match sc {
        ScopeCase::Doorbell => 0,
    }
}

/// The program cases of a session: none without `programs` or with
/// `count`, else those whose name contains `only`.
pub fn selected_programs(opts: &Options) -> Vec<Program> {
    if !opts.programs || opts.count.is_some() {
        return Vec::new();
    }
    cases::programs()
        .into_iter()
        .filter(|p| opts.only.as_ref().is_none_or(|t| p.name.contains(t)))
        .collect()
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

/// Write the control RAM through the port: the complement of each ITS word,
/// a read back, then the ITS words and a read back.
fn load_cram<R: Regs>(core: &mut PlCore<R>, out: &mut dyn Write) -> Result<bool, String> {
    let m = Machine::its(W40::ZERO);
    let mask = ram_mask();
    let its: Vec<u128> = m.cram().iter().map(|w| w.bits() & mask).collect();
    for want in [its.iter().map(|w| !w & mask).collect::<Vec<_>>(), its] {
        for (a, &w) in want.iter().enumerate() {
            core.set_cram(a, w);
        }
        let got = core.cram_words();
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
        "load of the control RAM: the complement and the ITS words, equal"
    );
    Ok(true)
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
    let info = core.info()?;
    let st = core.status();
    let (cycles, _) = core.counts();
    if !st.fresh || cycles != 0 {
        return Err(format!(
            "the core is not at its power on (FRESH {}, MICROCYCLES {cycles}): load the bitstream again",
            u8::from(st.fresh)
        ));
    }
    if let Some(b) = opts.build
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
    if !check_rom(core, out)? || (opts.load_cram && !load_cram(core, out)?) {
        outcome.differ += 1;
        outcome.first_problem = Some("control RAM or dispatch ROM".into());
        return Ok(outcome);
    }
    // The guest memory at power on: the fill word in each word.
    let n = rm::MEM_WORDS.reset as usize;
    let fill_word = alu::word(fill);
    if let Some(a) = core.guest_words(n).iter().position(|&w| w != fill_word) {
        let _ = writeln!(
            out,
            "DIFFER guest memory {a:o} at power on: not the fill word"
        );
        outcome.differ += 1;
        outcome.first_problem = Some("guest memory at power on".into());
        return Ok(outcome);
    }
    core.set_mem_wait(opts.mem_wait);
    let m = new_model(fill);
    let expect_scope = opts.scope_case.map(|s| match s {
        ScopeCase::Doorbell => 0o2,
    });
    let mut pair = Pair {
        core,
        model: Stepper::new(m),
        chain: 0,
        last: UCycle::default(),
        history: VecDeque::with_capacity(HISTORY),
        expect_scope: None,
        haltlp: u32::from(cases::label("HALTLP")),
        ps: PsBus::new(rm::MEM_WORDS.reset as usize),
        core_io: Vec::new(),
    };
    // The power-up, in step mode.
    match pair.step_until(POWER_UP_LIMIT, Pair::<R>::halt_rise) {
        Ok(()) => {
            let _ = writeln!(out, "power-up: {} microcycles, equal", pair.last.cycles);
        }
        Err(End::Differ(t)) | Err(End::NotRun(t)) | Err(End::Scope(t)) => {
            let _ = writeln!(out, "DIFFER [power-up] {t}");
            outcome.differ += 1;
            outcome.first_problem = Some(format!("power-up: {t}"));
            return Ok(outcome);
        }
    }
    let list = selected(opts);
    let progs = selected_programs(opts);
    if list.is_empty() && progs.is_empty() && opts.scope_case.is_none() {
        return Err("no case is selected".into());
    }
    let mut ended = false;
    let passes = opts.passes.clone();
    for (pi, &pass) in passes.iter().enumerate() {
        let tp = std::time::Instant::now();
        let start_cycles = pair.last.cycles;
        let start_clocks = pair.core.run_clocks();
        let mut cases_run = 0;
        let mut compared = 0u64;
        // The cases, then the programs, then a master reset after the last
        // program (`None`): a reset that the next pass and the scope case
        // start from.
        let mut items: Vec<(String, Option<Result<&Case, &Program>>)> =
            list.iter().map(|c| (c.name.clone(), Some(Ok(c)))).collect();
        // A scope case runs after a master reset (`cases::scope_cases`).
        if opts.scope_as_normal.is_some() {
            let k = items.len() - 1;
            items.insert(k, ("master reset".into(), None));
        }
        items.extend(
            progs
                .iter()
                .map(|p| (format!("program: {}", p.name), Some(Err(p)))),
        );
        if !progs.is_empty() {
            items.push(("master reset".into(), None));
        }
        for (name, item) in &items {
            if ended {
                let _ = writeln!(out, "not run (sequence ended) [{name}]");
                continue;
            }
            let r = match (item, pass) {
                (Some(Ok(c)), Pass::Step) => pair.case_step(c),
                (Some(Ok(c)), Pass::Fast) => pair.case_fast(c),
                (Some(Err(p)), _) => pair.program(p, pass),
                (None, _) => pair.master_reset(pass).map(|()| 0),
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
                        End::NotRun(t) | End::Scope(t) => {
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
        if !ended
            && let Err(End::Differ(t) | End::NotRun(t) | End::Scope(t)) = pair.check_all_memory()
        {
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
        let _ = writeln!(
            times,
            "pass {}: {:.1} s",
            pass.name(),
            tp.elapsed().as_secs_f64()
        );
        // The scope case runs last, in the last pass.
        if let (Some(sc), true, false) = (opts.scope_case, pi + 1 == passes.len(), ended) {
            let c = &cases::scope_cases()[scope_index(sc)];
            // A scope case runs after a master reset (`cases::scope_cases`).
            let r = pair.master_reset(pass).and_then(|()| {
                pair.expect_scope = expect_scope;
                match pass {
                    Pass::Step => pair.case_step(c),
                    Pass::Fast => pair.case_fast_scope(c),
                }
            });
            match r {
                Err(End::Scope(t)) => {
                    outcome.scope_ok = true;
                    let _ = writeln!(out, "SCOPE [{}] as expected: {t}", c.name);
                }
                Ok(_) => {
                    outcome.differ += 1;
                    let _ = writeln!(
                        out,
                        "DIFFER [{}] the case stays in the scope of R2d",
                        c.name
                    );
                }
                Err(End::Differ(t)) | Err(End::NotRun(t)) => {
                    outcome.differ += 1;
                    let _ = writeln!(
                        out,
                        "DIFFER [{}] not the expected end of the scope: {t}",
                        c.name
                    );
                }
            }
        }
    }
    let _ = writeln!(
        out,
        "ks10-pl cases: {} equal, {} differ, {} not run{}",
        outcome.equal,
        outcome.differ,
        outcome.not_run,
        match opts.scope_case {
            Some(_) if outcome.scope_ok => "; the scope case ends as expected",
            Some(_) => "; the scope case does NOT end as expected",
            None => "",
        }
    );
    let _ = writeln!(times, "session: {:.1} s", t0.elapsed().as_secs_f64());
    Ok(outcome)
}

impl<R: Regs> Pair<'_, R> {
    /// A scope case at full speed: the core must stop with CAUSE SCOPE and
    /// the expected bit. The model runs to the same microcycle, and must
    /// not leave the scope before it.
    fn case_fast_scope(&mut self, c: &Case) -> Step<u64> {
        self.actions(c)?;
        self.core_io.clear();
        let st = self.core.run(CASE_LIMIT).map_err(End::Differ)?;
        let st = self.answer_io(st, None)?;
        let (cycles, _) = self.core.counts();
        if st.cause != rm::status::cause::SCOPE {
            return Err(End::Differ(format!(
                "the core stops with {} at microcycle {cycles}, not SCOPE",
                cause_name(st.cause)
            )));
        }
        let mut before = self.last;
        let mut model_io = Vec::new();
        while self.last.cycles < cycles {
            before = self.last;
            let u = self.model_step()?;
            self.last = u;
            model_io.extend(IoEvent::of_model(&u));
            if self.last.cycles < cycles && in_scope(&u).is_err() {
                return Err(End::Differ(format!(
                    "the model leaves the scope at microcycle {}, the core at {cycles}",
                    u.cycles
                )));
            }
        }
        let u = self.last;
        if model_io != self.core_io {
            return Err(End::Differ(format!(
                "the I/O cycles of the run: {}",
                io_difference(&model_io, &self.core_io)
            )));
        }
        // The core ran the microcycles before the stop as the model did: the
        // entry of the trace of the microcycle before the stop (its record
        // gives the address of the word of the stop).
        let trace = self.core.trace();
        let n = self.history.len();
        if n >= 2 && trace.len() >= 2 {
            let (m, chain) = self.history[n - 2];
            let want = trace_entry(&m, chain);
            let got = trace[trace.len() - 2];
            if got != want {
                return Err(End::Differ(format!(
                    "the trace of microcycle {} before the scope stop: model {:08x?} core {got:08x?}",
                    m.cycles, want
                )));
            }
        }
        self.scope(&before, &u, &st)?;
        Ok(0)
    }
}

/// The first I/O cycle in which the model and the core differ.
fn io_difference(model: &[IoEvent], core: &[IoEvent]) -> String {
    let k = model.iter().zip(core).take_while(|(m, c)| m == c).count();
    let text = |e: Option<&IoEvent>| e.map_or("none".to_string(), IoEvent::text);
    format!(
        "I/O cycle {k} of {} of the model and {} of the core: model {}; core {}",
        model.len(),
        core.len(),
        text(model.get(k)),
        text(core.get(k))
    )
}

/// The entry of the trace of the microcycle `u` with the signature `chain`
/// after it (decision 23; ks10_sig).
fn trace_entry(u: &UCycle, chain: u32) -> [u32; 4] {
    [
        u.upc | u.sp << 12 | u.writes << 16 | u.csl << 20 | (u.e603 & 1) << 28,
        u.dp.get() as u32,
        (u.dp.get() >> 32) as u32 | u.mem_address << 4 | (u.e603 >> 1 & 0o17) << 26,
        chain,
    ]
}

/// The scope bits of the core that an event of the model in the microcycle
/// from `before` to `u` gives: bit 0 for a device event ([`in_scope`]), bit
/// 1 for the doorbell (APR flag 25 rises; ks10_ucycle.apr_flags bit 6).
fn model_scope(before: &UCycle, u: &UCycle) -> u32 {
    let device = if in_scope(u).is_err() { 0o1 } else { 0 };
    let doorbell = if u.apr_flags & !before.apr_flags & 0o100 != 0 {
        0o2
    } else {
        0
    };
    device | doorbell
}

fn scope_event(bit: u32) -> &'static str {
    match bit {
        0o1 => "device event",
        0o2 => "doorbell",
        _ => "event for this scope bit",
    }
}
