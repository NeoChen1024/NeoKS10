//! A model of block `ks10` (spec/regmap.toml, version 5) over a second
//! microcode-level model, for the unit tests of the driver and for
//! `ks10-pl dry-run`. It can flip one bit of one value at one microcycle,
//! so that a test shows that the check finds each kind of difference.
//!
//! Limits: the fake shares `plio::regmap` with the driver, so it cannot
//! find an error of the register map that both have; the Verilator model
//! of `ks10_sys` can. It runs a CTRL.RUN or CTRL.STEP at the write of CTRL,
//! so STATUS.RUNNING is always 0 when the driver reads it. Its scope bit 1
//! comes from the record of the model (the doorbell); a fault can add a
//! scope bit. The model has MEM_WORDS words of main memory, as the core
//! (`session::new_model`).
//!
//! The I/O cycles: the model of the fake answers them with its own
//! devices in the microcycle. The fake then stops for each of them (the
//! write first) with the request of the record, and the write of
//! IO_REPLY_HI ends each stop; the answer of the driver does not change the
//! model, so the fake counts the answers (`replies`) and those that differ
//! from the answers of its model (`replies_differ`). As in the block, a
//! CTRL.STOP or CTRL.HALT_NOW in an I/O stop waits for the answer and then
//! stops the run. A CTRL.MASTER_RESET ends the stop of a read, WRU or
//! vector cycle and clears these requests; in the stop of a write it is
//! lost, as CTRL.TICK, and sets BAD_WRITE.

use ks10_core_uop::alu::W40;
use ks10_core_uop::cram::{Microword, ram_mask};
use ks10_core_uop::machine::{CycleLog, PageEntry};
use ks10_core_uop::sig;
use ks10_core_uop::ucycle::{Stepper, UCycle};
use pdp10::{Half, W36};
use plio::Regs;
use plio::regmap::ks10 as rm;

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
    /// A scope bit of the core that no event of the model gives.
    Scope,
    /// IO_REQUEST, at the I/O stops of the microcycle `at`.
    IoRequest,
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

/// The model of the register block.
pub struct FakeKs10 {
    s: Stepper,
    fill: W40,
    log: CycleLog,
    cram: Vec<u128>,
    status_cause: u32,
    bad_write: bool,
    fresh: bool,
    scope: u32,
    run_limit: u32,
    mem_wait: u32,
    irq_en: u32,
    stage: u32,
    cram_st: [u32; 3],
    hold: [u32; 4],
    signature: u32,
    trace: Vec<[u32; 4]>,
    ptr: usize,
    run_clocks: u64,
    fault: Option<Fault>,
    /// The microcycles of the model so far, for a fault.
    cycles: u64,
    /// The I/O cycles of the last microcycle that wait for IO_REPLY.
    io_stops: std::collections::VecDeque<IoStop>,
    /// The cause of a stop condition of that microcycle, after its I/O.
    after_io: Option<u32>,
    /// The run of the I/O stops: the microcycles of a CTRL.RUN so far, or
    /// `None` in a CTRL.STEP.
    io_run: Option<u64>,
    reply_lo: u32,
    /// CTRL.STOP and CTRL.HALT_NOW of an I/O stop, which wait for the
    /// answer.
    stop_req: bool,
    halt_now_req: bool,
    /// The last microcycle ended an instruction (SPEC/NICOND).
    nicond: bool,
    /// The answers of IO_REPLY that end an I/O stop.
    pub replies: u64,
    /// The answers of IO_REPLY that differ from those of the model.
    pub replies_differ: u64,
}

const MEM_WORDS: usize = rm::MEM_WORDS.reset as usize;
const CYCLE_CLOCKS: u32 = 3;

impl FakeKs10 {
    /// The block at power on, with the fill `fill` and the ITS microcode.
    pub fn new(fill: W40) -> Self {
        let mut m = crate::session::new_model(fill);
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
            scope: 0,
            run_limit: 0,
            mem_wait: 0,
            irq_en: 0,
            stage: 0,
            cram_st: [0; 3],
            hold: [0; 4],
            signature: 0,
            trace: vec![[0; 4]; 1024],
            ptr: 0,
            run_clocks: 0,
            fault: None,
            cycles: 0,
            io_stops: Default::default(),
            after_io: None,
            io_run: None,
            reply_lo: 0,
            stop_req: false,
            halt_now_req: false,
            nicond: false,
            replies: 0,
            replies_differ: 0,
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

    /// The state as the core reports it: the state of the machine, the log
    /// of the last microcycle, and the fault.
    fn reported(&self) -> UCycle {
        let mut u = UCycle::of(self.s.machine(), &self.log, 0);
        // A write waits before the edge of its microcycle: the count does
        // not have that microcycle yet. (The other state is that after it.)
        if self
            .io_stops
            .front()
            .is_some_and(|s| s.cause == rm::status::cause::IO_WRITE)
        {
            u.cycles -= 1;
        }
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

    fn reported_signature(&self) -> u32 {
        match self.active(Target::Signature) {
            Some(b) => self.signature ^ 1 << b,
            None => self.signature,
        }
    }

    /// One microcycle. The cause of a stop condition of it, if any; an I/O
    /// cycle first (`io_stops`, `after_io`).
    fn step_one(&mut self) -> Option<u32> {
        use rm::status::cause;
        let halt_before = self.s.machine().csl.halt_loop;
        let flags_before = self.s.machine().apr_flags;
        let inst_before = self.s.machine().instructions;
        let u = match self.s.step() {
            Ok(u) => u,
            Err(_) => {
                // A stop of the model: the fake cannot go on.
                return Some(cause::SCOPE);
            }
        };
        self.cycles = u.cycles;
        self.nicond = u.instructions != inst_before;
        self.log = self.s.machine().log;
        self.run_clocks += u64::from(CYCLE_CLOCKS + 1);
        let r = self.reported();
        self.signature = sig::next(self.signature, &r);
        self.trace[self.ptr] = [
            r.upc | r.sp << 12 | r.writes << 16 | r.csl << 20 | (r.e603 & 1) << 28,
            r.dp.get() as u32,
            (r.dp.get() >> 32) as u32 | r.mem_address << 4 | (r.e603 >> 1 & 0o17) << 26,
            self.signature,
        ];
        self.ptr = (self.ptr + 1) % 1024;
        // The doorbell: SPEC/APR FLAGS sets APR flag 25.
        if u.apr_flags as u8 & !flags_before & 0o100 != 0 {
            self.scope |= 2;
        }
        if let Some(b) = self.active(Target::Scope) {
            self.scope |= 1 << b;
        }
        let end = if self.scope != 0 {
            Some(cause::SCOPE)
        } else if u.csl & 0o200 != 0 && !halt_before {
            Some(cause::HALT)
        } else {
            None
        };
        self.io_stops = io_stops(&u);
        match self.io_stops.front() {
            Some(s) => {
                self.after_io = end;
                Some(s.cause)
            }
            None => end,
        }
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
            if !self.io_stops.is_empty() {
                self.io_run = Some(n);
            }
            match c {
                // An I/O stop keeps the requests until its answer.
                Some(c) if !self.io_stops.is_empty() => return c,
                Some(c) => return self.end(c),
                None => {}
            }
        }
    }

    /// The write of IO_REPLY_HI: the end of the I/O stop, and the next
    /// stop or the run after it.
    fn reply(&mut self, hi: u32) {
        use rm::status::cause;
        let Some(s) = self.io_stops.pop_front() else {
            self.bad_write = true;
            return;
        };
        self.replies += 1;
        let latch = rm::io_reply_hi::LATCH.get(hi) != 0;
        let word = join36(self.reply_lo, hi);
        if latch != s.latch || (s.cause != cause::IO_WRITE && word != s.word) {
            self.replies_differ += 1;
        }
        self.status_cause = match (
            self.io_stops.front(),
            self.after_io.take(),
            self.io_run.take(),
        ) {
            (Some(next), after, run) => {
                self.after_io = after;
                self.io_run = run;
                next.cause
            }
            (None, Some(c), _) => self.end(c),
            (None, None, None) if self.op_stop() => self.end(cause::OPERATOR),
            (None, None, None) => self.end(cause::STEP),
            (None, None, Some(n)) => self.run_from(n),
        };
    }

    fn start(&mut self) {
        self.end(0);
        self.fresh = false;
        self.bad_write = false;
        self.scope = 0;
    }

    fn ctrl(&mut self, v: u32) {
        use rm::status::cause;
        // In the stop of a write, its microcycle is in progress: TICK and
        // MASTER_RESET are lost. STOP and HALT_NOW wait in each I/O stop.
        let write_wait = self
            .io_stops
            .front()
            .is_some_and(|s| s.cause == cause::IO_WRITE);
        let waiting = !self.io_stops.is_empty();
        if waiting {
            self.stop_req |= rm::ctrl::STOP.get(v) != 0;
            self.halt_now_req |= rm::ctrl::HALT_NOW.get(v) != 0;
        }
        let tick = rm::ctrl::TICK.get(v) != 0;
        let reset = rm::ctrl::MASTER_RESET.get(v) != 0;
        if write_wait && (tick || reset) {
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
                // The end of the wait of a read, WRU or vector cycle; CAUSE
                // keeps its value.
                self.io_stops.clear();
                self.after_io = None;
                self.io_run = None;
                self.end(0);
            }
        }
        let run = rm::ctrl::STEP.get(v) != 0 || rm::ctrl::RUN.get(v) != 0;
        if run && waiting {
            // CTRL.RUN and CTRL.STEP are lost while an I/O cycle waits.
            self.bad_write = true;
        } else if rm::ctrl::STEP.get(v) != 0 {
            self.start();
            self.io_run = None;
            self.status_cause = self.step_one().unwrap_or(cause::STEP);
        } else if rm::ctrl::RUN.get(v) != 0 {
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
        put(s::IO_WAIT, u32::from(!self.io_stops.is_empty()));
        put(s::CAUSE, self.status_cause);
        put(s::SCOPE, self.scope);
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
            o if o == rm::INSTRUCTIONS_LO.offset => lo64(r.instructions, &mut self.hold[2]),
            o if o == rm::INSTRUCTIONS_HI.offset => self.hold[2],
            o if o == rm::CSL.offset => r.csl & 0o177,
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
                let v = self.io_stops.front().map_or(0, |s| s.request);
                v ^ self.active(Target::IoRequest).map_or(0, |b| 1 << b)
            }
            o if o == rm::IO_DATA_LO.offset => {
                pair(self.io_stops.front().map_or(W36::ZERO, |s| s.data), false)
            }
            o if o == rm::IO_DATA_HI.offset => {
                pair(self.io_stops.front().map_or(W36::ZERO, |s| s.data), true)
            }
            _ => 0,
        }
    }

    fn write(&mut self, off: usize, v: u32) {
        if let Some(k) = Self::mem_index(off, rm::GUEST) {
            if k % 2 == 0 {
                self.stage = v;
            } else if k / 2 < MEM_WORDS {
                self.fresh = false;
                self.s.deposit(k / 2, join36(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::PAGE_TABLE) {
            self.fresh = false;
            self.s.machine_mut().page_table[k] = PageEntry::of_value((v & 0o37777) as u16);
        } else if let Some(k) = Self::mem_index(off, rm::RAM_FILE) {
            if k % 2 == 0 {
                self.stage = v;
            } else {
                self.fresh = false;
                self.s.set_ram_file(k / 2, join36(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::ALU_REGS) {
            if k % 2 == 0 {
                self.stage = v;
            } else if k / 2 <= 16 {
                self.fresh = false;
                self.s.set_alu(k / 2, join40(self.stage, v));
            }
        } else if let Some(k) = Self::mem_index(off, rm::CRAM) {
            if k % 4 < 3 {
                self.cram_st[k % 4] = v;
            } else {
                self.fresh = false;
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
        } else if off == rm::IRQ_EN.offset {
            self.irq_en = v & 1;
        } else if off == rm::RUN_LIMIT.offset {
            self.run_limit = v;
        } else if off == rm::MEM_WAIT.offset {
            self.mem_wait = v & 0xF;
        } else if off == rm::FLAGS.offset {
            self.fresh = false;
            if !self.s.set_flags(Half::wrap(u64::from(v & 0o777777))) {
                self.bad_write = true;
            }
        } else if off == rm::CSL.offset {
            self.fresh = false;
            self.s.set_console(v & 0o177);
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
