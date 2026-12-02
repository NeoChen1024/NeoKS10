//! The driver of the core in the PL through the registers of block `ks10`
//! (spec/regmap.toml, version 6): identification, run control, the master
//! reset, the ports of the state and of the page table, the stop record
//! (STATUS to IO_DATA), the I/O mailbox (IO_REQUEST, IO_DATA, IO_REPLY),
//! the device side (BUS_REQ, DEADLINE, CTY_WATCH, DEV_REPLY), and the read
//! of the state in the form of the record of the model (`UCycle`).

use ks10_core_uop::alu::W40;
use ks10_core_uop::ucycle::UCycle;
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
