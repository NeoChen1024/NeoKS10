//! A model of block `ks10` (spec/regmap.toml, version 4) over a second
//! microcode-level model, for the unit tests of the driver and for
//! `ks10-pl dry-run`. It can flip one bit of one value at one microcycle,
//! so that a test shows that the check finds each kind of difference.
//!
//! Limits: the fake shares `plio::regmap` with the driver, so it cannot
//! find an error of the register map that both have; the Verilator model
//! of `ks10_sys` can. It runs a CTRL.RUN or CTRL.STEP at the write of CTRL,
//! so STATUS.RUNNING is always 0 when the driver reads it. Its scope bits
//! come from the record of the model: bit 0 for an I/O cycle or a device
//! event; a fault can add a scope bit. The model has MEM_WORDS words of
//! main memory, as the core (`session::new_model`).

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

    /// One microcycle. The cause of a stop condition of it, if any.
    fn step_one(&mut self) -> Option<u32> {
        use rm::status::cause;
        let halt_before = self.s.machine().csl.halt_loop;
        let u = match self.s.step() {
            Ok(u) => u,
            Err(_) => {
                // A stop of the model: the fake cannot go on.
                return Some(cause::SCOPE);
            }
        };
        self.cycles = u.cycles;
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
        if u.io != 0 || u.events != 0 || u.bus_req != 0 || u.device_writes != 0 {
            self.scope |= 1;
        }
        if let Some(b) = self.active(Target::Scope) {
            self.scope |= 1 << b;
        }
        if self.scope != 0 {
            Some(cause::SCOPE)
        } else if u.csl & 0o200 != 0 && !halt_before {
            Some(cause::HALT)
        } else {
            None
        }
    }

    fn start(&mut self) {
        self.fresh = false;
        self.bad_write = false;
        self.scope = 0;
    }

    fn ctrl(&mut self, v: u32) {
        use rm::status::cause;
        if rm::ctrl::TICK.get(v) != 0 {
            self.fresh = false;
            self.s.millisecond();
        }
        if rm::ctrl::MASTER_RESET.get(v) != 0 {
            self.fresh = false;
            self.s.machine_mut().ctrl_master_reset();
            self.s.clear_stop();
        }
        if rm::ctrl::STEP.get(v) != 0 {
            self.start();
            self.status_cause = self.step_one().unwrap_or(cause::STEP);
        } else if rm::ctrl::RUN.get(v) != 0 {
            self.start();
            let mut n = 0u64;
            self.status_cause = loop {
                if let Some(c) = self.step_one() {
                    break c;
                }
                n += 1;
                if self.run_limit != 0 && n >= u64::from(self.run_limit) {
                    break cause::LIMIT;
                }
            };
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

impl Regs for FakeKs10 {
    fn read32(&mut self, off: usize) -> u32 {
        self.read(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        self.write(off, value)
    }
}
