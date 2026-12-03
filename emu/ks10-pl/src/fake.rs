//! A model of block `ks10` (spec/regmap.toml, version 7) over a second
//! microcode-level model, for the unit tests of the driver and for
//! `ks10-pl dry-run`. It can flip one bit of one value at one microcycle,
//! so that a test shows that the check finds each kind of difference.
//!
//! Limits: the fake shares `plio::regmap` with the driver, so it cannot
//! find an error of the register map that both have; the Verilator model
//! of `ks10_sys` can. It runs a CTRL.RUN or CTRL.STEP at the write of CTRL,
//! of IO_REPLY_HI or of DEV_REPLY, so STATUS.RUNNING is always 0 when the
//! driver reads it. The model has MEM_WORDS words of main memory, as the
//! core (`session::new_model`).
//!
//! The waits for the PS: the model of the fake runs its own devices in
//! the microcycle. The fake then stops for each I/O cycle of the record
//! (the write first), and after the last one for a device stop that its
//! own registers give (decisions 42, 46 and 47): a rise of APR flag 25
//! (DOORBELL), a SPEC/NICOND word with STOP_TIME >= DEADLINE (DEADLINE),
//! or a SPEC/NICOND word with a pending hit of CTY_WATCH (CTY). So a PS
//! that writes a wrong DEADLINE, or writes it too late, makes the fake
//! stop at other words than the model of the session predicts. The write
//! of IO_REPLY_HI ends an I/O stop and DEV_REPLY a device stop; they do
//! not change the model, so the fake counts the answers (`replies`,
//! `dev_replies`) and those that differ from its model (`replies_differ`:
//! the word, LATCH, INT10 and BUS_REQ). While the fake waits, SIGNATURE
//! and TRACE end at the microcycle before the stop (decision 49), and the
//! writes of the table "Writes in a wait" of docs/pl-core.md are lost with
//! BAD_WRITE. CTRL.STOP and CTRL.HALT_NOW in a wait wait for the answer
//! and then stop the run. A CTRL.MASTER_RESET ends the wait of a read,
//! WRU or vector cycle; in the wait of a write and in DEV_WAIT it is lost.
//!
//! At a device stop, GUEST shows the communication words 32, 33 and 35 as
//! they were before the devices of the model wrote them, until DEV_REPLY.
//! A processor write of one of them in the microcycle of the stop is not
//! in that view; no case of the tests has one.
//!
//! A stop of the model of the fake (a cycle that it does not cover) gives
//! an IO_READ wait at the next microcycle with no request: the model of
//! the session stops in the same microcycle, as with the core.
//!
//! The time base (docs/pl-core.md, decisions 62, 63 and 68): the fake has
//! TICK_MODE, the five increment registers and the four staging registers
//! of the counters, with the write rules of the block: each is lost with
//! BAD_WRITE in a wait, an increment register also in WALL, and the write
//! of TIME_HI stores the four counters from the staged values, also old
//! ones. The counters are those of the time base of its model; in the
//! wait of an I/O write they are those before the microcycle, as STOP_TIME.
//! The fake runs only in device time and keeps TICK_MODE for a read. It
//! applies the increment registers to its model as the core does, without
//! a scale, at the next store, CTRL.RUN or CTRL.STEP. It counts in
//! `time_differ` what the block takes but the model cannot: a CTRL.RUN or
//! CTRL.STEP with TICK_MODE not DEVICE, an increment that is not that of
//! `Increment::new(Q, R, D)`, a store that `TimeBase::set` does not take,
//! and a run with a remainder at or above its new denominator.

use ks10_core_uop::alu::W40;
use ks10_core_uop::cram::{Microword, ram_mask};
use ks10_core_uop::machine::{CycleLog, PageEntry};
use ks10_core_uop::sig;
use ks10_core_uop::ucycle::{Stepper, UCycle};
use ks10_machine::time::{Increment, TimeBase};
use pdp10::{Half, W36};
use plio::Regs;
use plio::regmap::ks10 as rm;

use crate::core::Counters;
use crate::regs::{join_cram, join36, join40, split_cram, split36, split40};

/// The value that a fault changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A field of the record (`UCycle::raw` names, and `stack` and `r`).
    Field(&'static str),
    Stack(usize),
    R(usize),
    Signature,
    RamFile(usize),
    Guest(usize),
    /// An entry of the page table (PAGE_TABLE).
    PageTable(usize),
    /// IO_REQUEST, at the I/O stops of the microcycle `at`.
    IoRequest,
    /// STATUS.CAUSE at a stop in the microcycle `at`.
    Cause,
    /// The device stop of the microcycle `at` does not come.
    DeviceStop,
    /// The counters of the time base: TIME, TIME_REM, MSEC and MSEC_REM.
    Time,
    TimeRem,
    Msec,
    MsecRem,
}

/// One bit of `target`, flipped in what the fake reports: at microcycle
/// `at` only, or from microcycle `at` on if `persistent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub target: Target,
    pub at: u64,
    pub bit: u32,
    pub persistent: bool,
}

/// The fields of the record that a fault can flip.
pub const FIELDS: &[&str] = &[
    "cycles",
    "instructions",
    "upc",
    "sp",
    "q",
    "dp",
    "sc",
    "fe",
    "ir",
    "xr",
    "blocks",
    "vma",
    "vma_flags",
    "cycle",
    "mb",
    "flags",
    "apr_enables",
    "apr_flags",
    "pi",
    "bus",
    "writes",
    "ram_address",
    "mem_address",
    "ram_word",
    "csl",
    "latches",
    "e603",
];

fn flip(u: &mut UCycle, name: &str, bit: u32) {
    let b32 = 1u32 << bit;
    let b64 = 1u64 << bit;
    match name {
        "cycles" => u.cycles ^= b64,
        "instructions" => u.instructions ^= b64,
        "upc" => u.upc ^= b32,
        "sp" => u.sp ^= b32,
        "q" => u.q = W40::wrap(u.q.get() ^ b64),
        "dp" => u.dp = W36::wrap(u.dp.get() ^ b64),
        "sc" => u.sc ^= b32,
        "fe" => u.fe ^= b32,
        "ir" => u.ir ^= b32,
        "xr" => u.xr ^= b32,
        "blocks" => u.blocks ^= b32,
        "vma" => u.vma = W36::wrap(u.vma.get() ^ b64),
        "vma_flags" => u.vma_flags ^= b32,
        "cycle" => u.cycle ^= b32,
        "mb" => u.mb = W36::wrap(u.mb.get() ^ b64),
        "flags" => u.flags ^= b32,
        "apr_enables" => u.apr_enables = W36::wrap(u.apr_enables.get() ^ b64),
        "apr_flags" => u.apr_flags ^= b32,
        "pi" => u.pi = W36::wrap(u.pi.get() ^ b64),
        "bus" => u.bus ^= b32,
        "writes" => u.writes ^= b32,
        "ram_address" => u.ram_address ^= b32,
        "mem_address" => u.mem_address ^= b32,
        "ram_word" => u.ram_word = W36::wrap(u.ram_word.get() ^ b64),
        "csl" => u.csl ^= b32,
        "latches" => u.latches ^= b32,
        "e603" => u.e603 ^= b32,
        _ => {}
    }
}

/// An I/O cycle that waits for IO_REPLY: the cause, IO_REQUEST, IO_DATA,
/// and the answer of the model (the word and LATCH).
#[derive(Clone, Copy, Debug)]
struct IoStop {
    cause: u32,
    request: u32,
    data: W36,
    word: W36,
    latch: bool,
}

/// A wait for the PS: an I/O cycle, or a device stop with its cause.
#[derive(Clone, Copy, Debug)]
enum Wait {
    Io(IoStop),
    Dev(u32),
}

impl Wait {
    fn cause(&self) -> u32 {
        match self {
            Wait::Io(s) => s.cause,
            Wait::Dev(c) => *c,
        }
    }
}

/// The device conditions of the last microcycle, which apply after its
/// I/O stops (decision 48).
#[derive(Clone, Copy, Debug)]
struct Word {
    t0: u64,
    nicond: bool,
    doorbell: bool,
}

/// The model of the register block.
pub struct FakeKs10 {
    s: Stepper,
    fill: W40,
    log: CycleLog,
    cram: Vec<u128>,
    status_cause: u32,
    bad_write: bool,
    fresh: bool,
    run_limit: u32,
    mem_wait: u32,
    irq_en: u32,
    stage: u32,
    cram_st: [u32; 3],
    hold: [u32; 6],
    signature: u32,
    trace: Vec<[u32; 4]>,
    ptr: usize,
    /// The entry of the trace of the last microcycle, while it waits.
    entry: Option<UCycle>,
    run_clocks: u64,
    fault: Option<Fault>,
    /// The microcycles of the model so far, for a fault.
    cycles: u64,
    /// The waits of the last microcycle for the PS, in order.
    waits: std::collections::VecDeque<Wait>,
    /// The device conditions of the last microcycle, until its device
    /// stop is decided.
    word: Option<Word>,
    /// The cause of a stop condition of that microcycle, after its waits.
    after_io: Option<u32>,
    /// The run of the waits: the microcycles of a CTRL.RUN so far, or
    /// `None` in a CTRL.STEP.
    io_run: Option<u64>,
    reply_lo: u32,
    /// CTRL.STOP and CTRL.HALT_NOW of a wait, which wait for the answer.
    stop_req: bool,
    halt_now_req: bool,
    /// The last microcycle ended an instruction (SPEC/NICOND).
    nicond: bool,
    /// The device side: BUS_REQ, DEADLINE (with the staged _LO),
    /// CTY_WATCH and the pending hit of the watch.
    bus_req: u32,
    deadline: u64,
    deadline_lo: u32,
    cty_watch: u32,
    hit: bool,
    /// STOP_TIME, and INSTRUCTIONS before the last microcycle.
    stop_time: u64,
    count_before: u64,
    /// The model stopped: the fake waits as for a read at the next
    /// microcycle.
    model_stopped: bool,
    /// The record of the last microcycle.
    last: UCycle,
    /// The communication words 32, 33 and 35 before the last microcycle,
    /// and those of them that a device of the model wrote in it: until
    /// DEV_REPLY, GUEST shows the words before the devices, as the guest
    /// memory of the core does at a device stop.
    words_before: [W36; 3],
    overlay: Vec<(usize, W36)>,
    /// The answers of IO_REPLY that end an I/O stop.
    pub replies: u64,
    /// The answers of DEV_REPLY that end a device stop.
    pub dev_replies: u64,
    /// The answers of IO_REPLY or DEV_REPLY that differ from those of the
    /// model.
    pub replies_differ: u64,
    /// TICK_MODE.MODE.
    tick_mode: u32,
    /// INC_Q, INC_RD, INC_A, INC_B and INC_M, and a write of one of them
    /// since the model took them.
    inc: [u32; 5],
    inc_new: bool,
    /// The staging registers of MSEC, MSEC_REM, TIME_REM and TIME_LO.
    tstage: [u32; 4],
    /// The time base of the model before the last microcycle.
    time_before: TimeBase,
    /// The values of the time base that the block takes and the model
    /// cannot (see the header). The tests of the driver require 0.
    pub time_differ: u64,
}

/// The increment registers, in the order of their offsets, with their
/// fields.
const INC_REGS: [(plio::Reg, u32); 5] = [
    (rm::INC_Q, rm::inc_q::Q.mask()),
    (rm::INC_RD, rm::inc_rd::R.mask() | rm::inc_rd::D.mask()),
    (rm::INC_A, rm::inc_a::A.mask()),
    (rm::INC_B, rm::inc_b::B.mask()),
    (rm::INC_M, rm::inc_m::M.mask()),
];

/// The staging registers of the counters, with their fields.
const STAGED_REGS: [(plio::Reg, u32); 4] = [
    (rm::MSEC, rm::msec::COUNT.mask()),
    (rm::MSEC_REM, rm::msec_rem::REMAINDER.mask()),
    (rm::TIME_REM, rm::time_rem::REMAINDER.mask()),
    (rm::TIME_LO, u32::MAX),
];

const MEM_WORDS: usize = rm::MEM_WORDS.reset as usize;
/// The communication words of the CTY service (words 32, 33 and 35).
const CTY_WORDS: [usize; 3] = [0o32, 0o33, 0o35];
const CYCLE_CLOCKS: u32 = 3;

impl FakeKs10 {
    /// The block at power on, with the fill `fill` and the ITS microcode.
    pub fn new(fill: W40) -> Self {
        let mut m = crate::session::new_model(fill, None);
        let mask = ram_mask();
        let cram: Vec<u128> = m.cram().iter().map(|w| w.bits() & mask).collect();
        let words: Vec<Microword> = cram.iter().map(|&b| Microword::from_bits(b)).collect();
        m.load_cram(&words);
        FakeKs10 {
            s: Stepper::new(m),
            fill,
            log: CycleLog::default(),
            cram,
            status_cause: 0,
            bad_write: false,
            fresh: true,
            run_limit: 0,
            mem_wait: 0,
            irq_en: 0,
            stage: 0,
            cram_st: [0; 3],
            hold: [0; 6],
            signature: 0,
            trace: vec![[0; 4]; 1024],
            ptr: 0,
            entry: None,
            run_clocks: 0,
            fault: None,
            cycles: 0,
            waits: Default::default(),
            word: None,
            after_io: None,
            io_run: None,
            reply_lo: 0,
            stop_req: false,
            halt_now_req: false,
            nicond: false,
            bus_req: 0,
            deadline: u64::MAX,
            deadline_lo: u32::MAX,
            cty_watch: 0,
            hit: false,
            stop_time: 0,
            count_before: 0,
            model_stopped: false,
            last: UCycle::default(),
            words_before: [W36::ZERO; 3],
            overlay: Vec::new(),
            replies: 0,
            dev_replies: 0,
            replies_differ: 0,
            tick_mode: rm::tick_mode::MODE.get(rm::TICK_MODE.reset),
            inc: INC_REGS.map(|(r, _)| r.reset),
            inc_new: false,
            tstage: [0; 4],
            time_before: TimeBase::default(),
            time_differ: 0,
        }
    }

    /// The block with a fault.
    pub fn with_fault(fill: W40, fault: Fault) -> Self {
        let mut f = Self::new(fill);
        f.fault = Some(fault);
        f
    }

    fn active(&self, t: Target) -> Option<u32> {
        let f = self.fault?;
        let on = if f.persistent {
            self.cycles >= f.at
        } else {
            self.cycles == f.at
        };
        (on && f.target == t).then_some(f.bit)
    }

    /// The state of the machine after the last microcycle, with the fault.
    fn record(&self) -> UCycle {
        let mut u = UCycle::of(self.s.machine(), &self.log, 0);
        for name in FIELDS {
            if let Some(b) = self.active(Target::Field(name)) {
                flip(&mut u, name, b);
            }
        }
        for k in 0..16 {
            if let Some(b) = self.active(Target::Stack(k)) {
                u.stack[k] ^= 1 << b;
            }
            if let Some(b) = self.active(Target::R(k)) {
                u.r[k] = W40::wrap(u.r[k].get() ^ 1 << b);
            }
        }
        u
    }

    /// The state as the core reports it. A write waits before the edge of
    /// its microcycle: the counts do not have that microcycle yet. (The
    /// other state is that after it.)
    fn reported(&self) -> UCycle {
        let mut u = self.record();
        if let Some(Wait::Io(s)) = self.waits.front()
            && s.cause == rm::status::cause::IO_WRITE
        {
            u.cycles -= 1;
            u.instructions = self.count_before;
        }
        if self.model_stopped {
            u.cycles += 1;
        }
        u
    }

    fn reported_signature(&self) -> u32 {
        match self.active(Target::Signature) {
            Some(b) => self.signature ^ 1 << b,
            None => self.signature,
        }
    }

    /// The counters as the core reports them: before the last microcycle
    /// in the wait of an I/O write, with the fault.
    fn reported_time(&self) -> Counters {
        let mut c = Counters::of(if self.write_wait() {
            &self.time_before
        } else {
            &self.s.machine().time
        });
        for (t, v) in [
            (Target::Time, &mut c.time),
            (Target::TimeRem, &mut c.time_rem),
            (Target::Msec, &mut c.msec),
            (Target::MsecRem, &mut c.msec_rem),
        ] {
            if let Some(b) = self.active(t) {
                *v ^= 1 << b;
            }
        }
        c
    }

    /// The increment of the registers to the model, as the core takes it:
    /// no scale. With `check`, the counters must be in the range of the
    /// new increment (a run, not a store, follows).
    fn take_increment(&mut self, check: bool) {
        if !std::mem::take(&mut self.inc_new) {
            return;
        }
        let [q, rd, a, b, m] = self.inc.map(u64::from);
        let (r, d) = (
            u64::from(rm::inc_rd::R.get(rd as u32)),
            u64::from(rm::inc_rd::D.get(rd as u32)),
        );
        let inc = match Increment::new(q, r, d) {
            Ok(i) if i.msec_parts() == (a, b, m) => i,
            _ => {
                self.time_differ += 1;
                return;
            }
        };
        let t = &mut self.s.machine_mut().time;
        let c = Counters::of(t);
        t.inc = inc;
        if check && t.set(c.time, c.time_rem, c.msec, c.msec_rem).is_err() {
            self.time_differ += 1;
            let _ = t.set(c.time, 0, c.msec, 0);
        }
    }

    /// The write of TIME_HI: the store of the four counters from the
    /// staging registers and `hi`.
    fn store_time(&mut self, hi: u32) {
        self.take_increment(false);
        let [msec, msec_rem, rem, lo] = self.tstage.map(u64::from);
        let ns = u64::from(hi) << 32 | lo;
        if self
            .s
            .machine_mut()
            .time
            .set(ns, rem, msec, msec_rem)
            .is_err()
        {
            self.time_differ += 1;
        }
    }

    /// The time base at a CTRL.RUN or CTRL.STEP: the fake runs in DEVICE
    /// only.
    fn time_at_start(&mut self) {
        if self.tick_mode != rm::tick_mode::mode::DEVICE {
            self.time_differ += 1;
        }
        self.take_increment(true);
    }

    /// The record of the last microcycle goes into SIGNATURE and TRACE
    /// (decision 49: after its last wait).
    fn commit(&mut self) {
        let Some(r) = self.entry.take() else {
            return;
        };
        self.signature = sig::next(self.signature, &r);
        self.trace[self.ptr] = crate::session::trace_entry(&r, self.signature);
        self.ptr = (self.ptr + 1) % 1024;
    }

    /// One microcycle. The cause of a stop condition of it, if any; a wait
    /// first (`waits`, `after_io`).
    fn step_one(&mut self) -> Option<u32> {
        use rm::status::cause;
        let m = self.s.machine();
        let halt_before = m.csl.halt_loop;
        let flags_before = m.apr_flags;
        let t0 = m.now();
        self.time_before = m.time;
        let count_before = m.instructions;
        self.words_before = CTY_WORDS.map(|a| self.s.examine(a).unwrap_or(W36::ZERO));
        self.overlay.clear();
        let u = match self.s.step() {
            Ok(u) => u,
            Err(_) => {
                // A stop of the model: the fake cannot go on.
                self.model_stopped = true;
                self.stop_time = t0;
                let w = IoStop {
                    cause: cause::IO_READ,
                    request: 0,
                    data: W36::ZERO,
                    word: W36::ZERO,
                    latch: false,
                };
                self.waits = [Wait::Io(w)].into();
                self.after_io = None;
                return Some(cause::IO_READ);
            }
        };
        self.cycles = u.cycles;
        self.stop_time = t0;
        self.count_before = count_before;
        self.nicond = u.instructions != count_before;
        self.log = self.s.machine().log;
        self.last = u;
        self.run_clocks += u64::from(CYCLE_CLOCKS + 1);
        self.entry = Some(self.record());
        let w = self.cty_watch;
        if w & rm::cty_watch::ENABLE.mask() != 0
            && u.writes & 2 != 0
            && u.mem_address == w & rm::cty_watch::ADDRESS.mask()
        {
            self.hit = true;
        }
        self.word = Some(Word {
            t0,
            nicond: self.nicond,
            doorbell: u.apr_flags as u8 & !flags_before & 0o100 != 0,
        });
        let end = (u.csl & 0o200 != 0 && !halt_before).then_some(cause::HALT);
        self.waits = io_stops(&u).into_iter().map(Wait::Io).collect();
        if self.waits.is_empty() {
            self.device_stop();
        }
        match self.waits.front() {
            Some(w) => {
                self.after_io = end;
                Some(w.cause())
            }
            None => {
                self.commit();
                end
            }
        }
    }

    /// The device stop of the last microcycle, after its I/O stops, from
    /// the registers DEADLINE and CTY_WATCH and the doorbell.
    fn device_stop(&mut self) {
        use rm::status::cause;
        let Some(w) = self.word.take() else {
            return;
        };
        if self.active(Target::DeviceStop).is_some() {
            return;
        }
        let c = if w.doorbell {
            cause::DOORBELL
        } else if w.nicond && w.t0 >= self.deadline {
            cause::DEADLINE
        } else if w.nicond && self.hit {
            cause::CTY
        } else {
            return;
        };
        if w.nicond {
            self.hit = false;
        }
        for &(a, _) in self.s.device_writes() {
            if let Some(k) = CTY_WORDS.iter().position(|&c| c == a as usize) {
                self.overlay.push((CTY_WORDS[k], self.words_before[k]));
            }
        }
        self.waits.push_back(Wait::Dev(c));
    }

    /// A waiting STOP or HALT_NOW stops the run after the last microcycle.
    fn op_stop(&self) -> bool {
        self.halt_now_req || (self.stop_req && (self.nicond || self.s.machine().csl.halt_loop))
    }

    /// The end of a run with cause `c`: the requests of the run go.
    fn end(&mut self, c: u32) -> u32 {
        self.stop_req = false;
        self.halt_now_req = false;
        c
    }

    /// The microcycles of a CTRL.RUN from `n` on: the cause of its stop.
    /// After a microcycle, LIMIT comes before OPERATOR (STATUS.CAUSE).
    fn run_from(&mut self, mut n: u64) -> u32 {
        use rm::status::cause;
        loop {
            if self.run_limit != 0 && n >= u64::from(self.run_limit) {
                return self.end(cause::LIMIT);
            }
            if self.op_stop() {
                return self.end(cause::OPERATOR);
            }
            let c = self.step_one();
            n += 1;
            if !self.waits.is_empty() {
                self.io_run = Some(n);
            }
            match c {
                // A wait keeps the requests until its answer.
                Some(c) if !self.waits.is_empty() => return c,
                Some(c) => return self.end(c),
                None => {}
            }
        }
    }

    /// The end of a wait: the next wait of the microcycle, or its device
    /// stop, or the stop or the run after it.
    fn after_wait(&mut self) {
        use rm::status::cause;
        if self.waits.is_empty() {
            self.device_stop();
        }
        if let Some(w) = self.waits.front() {
            self.status_cause = w.cause();
            return;
        }
        self.commit();
        self.status_cause = match (self.after_io.take(), self.io_run.take()) {
            (Some(c), _) => self.end(c),
            (None, None) if self.op_stop() => self.end(cause::OPERATOR),
            (None, None) => self.end(cause::STEP),
            (None, Some(n)) => self.run_from(n),
        };
    }

    /// The write of IO_REPLY_HI: the end of the I/O stop.
    fn reply(&mut self, hi: u32) {
        use rm::status::cause;
        let Some(Wait::Io(s)) = self.waits.front().copied() else {
            self.bad_write = true;
            return;
        };
        if self.model_stopped {
            // The fake has no microcycle to go on with.
            self.bad_write = true;
            return;
        }
        self.waits.pop_front();
        self.replies += 1;
        let latch = rm::io_reply_hi::LATCH.get(hi) != 0;
        let word = join36(self.reply_lo, hi);
        let last_io = !matches!(self.waits.front(), Some(Wait::Io(_)));
        if latch != s.latch
            || (s.cause != cause::IO_WRITE && word != s.word)
            || (last_io && self.bus_req != self.last.io_bus_req)
        {
            self.replies_differ += 1;
        }
        self.after_wait();
    }

    /// The write of DEV_REPLY: the end of the device stop. The model of
    /// the fake has run its devices; INT10 must be its INT 10.
    fn dev_reply(&mut self, v: u32) {
        let Some(Wait::Dev(_)) = self.waits.front() else {
            self.bad_write = true;
            return;
        };
        self.waits.pop_front();
        self.overlay.clear();
        self.dev_replies += 1;
        let int10 = rm::dev_reply::INT10.get(v);
        if int10 != self.last.events & 1 || self.bus_req != self.last.bus_req {
            self.replies_differ += 1;
        }
        self.after_wait();
    }

    fn start(&mut self) {
        self.end(0);
        self.fresh = false;
        self.bad_write = false;
    }

    fn write_wait(&self) -> bool {
        matches!(self.waits.front(), Some(Wait::Io(s)) if s.cause == rm::status::cause::IO_WRITE)
    }

    fn ctrl(&mut self, v: u32) {
        use rm::status::cause;
        let waiting = !self.waits.is_empty();
        let dev_wait = matches!(self.waits.front(), Some(Wait::Dev(_)));
        if waiting {
            self.stop_req |= rm::ctrl::STOP.get(v) != 0;
            self.halt_now_req |= rm::ctrl::HALT_NOW.get(v) != 0;
        }
        let tick = rm::ctrl::TICK.get(v) != 0;
        let reset = rm::ctrl::MASTER_RESET.get(v) != 0;
        // TICK is lost in each wait; MASTER_RESET in the wait of a write
        // and in DEV_WAIT (the table "Writes in a wait").
        if (tick && waiting) || (reset && (self.write_wait() || dev_wait)) {
            self.bad_write = true;
        } else {
            if tick {
                self.fresh = false;
                self.s.millisecond();
            }
            if reset {
                self.fresh = false;
                self.s.machine_mut().ctrl_master_reset();
                self.s.clear_stop();
                self.model_stopped = false;
                // The end of the wait of a read, WRU or vector cycle: the
                // microcycle goes into SIGNATURE; CAUSE keeps its value.
                self.commit();
                self.waits.clear();
                self.word = None;
                self.after_io = None;
                self.io_run = None;
                self.bus_req = 0;
                self.hit = false;
                self.end(0);
            }
        }
        let run = rm::ctrl::STEP.get(v) != 0 || rm::ctrl::RUN.get(v) != 0;
        if run && !self.waits.is_empty() {
            // CTRL.RUN and CTRL.STEP are lost while the core waits.
            self.bad_write = true;
        } else if rm::ctrl::STEP.get(v) != 0 {
            self.time_at_start();
            self.start();
            self.io_run = None;
            self.status_cause = self.step_one().unwrap_or(cause::STEP);
        } else if rm::ctrl::RUN.get(v) != 0 {
            self.time_at_start();
            self.start();
            self.status_cause = self.run_from(0);
        }
    }

    fn status(&self) -> u32 {
        use rm::status as s;
        let r = self.reported();
        let mut v = 0;
        let mut put = |f: plio::Field, x: u32| v = f.put(v, x).unwrap_or(v);
        put(s::HALT_LOOP, r.csl >> 7 & 1);
        put(s::QUEUE_EMPTY, 1);
        put(s::BAD_WRITE, u32::from(self.bad_write));
        put(s::FRESH, u32::from(self.fresh));
        put(
            s::IO_WAIT,
            u32::from(matches!(self.waits.front(), Some(Wait::Io(_)))),
        );
        put(
            s::DEV_WAIT,
            u32::from(matches!(self.waits.front(), Some(Wait::Dev(_)))),
        );
        let c = self.status_cause ^ self.active(Target::Cause).map_or(0, |b| 1 << b);
        put(s::CAUSE, c);
        v
    }

    fn mem_index(off: usize, m: plio::Mem) -> Option<usize> {
        (off >= m.offset && off < m.offset + 4 * m.depth).then(|| (off - m.offset) / 4)
    }

    fn read(&mut self, off: usize) -> u32 {
        let r = self.reported();
        let pair = |w: W36, hi: bool| if hi { split36(w).1 } else { split36(w).0 };
        if let Some(k) = Self::mem_index(off, rm::GUEST) {
            let a = k / 2;
            let mut w = self.s.examine(a).unwrap_or(W36::ZERO);
            if let Some(&(_, v)) = self.overlay.iter().find(|o| o.0 == a) {
                w = v;
            }
            if let Some(b) = self.active(Target::Guest(a)) {
                w = W36::wrap(w.get() ^ 1 << b);
            }
            return if a < MEM_WORDS {
                pair(w, k % 2 == 1)
            } else {
                0
            };
        }
        if let Some(k) = Self::mem_index(off, rm::PAGE_TABLE) {
            let mut v = u32::from(self.s.machine().page_table[k].value());
            if let Some(b) = self.active(Target::PageTable(k)) {
                v ^= 1 << b;
            }
            return v;
        }
        if let Some(k) = Self::mem_index(off, rm::TRACE) {
            return self.trace[(self.ptr + k / 4) % 1024][k % 4];
        }
        if let Some(k) = Self::mem_index(off, rm::CRAM) {
            return split_cram(self.cram[k / 4])[k % 4];
        }
        if let Some(k) = Self::mem_index(off, rm::RAM_FILE) {
            let a = k / 2;
            let mut w = self.s.machine().ram_file[a];
            if let Some(b) = self.active(Target::RamFile(a)) {
                w = W36::wrap(w.get() ^ 1 << b);
            }
            return pair(w, k % 2 == 1);
        }
        if let Some(k) = Self::mem_index(off, rm::DROM) {
            return pair(W36::wrap(self.s.machine().drom[k / 2]), k % 2 == 1);
        }
        if let Some(k) = Self::mem_index(off, rm::STACK) {
            return r.stack[k];
        }
        if let Some(k) = Self::mem_index(off, rm::ALU_REGS) {
            let v = match k / 2 {
                n @ 0..16 => r.r[n],
                16 => r.q,
                _ => W40::ZERO,
            };
            return if k % 2 == 1 {
                split40(v).1
            } else {
                split40(v).0
            };
        }
        let lo64 = |v: u64, hold: &mut u32| {
            *hold = (v >> 32) as u32;
            v as u32
        };
        let io = match self.waits.front() {
            Some(Wait::Io(s)) => Some(*s),
            _ => None,
        };
        if let Some(k) = INC_REGS.iter().position(|(r, _)| r.offset == off) {
            return self.inc[k];
        }
        let time = self.reported_time();
        match off {
            o if o == rm::ID.offset => rm::ID_VALUE,
            o if o == rm::VERSION.offset => rm::VERSION_VALUE,
            o if o == rm::CAPS.offset => {
                rm::caps::CYCLE_CLOCKS.mask() & CYCLE_CLOCKS << rm::caps::CYCLE_CLOCKS.lsb
                    | rm::caps::MEM_BRAM.mask()
                    | 100
            }
            o if o == rm::IRQ_EN.offset => self.irq_en,
            o if o == rm::FILL_LO.offset => self.fill.get() as u32,
            o if o == rm::FILL_HI.offset => (self.fill.get() >> 32) as u32,
            o if o == rm::RUN_LIMIT.offset => self.run_limit,
            o if o == rm::MEM_WAIT.offset => self.mem_wait,
            o if o == rm::FLAGS.offset => r.flags,
            o if o == rm::SIGNATURE.offset => self.reported_signature(),
            o if o == rm::STATUS.offset => self.status(),
            o if o == rm::STOP_TIME_LO.offset => lo64(self.stop_time, &mut self.hold[4]),
            o if o == rm::STOP_TIME_HI.offset => self.hold[4],
            o if o == rm::INSTRUCTIONS_LO.offset => lo64(r.instructions, &mut self.hold[2]),
            o if o == rm::INSTRUCTIONS_HI.offset => self.hold[2],
            o if o == rm::CSL.offset => r.csl & 0o177,
            o if o == rm::BUS_REQ.offset => self.bus_req,
            o if o == rm::DEADLINE_LO.offset => self.deadline as u32,
            o if o == rm::DEADLINE_HI.offset => (self.deadline >> 32) as u32,
            o if o == rm::CTY_WATCH.offset => self.cty_watch,
            o if o == rm::MICROCYCLES_LO.offset => lo64(r.cycles, &mut self.hold[0]),
            o if o == rm::MICROCYCLES_HI.offset => self.hold[0],
            o if o == rm::RUN_CLOCKS_LO.offset => lo64(self.run_clocks, &mut self.hold[3]),
            o if o == rm::RUN_CLOCKS_HI.offset => self.hold[3],
            o if o == rm::MEM_WORDS.offset => MEM_WORDS as u32,
            o if o == rm::S_UPC.offset => r.upc | r.sp << 16,
            o if o == rm::S_DP_LO.offset => pair(r.dp, false),
            o if o == rm::S_DP_HI.offset => pair(r.dp, true),
            o if o == rm::S_SC_FE.offset => r.sc | r.fe << 16,
            o if o == rm::S_IR_XR.offset => r.ir | r.xr << 16 | r.blocks << 24,
            o if o == rm::S_VMA_LO.offset => pair(r.vma, false),
            o if o == rm::S_VMA_HI.offset => pair(r.vma, true),
            o if o == rm::S_VMA_CYCLE.offset => r.vma_flags | r.cycle << 16,
            o if o == rm::S_MB_LO.offset => pair(r.mb, false),
            o if o == rm::S_MB_HI.offset => pair(r.mb, true),
            o if o == rm::S_APR_EN_LO.offset => pair(r.apr_enables, false),
            o if o == rm::S_APR_EN_HI.offset => pair(r.apr_enables, true),
            o if o == rm::S_APR.offset => r.apr_flags | (r.e603 & 0o37) << 8,
            o if o == rm::S_PI_LO.offset => pair(r.pi, false),
            o if o == rm::S_PI_HI.offset => pair(r.pi, true),
            o if o == rm::S_LOG.offset => r.writes | r.ram_address << 16,
            o if o == rm::S_MEM_ADDRESS.offset => r.mem_address,
            o if o == rm::S_RAM_WORD_LO.offset => pair(r.ram_word, false),
            o if o == rm::S_RAM_WORD_HI.offset => pair(r.ram_word, true),
            o if o == rm::S_LATCHES.offset => r.latches,
            o if o == rm::S_BUS.offset => r.bus,
            o if o == rm::IO_REQUEST.offset => {
                let v = io.map_or(0, |s| s.request);
                v ^ self.active(Target::IoRequest).map_or(0, |b| 1 << b)
            }
            o if o == rm::IO_DATA_LO.offset => pair(io.map_or(W36::ZERO, |s| s.data), false),
            o if o == rm::IO_DATA_HI.offset => pair(io.map_or(W36::ZERO, |s| s.data), true),
            o if o == rm::TICK_MODE.offset => self.tick_mode,
            o if o == rm::MSEC.offset => time.msec as u32 & rm::msec::COUNT.mask(),
            o if o == rm::MSEC_REM.offset => time.msec_rem as u32 & rm::msec_rem::REMAINDER.mask(),
            o if o == rm::TIME_REM.offset => time.time_rem as u32 & rm::time_rem::REMAINDER.mask(),
            o if o == rm::TIME_LO.offset => lo64(time.time, &mut self.hold[5]),
            o if o == rm::TIME_HI.offset => self.hold[5],
            _ => 0,
        }
    }

    fn write(&mut self, off: usize, v: u32) {
        let waiting = !self.waits.is_empty();
        // A write of the state in a wait is lost (decision 48).
        let state = |fake: &mut Self| {
            if waiting {
                fake.bad_write = true;
                false
            } else {
                fake.fresh = false;
                true
            }
        };
        if let Some(k) = Self::mem_index(off, rm::GUEST) {
            if k % 2 == 0 {
                self.stage = v;
            } else if self.write_wait() {
                self.bad_write = true;
            } else if k / 2 < MEM_WORDS {
                self.fresh = false;
                self.overlay.retain(|o| o.0 != k / 2);
                self.s.deposit(k / 2, join36(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::PAGE_TABLE) {
            if state(self) {
                self.s.machine_mut().page_table[k] = PageEntry::of_value((v & 0o37777) as u16);
            }
        } else if let Some(k) = Self::mem_index(off, rm::RAM_FILE) {
            if k % 2 == 0 {
                self.stage = v;
            } else if state(self) {
                self.s.set_ram_file(k / 2, join36(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::ALU_REGS) {
            if k % 2 == 0 {
                self.stage = v;
            } else if k / 2 <= 16 && state(self) {
                self.s.set_alu(k / 2, join40(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::CRAM) {
            if k % 4 < 3 {
                self.cram_st[k % 4] = v;
            } else if state(self) {
                let st = self.cram_st;
                let bits = join_cram([st[0], st[1], st[2], v]) & ram_mask();
                self.cram[k / 4] = bits;
                let words: Vec<Microword> =
                    self.cram.iter().map(|&b| Microword::from_bits(b)).collect();
                self.s.machine_mut().load_cram(&words);
            }
        } else if off == rm::CTRL.offset {
            self.ctrl(v);
        } else if off == rm::IO_REPLY_LO.offset {
            self.reply_lo = v;
        } else if off == rm::IO_REPLY_HI.offset {
            self.reply(v);
        } else if off == rm::DEV_REPLY.offset {
            self.dev_reply(v);
        } else if off == rm::BUS_REQ.offset {
            self.bus_req = v & rm::bus_req::LINES.mask();
        } else if off == rm::DEADLINE_LO.offset {
            self.deadline_lo = v;
        } else if off == rm::DEADLINE_HI.offset {
            self.deadline = u64::from(v) << 32 | u64::from(self.deadline_lo);
        } else if off == rm::CTY_WATCH.offset {
            self.cty_watch = v & (rm::cty_watch::ENABLE.mask() | rm::cty_watch::ADDRESS.mask());
        } else if off == rm::IRQ_EN.offset {
            self.irq_en = v & 1;
        } else if off == rm::RUN_LIMIT.offset || off == rm::MEM_WAIT.offset {
            if waiting {
                self.bad_write = true;
            } else if off == rm::RUN_LIMIT.offset {
                self.run_limit = v;
            } else {
                self.mem_wait = v & 0xF;
            }
        } else if off == rm::FLAGS.offset {
            if state(self) && !self.s.set_flags(Half::wrap(u64::from(v & 0o777777))) {
                self.bad_write = true;
            }
        } else if off == rm::CSL.offset {
            if state(self) {
                self.s.set_console(v & 0o177);
            }
        } else if off == rm::TICK_MODE.offset {
            if state(self) {
                self.tick_mode = rm::tick_mode::MODE.get(v);
            }
        } else if let Some(k) = INC_REGS.iter().position(|(r, _)| r.offset == off) {
            // Lost in a wait and in WALL (decision 63).
            if waiting || self.tick_mode == rm::tick_mode::mode::WALL {
                self.bad_write = true;
            } else {
                self.fresh = false;
                self.inc[k] = v & INC_REGS[k].1;
                self.inc_new = true;
            }
        } else if let Some(k) = STAGED_REGS.iter().position(|(r, _)| r.offset == off) {
            // A staging register: lost in a wait; FRESH stays.
            if waiting {
                self.bad_write = true;
            } else {
                self.tstage[k] = v & STAGED_REGS[k].1;
            }
        } else if off == rm::TIME_HI.offset && state(self) {
            self.store_time(v);
        }
    }
}

/// The I/O stops of the record `u`: the write first, then a read, WRU or
/// vector cycle (`ks10_ucycle.io`).
fn io_stops(u: &UCycle) -> std::collections::VecDeque<IoStop> {
    use rm::io_request as f;
    use rm::status::cause;
    let bit = |n: u32| u.io >> n & 1;
    let put = |v: u32, fd: plio::Field, x: u32| fd.put(v, x).unwrap_or(v);
    let mut v = std::collections::VecDeque::new();
    if bit(16) != 0 {
        let mut r = put(0, f::ADDRESS, u.io_write_address);
        r = put(r, f::BYTE, bit(17));
        r = put(r, f::WRITE, 1);
        v.push_back(IoStop {
            cause: cause::IO_WRITE,
            request: r,
            data: u.io_data,
            word: W36::ZERO,
            latch: bit(18) != 0,
        });
    }
    if bit(0) != 0 {
        let mut r = put(0, f::ADDRESS, u.io_address);
        r = put(r, f::BYTE, bit(3));
        r = put(r, f::LEVEL, u.io >> 4 & 7);
        r = put(r, f::WRU, bit(1));
        r = put(r, f::VECTOR, bit(2));
        let c = if bit(1) != 0 {
            cause::WRU
        } else if bit(2) != 0 {
            cause::VECTOR
        } else {
            cause::IO_READ
        };
        v.push_back(IoStop {
            cause: c,
            request: r,
            data: W36::ZERO,
            word: u.io_word,
            latch: bit(8) != 0,
        });
    }
    v
}

impl Regs for FakeKs10 {
    fn read32(&mut self, off: usize) -> u32 {
        self.read(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        self.write(off, value)
    }
}
