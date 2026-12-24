//! The record of a microcycle (`ks10_ucycle` of
//! archive/ucode-core/spec/capi.toml) and a stepper that gives it after
//! each microcycle (archive/ucode-core/docs/pl-core.md, "Verification").
//! The C interface (`ks10-capi`) and the driver (`ks10-pl`) of the
//! archived core used this record.
//!
//! The fields have the forms of `ks10_ucycle`; guest words are [`W36`],
//! the 2901 registers and Q are [`W40`].

use std::path::Path;

use crate::alu::W40;
use crate::machine::{CycleLog, Machine, RAM_FILE_WORDS};
use crate::record;
use ks10_machine::boot::{self, BootError, PreBoot};
use ks10_machine::bus::ReadCycle;
use ks10_machine::console::{CTYIN, Script};
use pdp10::{Half, W36};

/// The watch of the CTY input in the form of the register `CTY_WATCH` of
/// the core (archive/ucode-core/docs/pl-core.md, decision 47): ENABLE (bit 31) with the
/// address of word 32 in bits 21 to 0.
pub const CTY_WATCH_ENABLE: u32 = 1 << 31;

/// The record of a microcycle: the state after it and its log. Each field
/// is the field of the same name of `ks10_ucycle` (archive/ucode-core/spec/capi.toml).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UCycle {
    pub cycles: u64,
    pub ticks: u64,
    pub instructions: u64,
    pub upc: u32,
    pub sp: u32,
    pub stack: [u32; 16],
    pub r: [W40; 16],
    pub q: W40,
    pub dp: W36,
    pub sc: u32,
    pub fe: u32,
    pub ir: u32,
    pub xr: u32,
    pub blocks: u32,
    pub vma: W36,
    pub vma_flags: u32,
    pub cycle: u32,
    pub mb: W36,
    pub flags: u32,
    pub apr_enables: W36,
    pub apr_flags: u32,
    pub pi: W36,
    pub bus: u32,
    pub writes: u32,
    pub ram_address: u32,
    pub mem_address: u32,
    pub io: u32,
    pub io_address: u32,
    pub io_word: W36,
    pub io_write_address: u32,
    pub io_data: W36,
    pub events: u32,
    pub bus_req: u32,
    pub io_bus_req: u32,
    pub io_deadline: u64,
    pub device_writes: u64,
    pub ram_word: W36,
    pub csl: u32,
    pub latches: u32,
    pub e603: u32,
    pub time_ns: u64,
    pub time_rem: u64,
    pub msec: u64,
    pub msec_rem: u64,
    pub tick: u64,
}

/// A bit of a packed field.
fn bit(on: bool, n: u32) -> u32 {
    u32::from(on) << n
}

impl UCycle {
    /// The record of the microcycle that `m` just ran. `log` is the log of
    /// that microcycle, `device_writes` the number of device writes in it.
    pub fn of(m: &Machine, log: &CycleLog, device_writes: usize) -> Self {
        let f = m.vma_flags;
        let c = m.cycle;
        let b = &m.bus;
        let csl = &m.csl;
        let e = m.e603;
        let (mut io, mut io_address, mut io_word) = (0, 0, W36::ZERO);
        if let Some(r) = log.io_read {
            let (wru, vector, level) = match r.cycle {
                ReadCycle::Read { .. } => (false, false, 0),
                ReadCycle::Wru { level } => (true, false, level),
                ReadCycle::Vector { level, .. } => (false, true, level),
            };
            io |= 1
                | bit(wru, 1)
                | bit(vector, 2)
                | bit(r.byte, 3)
                | u32::from(level & 7) << 4
                | bit(r.answer.is_some(), 7)
                | bit(r.answer.is_some_and(|a| a.sets_latch), 8);
            io_address = r.address;
            io_word = r.answer.map_or(W36::ZERO, |a| a.word);
        }
        let (mut io_write_address, mut io_data) = (0, W36::ZERO);
        if let Some(w) = log.io_write {
            io |= bit(true, 16) | bit(w.byte, 17) | bit(w.taken, 18);
            (io_write_address, io_data) = (w.address, w.data);
        }
        UCycle {
            cycles: m.cycles,
            ticks: m.ticks,
            instructions: m.instructions,
            upc: u32::from(m.upc),
            sp: u32::from(m.sp),
            stack: m.stack.map(u32::from),
            r: m.alu.reg,
            q: m.alu.q,
            dp: log.dp,
            sc: u32::from(m.sc),
            fe: u32::from(m.fe),
            ir: u32::from(m.ir) << 4 | u32::from(m.ac),
            xr: u32::from(m.xr) | bit(m.indirect, 4),
            blocks: u32::from(m.cur_block) | u32::from(m.prev_block) << 3,
            vma: m.vma,
            vma_flags: bit(f.user, 0)
                | bit(f.fetch, 1)
                | bit(f.physical, 2)
                | bit(f.previous, 3)
                | bit(f.io, 4)
                | bit(f.wru, 5)
                | bit(f.vector, 6)
                | bit(f.io_byte, 7)
                | bit(f.extended, 8),
            cycle: bit(c.read, 0)
                | bit(c.write_test, 1)
                | bit(c.write, 2)
                | bit(c.cache_inhibit, 3)
                | bit(m.memory_cycle, 4),
            mb: m.mb,
            flags: record::flag_half(m.flags).get() as u32,
            apr_enables: m.apr_enables,
            apr_flags: u32::from(m.apr_flags),
            pi: m.pi,
            bus: bit(b.io_latch, 0) | bit(b.io_latch_skip, 1) | bit(b.read_pending, 2),
            writes: bit(log.ram_write.is_some(), 0)
                | bit(log.mem_write.is_some(), 1)
                | bit(log.page_write, 2),
            ram_address: log.ram_write.map_or(0, u32::from),
            mem_address: log.mem_write.unwrap_or(0),
            io,
            io_address,
            io_word,
            io_write_address,
            io_data,
            events: bit(log.int_10, 0) | bit(log.corrected, 1),
            bus_req: u32::from(m.io.requests()),
            io_bus_req: u32::from(log.io_bus_req),
            io_deadline: log.io_deadline,
            device_writes: device_writes as u64,
            ram_word: log
                .ram_write
                .map_or(W36::ZERO, |a| m.ram_file[usize::from(a)]),
            csl: bit(csl.run, 0)
                | bit(csl.cont, 1)
                | bit(csl.execute, 2)
                | bit(csl.trap_en, 3)
                | bit(csl.one_ms_en, 4)
                | bit(csl.cache_en, 5)
                | bit(csl.io_data_cycle, 6)
                | bit(csl.halt_loop, 7),
            latches: bit(m.interrupt_req, 0)
                | bit(m.one_ms, 1)
                | bit(m.one_ms_sync, 2)
                | bit(m.trap_cycle, 3)
                | bit(m.int_latched, 4)
                | bit(m.one_ms_latched, 5)
                | bit(m.nxm_err, 6)
                | bit(m.bad_data_err, 7)
                | u32::from(m.bus_requests & 0o177) << 8
                | bit(m.page_write_en, 16)
                | bit(m.vma_sweep, 17)
                | bit(m.xr_prev, 18)
                | bit(m.pxct.on, 20)
                | u32::from(m.pxct.bits & 15) << 24,
            // Each line of E603 is defined (archive/ucode-core/docs/pl-core.md, decision 30):
            // bits 9 to 12 are 1.
            e603: bit(e.func_01, 0)
                | bit(e.carry_02, 1)
                | bit(e.carry_out, 2)
                | bit(e.fl_02, 3)
                | bit(e.qr_37, 4)
                | 0o36 << 8,
            time_ns: m.time.ns(),
            time_rem: m.time.ns_rem(),
            msec: m.time.msec(),
            msec_rem: m.time.msec_rem(),
            tick: u64::from(log.tick),
        }
    }

    /// The value of the field `name` of `ks10_ucycle` that is not an array,
    /// as the C interface gives it. `None` for another name.
    pub fn raw(&self, name: &str) -> Option<u64> {
        Some(match name {
            "cycles" => self.cycles,
            "ticks" => self.ticks,
            "instructions" => self.instructions,
            "upc" => self.upc.into(),
            "sp" => self.sp.into(),
            "q" => self.q.get(),
            "dp" => self.dp.get(),
            "sc" => self.sc.into(),
            "fe" => self.fe.into(),
            "ir" => self.ir.into(),
            "xr" => self.xr.into(),
            "blocks" => self.blocks.into(),
            "vma" => self.vma.get(),
            "vma_flags" => self.vma_flags.into(),
            "cycle" => self.cycle.into(),
            "mb" => self.mb.get(),
            "flags" => self.flags.into(),
            "apr_enables" => self.apr_enables.get(),
            "apr_flags" => self.apr_flags.into(),
            "pi" => self.pi.get(),
            "bus" => self.bus.into(),
            "writes" => self.writes.into(),
            "ram_address" => self.ram_address.into(),
            "mem_address" => self.mem_address.into(),
            "io" => self.io.into(),
            "io_address" => self.io_address.into(),
            "io_word" => self.io_word.get(),
            "io_write_address" => self.io_write_address.into(),
            "io_data" => self.io_data.get(),
            "events" => self.events.into(),
            "bus_req" => self.bus_req.into(),
            "io_bus_req" => self.io_bus_req.into(),
            "io_deadline" => self.io_deadline,
            "device_writes" => self.device_writes,
            "ram_word" => self.ram_word.get(),
            "csl" => self.csl.into(),
            "latches" => self.latches.into(),
            "e603" => self.e603.into(),
            "time_ns" => self.time_ns,
            "time_rem" => self.time_rem,
            "msec" => self.msec,
            "msec_rem" => self.msec_rem,
            "tick" => self.tick,
            _ => return None,
        })
    }
}

/// The model, stepped one microcycle at a time with a [`UCycle`] after
/// each, and the console actions between microcycles (the functions of
/// `ks10_uop_*` in archive/ucode-core/spec/capi.toml). After a stop of the model, the stepper
/// stays stopped.
pub struct Stepper {
    m: Machine,
    stop: Option<String>,
    /// The memory keeps the log of the device writes while this is true.
    logging: bool,
    /// The device writes of the last step: address and word.
    device: Vec<(u32, W36)>,
    /// The answers that the host types on the CTY ([`Stepper::script_tick`]).
    script: Script,
}

impl Stepper {
    /// A stepper around `m`.
    pub fn new(m: Machine) -> Self {
        Stepper {
            m,
            stop: None,
            logging: false,
            device: Vec::new(),
            script: Script::default(),
        }
    }

    /// The machine.
    pub fn machine(&self) -> &Machine {
        &self.m
    }

    /// The machine, for a function of the model that the stepper does not
    /// have.
    pub fn machine_mut(&mut self) -> &mut Machine {
        &mut self.m
    }

    /// The reason of a stop of the model, if it stopped.
    pub fn stop_text(&self) -> Option<&str> {
        self.stop.as_deref()
    }

    /// Mark the model as stopped with `text` (a stop that a function of the
    /// machine left for the next step).
    pub fn set_stop(&mut self, text: String) {
        self.stop = Some(text);
    }

    /// Forget a stop (after a master reset of the machine).
    pub fn clear_stop(&mut self) {
        self.stop = None;
    }

    /// The device writes of the last [`Stepper::step`].
    pub fn device_writes(&self) -> &[(u32, W36)] {
        &self.device
    }

    /// Keep the log of the device writes ([`Stepper::step`] turns it on).
    pub fn log_device_writes(&mut self, on: bool) {
        if self.logging != on {
            self.m.memory.log_device_writes(on);
            self.logging = on;
        }
    }

    /// One microcycle. `Err` with the reason if the model stops, now or
    /// before.
    pub fn step(&mut self) -> Result<UCycle, String> {
        if let Some(s) = &self.stop {
            return Err(s.clone());
        }
        self.log_device_writes(true);
        // A word that does not reach the step of the data path (a page
        // fail) has no I/O cycle and no devices: its requests are those
        // before it.
        self.m.log = CycleLog {
            io_bus_req: self.m.io.requests(),
            ..CycleLog::default()
        };
        let r = self.m.step();
        self.device.clear();
        for a in self.m.memory.take_device_log() {
            let w = self.m.memory.get(a as usize).unwrap_or(W36::ZERO);
            self.device.push((a, w));
        }
        if let Err(s) = r {
            let text = s.to_string();
            self.stop = Some(text.clone());
            return Err(text);
        }
        let log = self.m.log;
        Ok(UCycle::of(&self.m, &log, self.device.len()))
    }

    /// Write word `address` of the RAM file. False for an address outside it.
    pub fn set_ram_file(&mut self, address: usize, w: W36) -> bool {
        if address >= RAM_FILE_WORDS {
            return false;
        }
        self.m.ram_file[address] = w;
        true
    }

    /// Write word `address` of main memory. False outside memory.
    pub fn deposit(&mut self, address: usize, w: W36) -> bool {
        self.m.memory.set(address, w)
    }

    /// Word `address` of main memory. `None` outside memory.
    pub fn examine(&self, address: usize) -> Option<W36> {
        self.m.memory.get(address)
    }

    /// Set 2901 register `index` (0 to 15), or Q for 16. False for another
    /// index.
    pub fn set_alu(&mut self, index: usize, v: W40) -> bool {
        match index {
            0..16 => self.m.alu.reg[index] = v,
            16 => self.m.alu.q = v,
            _ => return false,
        }
        true
    }

    /// Set the program flags from the left half of a PC word
    /// (`record::flag_half`). False if a bit is not a flag.
    pub fn set_flags(&mut self, flags: Half) -> bool {
        if record::flag_half(record::flags_of_half(flags)) != flags {
            return false;
        }
        self.m.flags = record::flags_of_half(flags);
        true
    }

    /// A tick of the 1 ms timer (`Machine::millisecond`).
    pub fn millisecond(&mut self) {
        self.m.millisecond();
    }

    /// Set `ucycle_ns` to `q` + `r`/`d` ns (`Machine::set_ucycle_ns`).
    /// False for a value out of range.
    pub fn set_ucycle_ns(&mut self, q: u64, r: u64, d: u64) -> bool {
        match ks10_machine::time::Increment::new(q, r, d) {
            Ok(i) => {
                self.m.set_ucycle_ns(i);
                true
            }
            Err(_) => false,
        }
    }

    /// Set the counters of the time base (`TimeBase::set`). False for a
    /// value out of range.
    pub fn set_time(&mut self, ns: u64, ns_rem: u64, msec: u64, msec_rem: u64) -> bool {
        self.m.time.set(ns, ns_rem, msec, msec_rem).is_ok()
    }

    /// Set the console inputs from bits 0 to 6 of `ks10_ucycle.csl`. False
    /// for other bits.
    pub fn set_console(&mut self, bits: u32) -> bool {
        if bits & !0o177 != 0 {
            return false;
        }
        let on = |n: u32| bits >> n & 1 != 0;
        let c = &mut self.m.csl;
        (c.run, c.cont, c.execute, c.trap_en) = (on(0), on(1), on(2), on(3));
        (c.one_ms_en, c.cache_en, c.io_data_cycle) = (on(4), on(5), on(6));
        true
    }

    /// The deadline and the watch that the PS gives the core
    /// (archive/ucode-core/docs/pl-core.md, decisions 42 and 47): [`Machine::device_deadline`],
    /// and [`CTY_WATCH_ENABLE`] with the address of word 32 while host
    /// input waits (`Console::input` not empty), else 0. The model reads
    /// word 32 for the next input only then (`Console::deadline`).
    pub fn device_deadline(&self) -> (u64, u32) {
        let watch = if self.m.cty.input.is_empty() {
            0
        } else {
            CTY_WATCH_ENABLE | CTYIN
        };
        (self.m.device_deadline(), watch)
    }

    /// The bus request lines of the devices now (`Io::requests`): level n
    /// in bit 7 − n.
    pub fn bus_requests(&self) -> u8 {
        self.m.io.requests()
    }

    /// The text that the 8080 printed on the CTY.
    pub fn cty_output(&self) -> &[u8] {
        &self.m.cty.output
    }

    /// Type `text` on the CTY after `prompt` appears in its output
    /// (`Script::answer`).
    pub fn script_answer(&mut self, prompt: &str, text: &str) {
        self.script.answer(prompt, text);
    }

    /// The script between instructions, at the instruction count of the
    /// model (`Script::tick`). True if it gave the console new input: the
    /// deadline and the watch can change.
    pub fn script_tick(&mut self) -> bool {
        let m = &mut self.m;
        let n = m.cty.input.len();
        self.script.tick(m.instructions, &mut m.cty);
        m.cty.input.len() != n
    }

    /// Attach the disk image `path` to drive `unit` of the disk RH11, for
    /// reading and writing. An error if the file does not open or the
    /// unit does not exist.
    pub fn attach_disk(&mut self, unit: usize, path: &Path) -> Result<(), String> {
        if unit >= ks10_machine::rh11::DRIVES {
            return Err(format!("no drive {unit}"));
        }
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.m.io.disk.attach(unit, f, false);
        Ok(())
    }

    /// The disk part of the console command BT for drive `unit`
    /// (`boot::boot_disk_load`): the pre-boot of the monitor at 1000 and
    /// the words 36 to 40. No microcode load, no master reset, no start
    /// and no microcycle. The device writes of the load are not writes of
    /// the next step.
    pub fn boot_disk_load(&mut self, unit: u16) -> Result<(), BootError> {
        let r = boot::boot_disk_load(&mut self.m, unit, PreBoot::Monitor);
        self.m.memory.take_device_log();
        r
    }

    /// Set the console data word: the console instruction register, I/O
    /// address 0,,200000, which EXECUTE reads.
    pub fn set_console_data(&mut self, w: W36) {
        self.m.csl.data = w;
    }
}
