//! The driver of the core in the PL through the registers of block `ks10`
//! (spec/regmap.toml, version 7): identification, run control, the master
//! reset, the ports of the state and of the page table, the stop record
//! (STATUS to IO_DATA), the I/O mailbox (IO_REQUEST, IO_DATA, IO_REPLY),
//! the device side (BUS_REQ, DEADLINE, CTY_WATCH, DEV_REPLY), the time base
//! (TICK_MODE, the counters and the increments; docs/pl-core.md, decisions
//! 62 to 64 and 68), and the read of the state in the form of the record
//! of the model (`UCycle`).

use ks10_core_uop::alu::W40;
use ks10_core_uop::ucycle::UCycle;
use ks10_machine::time::{Increment, TimeBase};
use pdp10::W36;
use plio::Regs;
use plio::regmap::ks10 as rm;

use crate::psbus::Request;
use crate::regs::{Status, join_cram, join36, join40, split_cram, split36, split40};

/// The reads of STATUS before a stop counts as missing.
pub const POLL_READS: u32 = 1_000_000;
/// The clocks of the Verilator model before a stop counts as missing
/// (`Regs::clock_until_stop`): about the time of [`POLL_READS`] reads.
pub const STOP_CLOCKS: u64 = 32_000_000;
/// The reads of STATUS after CTRL.HALT_NOW.
pub const HALT_READS: u32 = 1000;

/// The core in the PL behind a register window.
pub struct PlCore<R: Regs> {
    pub regs: R,
}

/// The identification registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub id: u32,
    pub version: u32,
    pub build: u32,
    pub caps: u32,
    pub fill: u64,
    pub mem_words: u32,
}

/// The stop record (docs/pl-core.md, "Registers"): STATUS, STOP_TIME,
/// INSTRUCTIONS and the I/O request, from one burst of reads from STATUS
/// to IO_DATA_HI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopRecord {
    pub status: Status,
    /// The device time of the microcycle of the stop (decision 43).
    pub stop_time: u64,
    pub instructions: u64,
    /// IO_REQUEST and IO_DATA, if STATUS.IO_WAIT is 1.
    pub request: Option<Request>,
}

/// The four counters of the time base as the core gives them: TIME,
/// TIME_REM, MSEC and MSEC_REM, in their fields, with no check of their
/// ranges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// TIME in whole ns.
    pub time: u64,
    /// The remainder of TIME, in units of 1/D ns.
    pub time_rem: u64,
    /// The MSEC counter (12 bits).
    pub msec: u64,
    /// The remainder of the MSEC counter, in units of 1/M counts.
    pub msec_rem: u64,
}

impl Counters {
    /// The counters of a time base of the model.
    pub fn of(t: &TimeBase) -> Self {
        Counters {
            time: t.ns(),
            time_rem: t.ns_rem(),
            msec: t.msec(),
            msec_rem: t.msec_rem(),
        }
    }

    /// The counters of the five words MSEC, MSEC_REM, TIME_REM, TIME_LO and
    /// TIME_HI.
    fn of_words(v: &[u32]) -> Self {
        Counters {
            time: u64::from(v[4]) << 32 | u64::from(v[3]),
            time_rem: rm::time_rem::REMAINDER.get(v[2]).into(),
            msec: rm::msec::COUNT.get(v[0]).into(),
            msec_rem: rm::msec_rem::REMAINDER.get(v[1]).into(),
        }
    }

    /// The first counter of `core` that differs from `model`, as text.
    pub fn difference(model: &Counters, core: &Counters) -> Option<String> {
        [
            ("TIME", model.time, core.time),
            ("TIME_REM", model.time_rem, core.time_rem),
            ("MSEC", model.msec, core.msec),
            ("MSEC_REM", model.msec_rem, core.msec_rem),
        ]
        .into_iter()
        .find(|&(_, m, c)| m != c)
        .map(|(name, m, c)| {
            if name == "MSEC" {
                format!("{name} model {m:04o} core {c:04o}")
            } else {
                format!("{name} model {m} core {c}")
            }
        })
    }
}

/// A time base as text: the increment and the four counters. TIME is in
/// ns, the MSEC counter in octal, and each remainder with its denominator.
pub fn time_text(t: &TimeBase) -> String {
    let (_, _, d) = t.inc.ns_parts();
    let (_, _, m) = t.inc.msec_parts();
    format!(
        "increment {} ns, TIME {} ns, TIME_REM {} of {d}, MSEC {:04o}, MSEC_REM {} of {m}",
        t.inc,
        t.ns(),
        t.ns_rem(),
        t.msec(),
        t.msec_rem()
    )
}

impl Info {
    /// CAPS.CYCLE_CLOCKS.
    pub fn cycle_clocks(&self) -> u32 {
        rm::caps::CYCLE_CLOCKS.get(self.caps)
    }
}

impl<R: Regs> PlCore<R> {
    pub fn new(regs: R) -> Self {
        PlCore { regs }
    }

    fn check(&self) -> Result<(), String> {
        match self.regs.fault() {
            Some(f) => Err(f),
            None => Ok(()),
        }
    }

    /// The identification. ID is the first read.
    pub fn info(&mut self) -> Result<Info, String> {
        let id = self.regs.read32(rm::ID.offset);
        self.check()?;
        if id != rm::ID_VALUE {
            return Err(format!("ID is {id:#010x}, not that of block ks10"));
        }
        let version = self.regs.read32(rm::VERSION.offset);
        let info = Info {
            id,
            version,
            build: self.regs.read32(rm::BUILD.offset),
            caps: self.regs.read32(rm::CAPS.offset),
            fill: u64::from(self.regs.read32(rm::FILL_LO.offset))
                | u64::from(self.regs.read32(rm::FILL_HI.offset) & 0xFF) << 32,
            mem_words: self.regs.read32(rm::MEM_WORDS.offset),
        };
        self.check()?;
        if version != rm::VERSION_VALUE {
            return Err(format!(
                "VERSION is {version}; this program has version {} of block ks10",
                rm::VERSION_VALUE
            ));
        }
        Ok(info)
    }

    pub fn status(&mut self) -> Status {
        Status::decode(self.regs.read32(rm::STATUS.offset))
    }

    /// A 64-bit value: the read of _LO latches _HI.
    fn read64(&mut self, lo: usize) -> u64 {
        let l = self.regs.read32(lo);
        let h = self.regs.read32(lo + 4);
        u64::from(h) << 32 | u64::from(l)
    }

    /// MICROCYCLES and INSTRUCTIONS. The core does not count the ticks
    /// (docs/pl-core.md, decision 38).
    pub fn counts(&mut self) -> (u64, u64) {
        (
            self.read64(rm::MICROCYCLES_LO.offset),
            self.read64(rm::INSTRUCTIONS_LO.offset),
        )
    }

    pub fn run_clocks(&mut self) -> u64 {
        self.read64(rm::RUN_CLOCKS_LO.offset)
    }

    pub fn signature(&mut self) -> u32 {
        self.regs.read32(rm::SIGNATURE.offset)
    }

    fn ctrl(&mut self, bits: u32) {
        self.regs.write32(rm::CTRL.offset, bits);
    }

    /// Poll STATUS until RUNNING is 0. After [`POLL_READS`] reads, write
    /// CTRL.HALT_NOW and poll [`HALT_READS`] more; then fail. On the
    /// Verilator model, one command of `plio::sim` clocks the design until
    /// the stop, at most [`STOP_CLOCKS`] clocks (decision 56).
    pub fn wait_stop(&mut self) -> Result<Status, String> {
        if let Some(v) = self.regs.clock_until_stop(STOP_CLOCKS) {
            self.check()?;
            let s = Status::decode(v);
            if !s.running {
                return Ok(s);
            }
        } else {
            for _ in 0..POLL_READS {
                let s = self.status();
                self.check()?;
                if !s.running {
                    return Ok(s);
                }
            }
        }
        self.ctrl(rm::ctrl::HALT_NOW.mask());
        for _ in 0..HALT_READS {
            let s = self.status();
            self.check()?;
            if !s.running {
                return Err(format!(
                    "the core does not stop within {POLL_READS} reads of STATUS (HALT_NOW stopped it)"
                ));
            }
        }
        Err("the core does not stop, also not with HALT_NOW".into())
    }

    /// One microcycle (CTRL.STEP).
    pub fn step(&mut self) -> Result<Status, String> {
        self.ctrl(rm::ctrl::STEP.mask());
        self.wait_stop()
    }

    /// Run to a stop condition, at most `limit` microcycles (0: no limit).
    pub fn run(&mut self, limit: u32) -> Result<Status, String> {
        self.regs.write32(rm::RUN_LIMIT.offset, limit);
        self.ctrl(rm::ctrl::RUN.mask());
        self.wait_stop()
    }

    /// The stop record: one burst of 8 reads from STATUS to IO_DATA_HI.
    /// The read of each _LO latches its _HI, which the burst reads next.
    pub fn stop_record(&mut self) -> Result<StopRecord, String> {
        let mut v = [0u32; 8];
        self.regs.read_many(rm::STATUS.offset, &mut v);
        self.check()?;
        let at = |r: plio::Reg| v[(r.offset - rm::STATUS.offset) / 4];
        let status = Status::decode(at(rm::STATUS));
        let pair = |lo: plio::Reg| {
            u64::from(v[(lo.offset - rm::STATUS.offset) / 4 + 1]) << 32 | u64::from(at(lo))
        };
        Ok(StopRecord {
            status,
            stop_time: pair(rm::STOP_TIME_LO),
            instructions: pair(rm::INSTRUCTIONS_LO),
            request: status.io_wait.then(|| {
                Self::decode_request([at(rm::IO_REQUEST), at(rm::IO_DATA_LO), at(rm::IO_DATA_HI)])
            }),
        })
    }

    /// MICROCYCLES.
    pub fn microcycles(&mut self) -> u64 {
        self.read64(rm::MICROCYCLES_LO.offset)
    }

    /// BUS_REQ: the bus request lines of the devices of the PS, in the
    /// form of `Io::requests` (decision 44).
    pub fn set_bus_req(&mut self, lines: u8) {
        self.regs.write32(
            rm::BUS_REQ.offset,
            u32::from(lines) & rm::bus_req::LINES.mask(),
        );
    }

    /// DEADLINE: _LO stages, _HI stores both halves (decision 42).
    pub fn set_deadline(&mut self, t: u64) {
        self.regs.write32(rm::DEADLINE_LO.offset, t as u32);
        self.regs.write32(rm::DEADLINE_HI.offset, (t >> 32) as u32);
    }

    /// CTY_WATCH: ENABLE (bit 31) and ADDRESS (decision 47), the form of
    /// `Stepper::device_deadline`.
    pub fn set_cty_watch(&mut self, w: u32) {
        let mask = rm::cty_watch::ENABLE.mask() | rm::cty_watch::ADDRESS.mask();
        self.regs.write32(rm::CTY_WATCH.offset, w & mask);
    }

    /// DEV_REPLY: the end of a device stop, with INT10 (decision 45).
    pub fn dev_reply(&mut self, int10: bool) {
        self.regs.write32(
            rm::DEV_REPLY.offset,
            rm::dev_reply::INT10.mask() * u32::from(int10),
        );
    }

    /// The fields of IO_REQUEST, IO_DATA_LO and IO_DATA_HI.
    fn decode_request(v: [u32; 3]) -> Request {
        use rm::io_request as f;
        let r = v[0];
        let write = f::WRITE.get(r) != 0;
        Request {
            address: f::ADDRESS.get(r),
            byte: f::BYTE.get(r) != 0,
            // LEVEL is not defined for a write.
            level: if write { 0 } else { f::LEVEL.get(r) as u8 },
            write,
            wru: f::WRU.get(r) != 0,
            vector: f::VECTOR.get(r) != 0,
            // IO_DATA keeps the word of the last write.
            data: if write { join36(v[1], v[2]) } else { W36::ZERO },
        }
    }

    /// The I/O cycle that waits for the PS (STATUS.IO_WAIT): IO_REQUEST,
    /// and IO_DATA for a write. One burst of 3 reads, the end of the stop
    /// record (docs/pl-core.md, "Registers").
    pub fn io_request(&mut self) -> Request {
        let mut v = [0u32; 3];
        self.regs.read_many(rm::IO_REQUEST.offset, &mut v);
        Self::decode_request(v)
    }

    /// The answer to the I/O cycle that waits: the word and the bit that
    /// sets I/O LATCH (IO_REPLY_LO, then IO_REPLY_HI, which ends the wait).
    pub fn reply(&mut self, word: W36, latch: bool) {
        let (lo, hi) = split36(word);
        let hi = rm::io_reply_hi::LATCH
            .put(hi, u32::from(latch))
            .expect("LATCH is one bit");
        self.regs.write32(rm::IO_REPLY_LO.offset, lo);
        self.regs.write32(rm::IO_REPLY_HI.offset, hi);
    }

    pub fn tick(&mut self) {
        self.ctrl(rm::ctrl::TICK.mask());
    }

    /// CTRL.MASTER_RESET (docs/pl-core.md, decision 37): the microcode
    /// address 0 and the clears of the decision. No microcycle runs.
    pub fn master_reset(&mut self) {
        self.ctrl(rm::ctrl::MASTER_RESET.mask());
    }

    /// Entry `index` (0 to 511) of the page table, in the form of
    /// `PageEntry::value`.
    pub fn set_page_entry(&mut self, index: usize, entry: u16) {
        self.regs
            .write32(rm::PAGE_TABLE.offset + 4 * index, u32::from(entry));
    }

    /// The 512 entries of the page table.
    pub fn page_table(&mut self) -> Vec<u16> {
        let mut buf = vec![0u32; rm::PAGE_TABLE.depth];
        for k in (0..buf.len()).step_by(256) {
            self.regs
                .read_many(rm::PAGE_TABLE.offset + 4 * k, &mut buf[k..k + 256]);
        }
        buf.into_iter().map(|v| (v & 0o37777) as u16).collect()
    }

    pub fn set_mem_wait(&mut self, w: u32) {
        self.regs.write32(rm::MEM_WAIT.offset, w);
    }

    pub fn set_flags(&mut self, flags: u32) {
        self.regs.write32(rm::FLAGS.offset, flags);
    }

    pub fn set_console(&mut self, bits: u32) {
        self.regs.write32(rm::CSL.offset, bits);
    }

    fn write_pair(&mut self, off: usize, (lo, hi): (u32, u32)) {
        self.regs.write32(off, lo);
        self.regs.write32(off + 4, hi);
    }

    fn read_pair(&mut self, off: usize) -> (u32, u32) {
        let mut v = [0; 2];
        self.regs.read_many(off, &mut v);
        (v[0], v[1])
    }

    pub fn set_ram_file(&mut self, a: usize, w: W36) {
        self.write_pair(rm::RAM_FILE.offset + 8 * a, split36(w));
    }

    pub fn ram_file(&mut self, a: usize) -> W36 {
        let (lo, hi) = self.read_pair(rm::RAM_FILE.offset + 8 * a);
        join36(lo, hi)
    }

    /// Words `first` to `first + n - 1` of the memory at `off` (two
    /// registers for each word).
    fn words(&mut self, off: usize, first: usize, n: usize) -> Vec<W36> {
        let mut out = Vec::with_capacity(n);
        let mut buf = vec![0u32; 2 * 256];
        let mut a = first;
        while a < first + n {
            let k = (first + n - a).min(256);
            self.regs.read_many(off + 8 * a, &mut buf[..2 * k]);
            out.extend(buf[..2 * k].chunks(2).map(|p| join36(p[0], p[1])));
            a += k;
        }
        out
    }

    pub fn ram_file_words(&mut self) -> Vec<W36> {
        self.words(rm::RAM_FILE.offset, 0, rm::RAM_FILE.depth / 2)
    }

    pub fn deposit(&mut self, a: usize, w: W36) {
        self.write_pair(rm::GUEST.offset + 8 * a, split36(w));
    }

    pub fn examine(&mut self, a: usize) -> W36 {
        let (lo, hi) = self.read_pair(rm::GUEST.offset + 8 * a);
        join36(lo, hi)
    }

    pub fn guest_words(&mut self, n: usize) -> Vec<W36> {
        self.words(rm::GUEST.offset, 0, n)
    }

    pub fn set_alu(&mut self, index: usize, v: W40) {
        self.write_pair(rm::ALU_REGS.offset + 8 * index, split40(v));
    }

    pub fn set_cram(&mut self, n: usize, bits: u128) {
        for (k, w) in split_cram(bits).into_iter().enumerate() {
            self.regs.write32(rm::CRAM.offset + 16 * n + 4 * k, w);
        }
    }

    /// All microwords of CRAM.
    pub fn cram_words(&mut self) -> Vec<u128> {
        let mut buf = vec![0u32; rm::CRAM.depth];
        for k in (0..buf.len()).step_by(256) {
            self.regs
                .read_many(rm::CRAM.offset + 4 * k, &mut buf[k..k + 256]);
        }
        buf.chunks(4)
            .map(|c| join_cram([c[0], c[1], c[2], c[3]]))
            .collect()
    }

    /// All words of the dispatch ROM.
    pub fn drom_words(&mut self) -> Vec<u64> {
        self.words(rm::DROM.offset, 0, rm::DROM.depth / 2)
            .into_iter()
            .map(W36::get)
            .collect()
    }

    /// The state after the last microcycle, in the form of the record of
    /// the model, with the bus state (S_BUS). The fields of the log of the
    /// bus and the devices are 0: the session compares the I/O cycles
    /// through IO_REQUEST. The ticks are 0: the core does not count them.
    pub fn read_state(&mut self) -> Result<UCycle, String> {
        let mut s = [0u32; 21];
        self.regs.read_many(rm::S_UPC.offset, &mut s);
        let at = |r: plio::Reg| s[(r.offset - rm::S_UPC.offset) / 4];
        let w36 = |lo: plio::Reg| join36(at(lo), s[(lo.offset - rm::S_UPC.offset) / 4 + 1]);
        let mut alu = [0u32; 34];
        self.regs.read_many(rm::ALU_REGS.offset, &mut alu);
        let mut stack = [0u32; 16];
        self.regs.read_many(rm::STACK.offset, &mut stack);
        let flags = self.regs.read32(rm::FLAGS.offset);
        let csl = self.regs.read32(rm::CSL.offset);
        let status = self.status();
        let (cycles, instructions) = self.counts();
        self.check()?;
        let upc = at(rm::S_UPC);
        let scfe = at(rm::S_SC_FE);
        let irxr = at(rm::S_IR_XR);
        let vc = at(rm::S_VMA_CYCLE);
        let apr = at(rm::S_APR);
        let log = at(rm::S_LOG);
        let mut r = [W40::ZERO; 16];
        for (k, v) in r.iter_mut().enumerate() {
            *v = join40(alu[2 * k], alu[2 * k + 1]);
        }
        Ok(UCycle {
            cycles,
            instructions,
            upc: rm::s_upc::UPC.get(upc),
            sp: rm::s_upc::SP.get(upc),
            stack: stack.map(|v| v & 0o7777),
            r,
            q: join40(alu[32], alu[33]),
            dp: w36(rm::S_DP_LO),
            sc: rm::s_sc_fe::SC.get(scfe),
            fe: rm::s_sc_fe::FE.get(scfe),
            ir: rm::s_ir_xr::IR.get(irxr),
            xr: rm::s_ir_xr::XR.get(irxr),
            blocks: rm::s_ir_xr::BLOCKS.get(irxr),
            vma: w36(rm::S_VMA_LO),
            vma_flags: rm::s_vma_cycle::VMA_FLAGS.get(vc),
            cycle: rm::s_vma_cycle::CYCLE.get(vc),
            mb: w36(rm::S_MB_LO),
            flags: rm::flags::VALUE.get(flags),
            apr_enables: w36(rm::S_APR_EN_LO),
            apr_flags: rm::s_apr::APR_FLAGS.get(apr),
            pi: w36(rm::S_PI_LO),
            writes: rm::s_log::WRITES.get(log),
            ram_address: rm::s_log::RAM_ADDRESS.get(log),
            mem_address: rm::s_mem_address::ADDRESS.get(at(rm::S_MEM_ADDRESS)),
            ram_word: w36(rm::S_RAM_WORD_LO),
            csl: (csl & 0o177) | u32::from(status.halt_loop) << 7,
            latches: rm::s_latches::LATCHES.get(at(rm::S_LATCHES)),
            bus: rm::s_bus::BUS.get(at(rm::S_BUS)),
            e603: rm::s_apr::E603.get(apr),
            ..UCycle::default()
        })
    }

    /// TICK_MODE.MODE (decision 62).
    pub fn tick_mode(&mut self) -> u32 {
        rm::tick_mode::MODE.get(self.regs.read32(rm::TICK_MODE.offset))
    }

    /// TICK_MODE. The write is lost while the core runs or waits
    /// (decision 63).
    pub fn set_tick_mode(&mut self, mode: u32) {
        self.regs
            .write32(rm::TICK_MODE.offset, mode & rm::tick_mode::MODE.mask());
    }

    /// The four counters: one burst of 5 reads from MSEC to TIME_HI. The
    /// read of TIME_LO latches TIME_HI. MSEC, MSEC_REM and TIME_REM have no
    /// latch, so the four agree only while no event comes: in OFF, or in
    /// DEVICE while the core is stopped (decision 62).
    pub fn counters(&mut self) -> Result<Counters, String> {
        let mut v = [0u32; 5];
        self.regs.read_many(rm::MSEC.offset, &mut v);
        self.check()?;
        Ok(Counters::of_words(&v))
    }

    /// The time base: one burst of 10 reads from MSEC to INC_M. An error
    /// if `Increment::new` does not take Q, R and D, if A, B or M is not
    /// that of `Increment::new(Q, R, D)`, or if `TimeBase::set` does not
    /// take the counters.
    pub fn time_base(&mut self) -> Result<TimeBase, String> {
        let mut v = [0u32; 10];
        self.regs.read_many(rm::MSEC.offset, &mut v);
        self.check()?;
        let at = |r: plio::Reg| v[(r.offset - rm::MSEC.offset) / 4];
        let q = u64::from(rm::inc_q::Q.get(at(rm::INC_Q)));
        let r = u64::from(rm::inc_rd::R.get(at(rm::INC_RD)));
        let d = u64::from(rm::inc_rd::D.get(at(rm::INC_RD)));
        let a = u64::from(rm::inc_a::A.get(at(rm::INC_A)));
        let b = u64::from(rm::inc_b::B.get(at(rm::INC_B)));
        let m = u64::from(rm::inc_m::M.get(at(rm::INC_M)));
        let inc = Increment::new(q, r, d)
            .map_err(|e| format!("the increment of the core, Q {q} R {r} D {d}: {e}"))?;
        if inc.msec_parts() != (a, b, m) {
            let (ia, ib, im) = inc.msec_parts();
            return Err(format!(
                "the increment of the core: A {a} B {b} M {m}, not A {ia} B {ib} M {im} of Q {q} R {r} D {d}"
            ));
        }
        let c = Counters::of_words(&v[..5]);
        let mut t = TimeBase::new(inc);
        t.set(c.time, c.time_rem, c.msec, c.msec_rem)
            .map_err(|e| format!("the counters of the core: {e}"))?;
        Ok(t)
    }

    /// The increment registers: INC_Q, INC_RD, INC_A, INC_B and INC_M. The
    /// writes are lost while the core runs or waits, and in WALL (decision
    /// 63). They change no counter.
    pub fn set_increment(&mut self, inc: &Increment) {
        let (q, r, d) = inc.ns_parts();
        let (a, b, m) = inc.msec_parts();
        let field = |f: plio::Field, x: u64| f.put(0, x as u32).unwrap_or(0);
        let rd = field(rm::inc_rd::R, r) | field(rm::inc_rd::D, d);
        for (reg, v) in [
            (rm::INC_Q, field(rm::inc_q::Q, q)),
            (rm::INC_RD, rd),
            (rm::INC_A, field(rm::inc_a::A, a)),
            (rm::INC_B, field(rm::inc_b::B, b)),
            (rm::INC_M, field(rm::inc_m::M, m)),
        ] {
            self.regs.write32(reg.offset, v);
        }
    }

    /// The store of the four counters (decision 62): MSEC, MSEC_REM,
    /// TIME_REM and TIME_LO go to staging registers, and the write of
    /// TIME_HI, the last one, stores the four in one clock.
    pub fn set_counters(&mut self, t: &TimeBase) {
        let field = |f: plio::Field, x: u64| f.put(0, x as u32).unwrap_or(0);
        for (reg, v) in [
            (rm::MSEC, field(rm::msec::COUNT, t.msec())),
            (rm::MSEC_REM, field(rm::msec_rem::REMAINDER, t.msec_rem())),
            (rm::TIME_REM, field(rm::time_rem::REMAINDER, t.ns_rem())),
            (rm::TIME_LO, t.ns() as u32),
            (rm::TIME_HI, (t.ns() >> 32) as u32),
        ] {
            self.regs.write32(reg.offset, v);
        }
    }

    /// A change of the increment (decision 64; docs/pl-core.md, "Run
    /// loop"): read the increments and the counters of the core into a
    /// `TimeBase`, scale its remainders with `TimeBase::set_increment`,
    /// write the five increment registers, then the four counters with
    /// TIME_HI last. The core must be stopped, must not wait, and must have
    /// TICK_MODE DEVICE or OFF. Returns the new time base.
    pub fn change_increment(&mut self, inc: Increment) -> Result<TimeBase, String> {
        let st = self.status();
        self.check()?;
        if st.running || st.waits() || st.bad_write {
            return Err(format!(
                "the change of the increment needs a core that is stopped and does not wait (RUNNING {} IO_WAIT {} DEV_WAIT {} BAD_WRITE {})",
                u8::from(st.running),
                u8::from(st.io_wait),
                u8::from(st.dev_wait),
                u8::from(st.bad_write)
            ));
        }
        let mode = self.tick_mode();
        if mode == rm::tick_mode::mode::WALL {
            return Err(
                "the change of the increment needs TICK_MODE DEVICE or OFF, not WALL".into(),
            );
        }
        let mut t = self.time_base()?;
        t.set_increment(inc);
        self.set_increment(&inc);
        self.set_counters(&t);
        let st = self.status();
        self.check()?;
        if st.bad_write {
            return Err("BAD_WRITE after the writes of the time base".into());
        }
        Ok(t)
    }

    /// The trace: 1024 entries of 4 words, the oldest first.
    pub fn trace(&mut self) -> Vec<[u32; 4]> {
        let mut buf = vec![0u32; rm::TRACE.depth];
        for k in (0..buf.len()).step_by(256) {
            self.regs
                .read_many(rm::TRACE.offset + 4 * k, &mut buf[k..k + 256]);
        }
        buf.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
    }
}
