//! The machine with the core in the PL.
//!
//! `ks10-core-soft` has the state of the machine. While the core runs, the PC, the
//! flags, the ACs and the executive state are in the core. At a stop, the PS reads
//! only the parts that it needs: [`Machine::sync`] reads all that changed.
//!
//! `known` has the words that the core has, as far as the PS knows. A part in
//! `stale` changed in the core: for it, `known` and `ks10-core-soft` still have the
//! same old words, so [`Machine::push`] does not write it.

use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::time::{Duration, Instant};

use ks10_core_soft::Stop;
use ks10_core_soft::io;
use ks10_core_soft::machine::OneProc;
use ks10_machine::debug::IoCycle;
use pdp10::W36;
use plio::Regs;
use plio::mmio::barrier;
use plio::regmap::core as map;

use crate::place::{self, Place};
use crate::state::{self, State};

/// Why the machine does not go on.
#[derive(Debug)]
pub enum Error {
    /// As `ks10-core-soft`: a halt, a stop condition of the operator.
    Stop(Stop),
    /// The core or its model does not work. The state of the machine is not
    /// complete.
    Fault(String),
}

impl From<Stop> for Error {
    fn from(s: Stop) -> Self {
        Error::Stop(s)
    }
}

type R<T> = Result<T, Error>;

fn fault<T>(text: impl Into<String>) -> R<T> {
    Err(Error::Fault(text.into()))
}

/// What the PS did for the core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The starts of the core.
    pub starts: u64,
    /// The instructions, interrupts and traps in the logic.
    pub logic: u64,
    /// The I/O instructions that waited for the PS.
    pub io: u64,
    /// The instructions and events that the logic does not have.
    pub on_the_ps: u64,
}

/// The parts of the state in `stale`: a bit for each AC block, then these.
const SYS: u32 = 1 << 8;
const PC: u32 = 1 << 9;
const BLOCKS: u32 = 0xFF;

/// The lines of the cache.
const LINES: u32 = 1024;
/// The instructions of the first start of the core after the idle loop of ITS.
/// The driver sees the idle loop only at a stop, and most work that ends it is
/// short, for example a tick of the clock. Each next start has twice the number.
const FIRST: u64 = 256;
/// The most clocks of one command to a model.
const CLOCKS: u64 = 1 << 20;
/// The time of one clock of the core.
const CLOCK_NS: u64 = 10;

pub struct Machine {
    m: ks10_core_soft::Machine,
    regs: Box<dyn Regs + Send>,
    known: State,
    stale: u32,
    /// The page table of the core can have old entries.
    sweep: bool,
    /// APR flags that a device set while the core has the APR.
    apr: u8,
    pub counts: Counts,
    /// The clocks without a new instruction after which the core must stop: the
    /// instruction has no end. The longest one is a BLT of 256 Ki words, with some
    /// clocks for each word.
    pub patience: u64,
    /// The counters of the clocks before this machine.
    clocks_at_start: (u64, u64),
    /// The register PANEL.
    panel: u32,
    /// The most instructions of the next start, after the idle loop ([`FIRST`]).
    first: u64,
}

/// The front panel stays on the screen without this program: its lamps must
/// not say that the processor runs.
impl Drop for Machine {
    fn drop(&mut self) {
        self.set_panel(0);
    }
}

impl Deref for Machine {
    type Target = ks10_core_soft::Machine;
    fn deref(&self) -> &Self::Target {
        &self.m
    }
}

impl DerefMut for Machine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.m
    }
}

impl Machine {
    /// The core of the board.
    pub fn on_board() -> Result<Machine, String> {
        let m = ks10_core_soft::Machine::new();
        let p = place::on_board(m.mem.len())?;
        Machine::new(m, p)
    }

    /// The Verilator model `program`.
    pub fn on_model(program: &Path) -> Result<Machine, String> {
        let m = ks10_core_soft::Machine::new();
        let p = place::on_model(program, m.mem.len())?;
        Machine::new(m, p)
    }

    fn new(mut m: ks10_core_soft::Machine, p: Place) -> Result<Machine, String> {
        let Place { mut regs, region } = p;
        for (name, reg, want) in [
            ("ID", map::ID, map::ID_VALUE),
            ("VERSION", map::VERSION, map::VERSION_VALUE),
        ] {
            let v = regs.read32(reg.offset);
            if v != want {
                return Err(format!("{name} of the PL is {v:08X}, expected {want:08X}"));
            }
        }
        m.mem.move_to(region);
        // Whatever ran before: stop it. The memory is new, and the cache is old.
        regs.write32(map::CTRL.offset, map::ctrl::RESET.mask());
        let mut m = Machine {
            known: State::of(&m),
            m,
            regs,
            stale: 0,
            sweep: true,
            apr: 0,
            counts: Counts::default(),
            patience: 20_000_000,
            clocks_at_start: (0, 0),
            panel: 0,
            first: u64::MAX,
        };
        let (stopped, _) = m.wait().map_err(|e| format!("{e:?}"))?;
        if map::status::STATE.get(stopped) == map::status::state::IO {
            return Err("the core does not stop".into());
        }
        m.write(map::IRQ_EN, 1);
        m.write(map::PANEL, 0);
        m.write(map::GUEST_BASE, map::HP_BASE);
        m.write(map::GUEST_PAGES, (m.m.mem.len() / 512) as u32);
        m.clear(0, LINES);
        for (k, w) in m.known.clone().words().enumerate() {
            m.write_state(k, w);
        }
        m.m.mem.take_lines();
        // The counters go on from the program before this one.
        m.clocks_at_start = m.clocks();
        match m.regs.fault() {
            Some(f) => Err(f),
            None => Ok(m),
        }
    }

    // ------------------------------------------------------- the registers
    fn read(&mut self, r: plio::Reg) -> u32 {
        self.regs.read32(r.offset)
    }

    fn write(&mut self, r: plio::Reg, v: u32) {
        self.regs.write32(r.offset, v);
    }

    fn write_state(&mut self, k: usize, w: W36) {
        let hi = (w.get() >> 32) as u32;
        if hi != 0 {
            self.write(map::WORD_HI, hi);
        }
        self.regs.write32(map::STATE.offset + 8 * k, w.get() as u32);
    }

    /// Clear `n` lines of the cache from `line` on.
    fn clear(&mut self, line: u32, n: u32) {
        let v = line << map::clear::LINE.lsb | n << map::clear::LINES.lsb;
        self.write(map::CLEAR, v);
    }

    /// Read the words of the state from `k` on into `known`.
    fn read_state(&mut self, k: usize, n: usize) {
        let mut v = [0; 32];
        let v = &mut v[..2 * n];
        self.regs.read_many(map::STATE.offset + 8 * k, v);
        for (j, w) in v.as_chunks::<2>().0.iter().enumerate() {
            let w = u64::from(w[1]) << 32 | u64::from(w[0]);
            self.known.set(k + j, W36::wrap(w));
        }
    }

    /// Wait until the core stops or has an I/O instruction. Returns STATUS, and
    /// true if the core had to stop in an instruction without an end.
    fn wait(&mut self) -> R<(u32, bool)> {
        let mut done = None;
        let mut clocks = 0;
        let mut since = Instant::now();
        let mut polls = 0u32;
        let step = CLOCKS.min(self.patience);
        loop {
            let model = self.regs.clock_until_stop(step);
            let s = match model {
                Some(s) => s,
                None => self.read(map::STATUS),
            };
            if map::status::BUS_ERROR.get(s) != 0 {
                return fault("the memory port of the core gave an error");
            }
            if map::status::STATE.get(s) != map::status::state::RUNS {
                if self.m.mem.format_errors() != 0 {
                    return fault("a word of the guest memory has a format error");
                }
                return Ok((s, false));
            }
            if let Some(f) = self.regs.fault() {
                return fault(f);
            }
            polls = polls.wrapping_add(1);
            if model.is_none() && !polls.is_multiple_of(4096) {
                continue;
            }
            // An address or an XCT without an end does no instruction.
            let now = Some(self.read(map::DONE));
            if now != done {
                (done, clocks, since) = (now, 0, Instant::now());
                continue;
            }
            clocks = match model {
                Some(_) => clocks + step,
                None => since.elapsed().as_nanos() as u64 / CLOCK_NS,
            };
            if clocks >= self.patience {
                self.write(map::CTRL, map::ctrl::STOP.mask());
                std::thread::sleep(Duration::from_millis(1));
                let s = match self.regs.clock_until_stop(CLOCKS) {
                    Some(s) => s,
                    None => self.read(map::STATUS),
                };
                if map::status::STATE.get(s) == map::status::state::RUNS {
                    return fault("the core does not stop");
                }
                return Ok((s, true));
            }
        }
    }

    // ----------------------------------------------------------- the state
    /// Read the executive state, if it changed in the core.
    fn sync_sys(&mut self) {
        if self.stale & SYS != 0 {
            self.stale &= !SYS;
            self.read_state(state::SYS, state::BUS - state::SYS);
            self.known.put_sys(&mut self.m);
        }
        self.m.apr.flags |= std::mem::take(&mut self.apr);
    }

    fn sync_pc(&mut self) {
        if self.stale & PC != 0 {
            self.stale &= !PC;
            let v = self.read(map::PC_FLAGS);
            self.known.pc = pdp10::Half::wrap(map::pc_flags::PC.get(v).into());
            self.known.flags = map::pc_flags::FLAGS.get(v) << 5;
            self.known.put_pc(&mut self.m);
        }
    }

    /// Give `ks10-core-soft` the complete state. The caller can then read and
    /// change the machine, or go on with `ks10-core-soft`.
    pub fn sync(&mut self) {
        self.sync_pc();
        self.sync_sys();
        for b in 0..8 {
            if self.stale & 1 << b != 0 {
                self.read_state(16 * b, 16);
                self.known.put_block(&mut self.m, b);
            }
        }
        self.stale &= !BLOCKS;
        // The caller can change the page tables in memory.
        self.sweep = true;
    }

    /// Show the lamps of the front panel that the PS knows. `v` is the register
    /// PANEL.
    pub fn set_panel(&mut self, v: u32) {
        if v != self.panel {
            self.panel = v;
            self.write(map::PANEL, v);
        }
    }

    /// The brightness of the first lamps of the front panel, from 0 to 255.
    pub fn brightness(&mut self, lamps: &mut [u8]) {
        let mut v = [0; map::PANEL_LAMPS.depth];
        let v = &mut v[..lamps.len()];
        self.regs.read_many(map::PANEL_LAMPS.offset, v);
        for (b, v) in lamps.iter_mut().zip(v) {
            *b = *v as u8;
        }
    }

    /// Give the core what changed since its last stop.
    fn push(&mut self) {
        let new = State::of(&self.m);
        let old = std::mem::replace(&mut self.known, new);
        let new: Vec<_> = self.known.words().collect();
        for (k, (o, n)) in old.words().zip(new).enumerate() {
            if o != n {
                self.write_state(k, n);
            }
        }
        if std::mem::take(&mut self.sweep) {
            self.write_state(state::SWEEP, W36::ZERO);
        }
        let lines = self.m.mem.take_lines();
        if lines.len() >= LINES as usize / 2 {
            self.clear(0, LINES);
            return;
        }
        for run in lines.chunk_by(|a, b| a + 1 == *b) {
            self.clear(run[0], run.len() as u32);
        }
    }

    // ------------------------------------------------------------- the run
    /// The core cannot do instructions now (docs/core.md, "Step P6").
    fn soft_only(&self) -> bool {
        let s = self.m.mem.status();
        self.m.oneproc != OneProc::Off
            || self.m.debug.brk.is_some()
            || self.m.debug.watch.is_some()
            || s.ecc_off
            || s.force != 0
    }

    /// As `ks10_core_soft::Machine::step_idle`: do instructions, at most to the
    /// count `limit`, and return after a step that printed. Returns the passes of
    /// the idle loop that were done at once.
    ///
    /// The machine is complete after it only for the count, the console, the
    /// devices, the timer and the memory. [`Machine::sync`] completes it.
    pub fn step_idle(&mut self, limit: u64) -> R<u64> {
        let mut passes = 0;
        let limit = limit.min(self.m.debug.stop_at.unwrap_or(u64::MAX));
        if self.soft_only() || limit <= self.m.count {
            self.sync();
            self.counts.on_the_ps += 1;
            return Ok(self.m.step_idle(limit)?);
        }
        while self.m.count < limit {
            let printed = self.m.console.output.len();
            self.sync_pc();
            if self.m.pc.get() < 16 {
                self.sync();
                if self.m.idle() {
                    passes += self.m.step_idle(limit)?;
                    self.first = FIRST;
                    if self.m.console.output.len() != printed {
                        break;
                    }
                    continue;
                }
            }
            if self.m.plain_until().is_none() {
                self.sync_sys();
                self.m.service();
            }
            let mut until = self.m.plain_until().unwrap_or(0).min(limit);
            let prints = self.m.console.output.len() != printed;
            if prints || until <= self.m.count {
                until = self.m.count + 1;
            }
            self.go(until.min(self.m.count.saturating_add(self.first)))?;
            self.first = self.first.saturating_mul(2);
            if prints || self.soft_only() {
                break;
            }
        }
        Ok(passes)
    }

    /// One tick of the 1 ms clock of the host (`ks10_core_soft::Machine::tick`).
    pub fn tick(&mut self) -> bool {
        self.sync_pc();
        self.sync_sys();
        self.m.tick()
    }

    /// Do one instruction.
    pub fn step(&mut self) -> R<()> {
        self.step_idle(self.m.count + 1).map(|_| ())
    }

    /// Run the core, at most to the count `until`, before which no device has
    /// work. If it stops for the PS, do that instruction too.
    fn go(&mut self, until: u64) -> R<()> {
        self.push();
        let start = self.m.count;
        let mut limit = u32::try_from(until - start).unwrap_or(1 << 30).min(1 << 30);
        self.write(map::LIMIT, limit);
        barrier();
        self.write(map::CTRL, map::ctrl::RUN.mask());
        self.counts.starts += 1;
        let (state, endless) = loop {
            let (s, endless) = self.wait()?;
            let state = map::status::STATE.get(s);
            if state != map::status::state::IO {
                break (state, endless);
            }
            self.io(start, &mut limit, s);
        };
        barrier();
        let done = self.read(map::DONE);
        self.stale |= self.read(map::DIRTY) & (BLOCKS | SYS) | PC;
        self.m.count = start + u64::from(done);
        self.m.pager.clear_all();
        self.counts.logic += u64::from(done);
        if let Some(f) = self.regs.fault() {
            return fault(f);
        }
        // The core stops at the limit, or before it for the PS.
        let for_the_ps = state == map::status::state::PS || endless && done < limit;
        if done > limit || for_the_ps == (done == limit) {
            return fault(format!(
                "the core stopped after {done} instructions with STATE {state}, the limit is {limit}"
            ));
        }
        if for_the_ps {
            self.sync();
            self.counts.on_the_ps += 1;
            self.m.step()?;
        }
        Ok(())
    }

    /// The bus cycle of the I/O instruction that waits. `start` is the
    /// instruction count of the start of the core.
    fn io(&mut self, start: u64, limit: &mut u32, s: u32) {
        use map::status as st;
        barrier();
        self.counts.io += 1;
        let done = self.read(map::DONE);
        let write = st::WRITE.get(s) != 0;
        let word = if write {
            u64::from(st::DATA_HI.get(s)) << 32 | u64::from(self.read(map::IO_DATA))
        } else {
            0
        };
        // `ks10-core-soft` counts the instruction before it does it.
        self.m.count = start + u64::from(done) + 1;
        let flags = self.m.apr.flags;
        let c = IoCycle {
            address: st::ADDRESS.get(s),
            write,
            byte: st::BYTE.get(s) != 0,
            word: W36::wrap(word),
        };
        let Ok(answer) = io::cycle(&mut self.m, c) else {
            // The core stops, and `ks10-core-soft` does the page fail.
            self.write(map::CTRL, map::ctrl::NO_DEVICE.mask());
            return;
        };
        self.apr |= self.m.apr.flags & !flags;
        self.m.apr.flags = flags;
        // If the machine has more work than new requests, the core stops after
        // the instruction.
        let light = self.apr == 0
            && !self.m.mem.has_lines()
            && !self.soft_only()
            && self.m.service_requests();
        let end = match self.m.plain_until() {
            Some(t) if light => u32::try_from(t - start).unwrap_or(u32::MAX).min(*limit),
            _ => done + 1,
        };
        let bus = W36::wrap(self.m.io.requests().into());
        if light && self.known.sys[state::BUS - state::SYS] != bus {
            self.known.sys[state::BUS - state::SYS] = bus;
            self.write_state(state::BUS, bus);
        }
        if end != *limit {
            *limit = end;
            self.write(map::LIMIT, end);
        }
        let hi = (answer.get() >> 32) as u32;
        if !write && hi != 0 {
            self.write(map::WORD_HI, hi);
        }
        self.write(map::IO_REPLY, answer.get() as u32);
    }

    /// The PC words after the last instructions in the logic, the last one at the
    /// end: the left half, the PC, and true for an interrupt or a trap.
    pub fn trace(&mut self) -> Vec<(u32, u32, bool)> {
        let mut v = vec![0; map::TRACE.depth];
        self.regs.read_many(map::TRACE.offset, &mut v);
        let at = self.read(map::TRACE_POS) as usize % v.len();
        v.rotate_left(at);
        v.iter()
            .map(|w| (w >> 18 << 5 & 0o777777, w & 0o777777, w >> 31 != 0))
            .collect()
    }

    /// The clocks in which the core ran, and the part of them in which an I/O
    /// instruction waited for the PS.
    pub fn clocks(&mut self) -> (u64, u64) {
        let mut two = |lo, hi| u64::from(self.read(lo)) | u64::from(self.read(hi)) << 32;
        let (run, io) = (
            two(map::CLOCKS_LO, map::CLOCKS_HI),
            two(map::IO_CLOCKS_LO, map::IO_CLOCKS_HI),
        );
        let (run_0, io_0) = self.clocks_at_start;
        (run - run_0, io - io_0)
    }
}
