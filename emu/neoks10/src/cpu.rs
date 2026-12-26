//! The processor of a run: the software processor (`ks10-core-soft`), the
//! microcode-level model (`ks10-core-uop`) or the core in the PL
//! (`ks10-core-pl`), with the same devices of
//! `ks10-machine` (docs/emulator.md, "Program structure").

use std::path::Path;

use ks10_machine::boot::{self, BootError};
use ks10_machine::console::Console;
use ks10_machine::debug::{Debug, Hit};
use ks10_machine::memory::{ControllerState, Memory};
use ks10_machine::state::ProcState;
use ks10_machine::time::Increment;
use ks10_machine::unibus::Io;
use pdp10::{Half, W36};
use serde::{Deserialize, Serialize};

/// The processor of a run (`[machine] cpu`, `run --cpu`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Soft,
    Uop,
    /// The pipelined core in the PL.
    Pl,
}

impl Kind {
    pub fn parse(s: &str) -> Result<Kind, String> {
        match s {
            "soft" => Ok(Kind::Soft),
            "uop" => Ok(Kind::Uop),
            "pl" => Ok(Kind::Pl),
            _ => Err(format!("cpu \"{s}\": soft, uop or pl expected")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Soft => "soft",
            Kind::Uop => "uop",
            Kind::Pl => "pl",
        }
    }
}

/// The most microcycles of one instruction of the model in `step`. The
/// longest instruction of the ITS boot is a BLT that clears memory: about
/// 1.05 million microcycles (`ks10-core-uop/tests/its_boot.rs`).
const STALL_CYCLES: u64 = 10_000_000;

pub enum Cpu {
    Soft(Box<ks10_core_soft::Machine>),
    Uop(Box<ks10_core_uop::machine::Machine>),
    Pl(Box<ks10_core_pl::Machine>),
}

/// A processor for the functions that are the same on `Cpu::Soft` and `Cpu::Pl`:
/// the machine of the core in the PL is one of `ks10-core-soft`.
enum View<'a> {
    Soft(&'a ks10_core_soft::Machine),
    Uop(&'a ks10_core_uop::machine::Machine),
}

enum ViewMut<'a> {
    Soft(&'a mut ks10_core_soft::Machine),
    Uop(&'a mut ks10_core_uop::machine::Machine),
}

impl Cpu {
    /// `model` is the Verilator model for [`Kind::Pl`]; `None` takes the board.
    pub fn new(kind: Kind, model: Option<&Path>) -> Result<Cpu, String> {
        Ok(match kind {
            Kind::Soft => Cpu::Soft(Box::new(ks10_core_soft::Machine::new())),
            Kind::Pl => Cpu::Pl(Box::new(match model {
                Some(p) => ks10_core_pl::Machine::on_model(p)?,
                None => ks10_core_pl::Machine::on_board()?,
            })),
            // The control RAM has the ITS microcode from the start. The
            // 8080 resets the machine at power up (hcore.m80, PWRUP: MRINT,
            // "DOES RESET AND SETS DEFAULT PARITY & TRAPS") **[its]**: the
            // microcode reaches the halt loop, and the 1 ms clock, the cache
            // and the traps are on, as on the software processor. An error
            // of the reset comes with the next step.
            Kind::Uop => {
                let mut m = Box::new(ks10_core_uop::machine::Machine::its(
                    ks10_core_uop::alu::W40::ZERO,
                ));
                boot::Processor::master_reset(&mut *m);
                Cpu::Uop(m)
            }
        })
    }

    fn view(&self) -> View<'_> {
        match self {
            Cpu::Soft(m) => View::Soft(m),
            Cpu::Pl(m) => View::Soft(m),
            Cpu::Uop(m) => View::Uop(m),
        }
    }

    fn view_mut(&mut self) -> ViewMut<'_> {
        match self {
            Cpu::Soft(m) => ViewMut::Soft(m),
            Cpu::Pl(m) => ViewMut::Soft(m),
            Cpu::Uop(m) => ViewMut::Uop(m),
        }
    }

    /// The core in the PL: what it did, for `--stats`.
    pub fn pl_stats(&mut self) -> Option<String> {
        let Cpu::Pl(m) = self else {
            return None;
        };
        let (clocks, io) = m.clocks();
        let c = m.counts;
        Some(format!(
            "{} instructions in the logic, {:.3} clocks for each one with the waits for the PS, {:.3} without; {} I/O instructions, {} steps on the PS, {} starts",
            c.logic,
            clocks as f64 / c.logic.max(1) as f64,
            (clocks - io) as f64 / c.logic.max(1) as f64,
            c.io,
            c.on_the_ps,
            c.starts,
        ))
    }

    pub fn kind(&self) -> Kind {
        match self {
            Cpu::Soft(_) => Kind::Soft,
            Cpu::Uop(_) => Kind::Uop,
            Cpu::Pl(_) => Kind::Pl,
        }
    }

    /// The instruction count. The record stamps inputs with it, and the
    /// waits of a script count it (docs/time.md, "Records and
    /// checkpoints").
    pub fn count(&self) -> u64 {
        match self.view() {
            View::Soft(m) => m.count,
            View::Uop(m) => m.instructions,
        }
    }

    pub fn console(&self) -> &Console {
        match self.view() {
            View::Soft(m) => &m.console,
            View::Uop(m) => &m.cty,
        }
    }

    pub fn console_mut(&mut self) -> &mut Console {
        match self.view_mut() {
            ViewMut::Soft(m) => &mut m.console,
            ViewMut::Uop(m) => &mut m.cty,
        }
    }

    /// The memory with its controller.
    pub fn memory(&self) -> &Memory {
        match self.view() {
            View::Soft(m) => &m.mem,
            View::Uop(m) => &m.memory,
        }
    }

    pub fn memory_mut(&mut self) -> &mut Memory {
        match self.view_mut() {
            ViewMut::Soft(m) => &mut m.mem,
            ViewMut::Uop(m) => &mut m.memory,
        }
    }

    /// The devices, for an input of the host.
    pub fn io(&mut self) -> &mut Io {
        self.settle();
        match self.view_mut() {
            ViewMut::Soft(m) => &mut m.io,
            ViewMut::Uop(m) => &mut m.io,
        }
    }

    pub fn io_ref(&self) -> &Io {
        match self.view() {
            View::Soft(m) => &m.io,
            View::Uop(m) => &m.io,
        }
    }

    /// Complete the state of the devices ([`ks10_core_soft::machine::Machine::settle`]).
    pub fn settle(&mut self) {
        if let ViewMut::Soft(m) = self.view_mut() {
            m.settle();
        }
    }

    /// The state of a checkpoint (docs/checkpoint.md): the processor, the
    /// memory, the console and the devices. The model must be at an
    /// instruction boundary or in the halt loop. For the devices, the caller
    /// does [`Cpu::settle`] before it.
    pub fn machine_state(&self) -> Result<(ProcState, &Memory, &Console, &Io), String> {
        match self.view() {
            View::Soft(m) => Ok((m.processor_state(), &m.mem, &m.console, &m.io)),
            View::Uop(m) => Ok((m.processor_state()?, &m.memory, &m.cty, &m.io)),
        }
    }

    /// Set the state of a checkpoint; the images are not in it. A new model
    /// is in the halt loop after the reset of `Cpu::new`, with the
    /// constants of the microcode; it stays there if the processor did
    /// not run (`running`). A state of the other processor keeps the
    /// time setting of this one (docs/time.md, "Records and
    /// checkpoints"): the software processor keeps its rate and takes its
    /// last tick from the MSEC counter, rounded to an instruction; the
    /// model keeps its `ucycle_ns` and takes `time_ns` and the MSEC
    /// counter of the state, which the software processor rounds to a
    /// count of 4.1 MHz.
    pub fn set_machine_state(
        &mut self,
        s: &ProcState,
        mem: &[W36],
        controller: &ControllerState,
        console: Console,
        io: Io,
        running: bool,
    ) -> Result<(), String> {
        match self.view_mut() {
            ViewMut::Soft(m) => {
                let mut s = s.clone();
                if s.per_ms == 0 {
                    s.per_ms = m.timer.per_ms;
                    // The part of the millisecond since the tick: the MSEC
                    // counter in instructions of the rate.
                    let since = (u64::from(s.msec) * s.per_ms) >> 12;
                    s.last_tick = s.count.saturating_sub(since);
                }
                m.set_machine_state(&s, mem, console, io)?;
                m.mem.set_controller_state(controller)
            }
            ViewMut::Uop(m) => {
                if mem.len() != m.memory.len() {
                    return Err(format!(
                        "{} words of memory; this machine has {}",
                        mem.len(),
                        m.memory.len()
                    ));
                }
                m.memory.set_from(0, mem);
                m.memory.set_controller_state(controller)?;
                m.cty = console;
                m.io = io;
                m.set_processor_state(s, running)
            }
        }
    }

    /// The state of the devices changed from outside a step. The model
    /// runs the devices at each instruction, so it needs no call.
    pub fn wake(&mut self) {
        match self {
            Cpu::Soft(m) => m.wake(),
            // The caller can also change the processor.
            Cpu::Pl(m) => {
                m.sync();
                m.wake();
            }
            Cpu::Uop(_) => {}
        }
    }

    /// The 1 ms ticks come from the host (`--pace normal`).
    pub fn set_wall_clock(&mut self, on: bool) {
        match self.view_mut() {
            ViewMut::Soft(m) => m.wall_clock = on,
            ViewMut::Uop(m) => m.wall_clock = on,
        }
    }

    /// One tick of the wall clock; true if the caller must give the
    /// processor instructions before the next one.
    pub fn tick(&mut self) -> bool {
        match self {
            Cpu::Soft(m) => m.tick(),
            Cpu::Pl(m) => m.tick(),
            Cpu::Uop(m) => m.tick(),
        }
    }

    /// The rate of the software processor: instructions in one
    /// millisecond (`--mips`). The model has none.
    pub fn rate(&self) -> Option<u64> {
        match self.view() {
            View::Soft(m) => Some(m.timer.per_ms),
            View::Uop(_) => None,
        }
    }

    /// Set the rate of the software processor.
    pub fn set_rate(&mut self, n: u64) -> Result<(), String> {
        match self.view_mut() {
            ViewMut::Soft(m) => {
                m.timer.per_ms = n;
                Ok(())
            }
            ViewMut::Uop(_) => Err(
                "the rate (--mips) is for --cpu soft; the model takes ucycle_ns (--ucycle-ns)"
                    .into(),
            ),
        }
    }

    /// The time of one microcycle of the model in device time
    /// (docs/time.md). The software processor has none.
    pub fn ucycle_ns(&self) -> Option<Increment> {
        match self {
            Cpu::Soft(_) | Cpu::Pl(_) => None,
            Cpu::Uop(m) => Some(m.time.inc),
        }
    }

    /// Set `ucycle_ns` of the model.
    pub fn set_ucycle_ns(&mut self, inc: Increment) -> Result<(), String> {
        match self {
            Cpu::Soft(_) | Cpu::Pl(_) => Err(
                "ucycle_ns (--ucycle-ns) is for --cpu uop; the software processor takes a rate (--mips)"
                    .into(),
            ),
            Cpu::Uop(m) => {
                m.set_ucycle_ns(inc);
                Ok(())
            }
        }
    }

    /// The virtual time in ns, for `--pace realtime`: for the software
    /// processor its instructions at its rate; for the model `time_ns`.
    pub fn virtual_ns(&self) -> u64 {
        match self.view() {
            View::Soft(m) => {
                let ns = u128::from(m.count) * 1_000_000 / u128::from(m.timer.per_ms.max(1));
                u64::try_from(ns).unwrap_or(u64::MAX)
            }
            View::Uop(m) => m.time.ns(),
        }
    }

    /// One instruction. An error is a stop of the processor, as text.
    pub fn step(&mut self) -> Result<(), String> {
        match self {
            Cpu::Soft(m) => m.step().map_err(soft_stop),
            Cpu::Pl(m) => m.step().map_err(pl_stop),
            Cpu::Uop(m) if halted(m) => m.console_single().map_err(|s| s.to_string()),
            Cpu::Uop(m) => {
                if m.debug.on {
                    let (pc, user) = (m.pc().field(18, 35) as u32, m.flags.user);
                    let word = m.debug.watched(&m.memory);
                    if let Some(h) = m.debug.boundary(m.instructions, pc, user, None, word) {
                        return Err(h.to_string());
                    }
                }
                let start = m.instructions;
                let cycles = m.cycles;
                while m.instructions == start {
                    uop_step(m, |m| m.step().map(|()| 0))?;
                    if m.cycles - cycles > STALL_CYCLES {
                        return Err(format!(
                            "no instruction for {STALL_CYCLES} microcycles, at {:04o}",
                            m.upc
                        ));
                    }
                    // A breakpoint on a physical address stops at the
                    // fetch, before the instruction does more.
                    if m.debug.on
                        && let Some(h @ Hit::Break { .. }) = m.debug.hit
                    {
                        return Err(h.to_string());
                    }
                }
                if m.debug.on
                    && let Some(h) = m.debug.end(m.debug.watched(&m.memory))
                {
                    return Err(h.to_string());
                }
                Ok(())
            }
        }
    }

    /// The stop conditions of the operator.
    pub fn debug(&mut self) -> &mut Debug {
        match self.view_mut() {
            ViewMut::Soft(m) => &mut m.debug,
            ViewMut::Uop(m) => &mut m.debug,
        }
    }

    pub fn debug_ref(&self) -> &Debug {
        match self.view() {
            View::Soft(m) => &m.debug,
            View::Uop(m) => &m.debug,
        }
    }

    /// [`Cpu::step`], and the passes of the idle loop at once up to the
    /// device time `limit`. Returns the passes done at once.
    pub fn step_idle(&mut self, limit: u64) -> Result<u64, String> {
        match self {
            Cpu::Soft(m) => m.step_idle(limit).map_err(soft_stop),
            Cpu::Pl(m) => m.step_idle(limit).map_err(pl_stop),
            // The passes at once must not pass a stop of the operator, as
            // in `ks10-core-soft`.
            Cpu::Uop(m) if m.debug.brk.is_some() || m.debug.watch.is_some() => {
                self.step().map(|()| 0)
            }
            Cpu::Uop(m) if m.debug.stop_at.is_some_and(|n| n <= m.instructions) => {
                self.step().map(|()| 0)
            }
            Cpu::Uop(m) if m.in_idle_loop() => {
                let limit = limit.min(m.debug.stop_at.unwrap_or(u64::MAX));
                uop_step(m, |m| m.step_idle(limit))
            }
            Cpu::Uop(_) => self.step().map(|()| 0),
        }
    }

    /// The processor is in an idle loop: that of ITS, or on the model also
    /// a short loop that leaves the state as it is
    /// (`Machine::in_idle_loop`).
    pub fn idle(&self) -> bool {
        match self.view() {
            View::Soft(m) => m.idle(),
            View::Uop(m) => m.in_idle_loop(),
        }
    }

    /// The core in the PL, which makes the front panel on HDMI.
    pub fn pl(&mut self) -> Option<&mut ks10_core_pl::Machine> {
        match self {
            Cpu::Pl(m) => Some(m),
            _ => None,
        }
    }

    pub fn pc(&self) -> Half {
        match self.view() {
            View::Soft(m) => m.pc,
            View::Uop(m) => m.pc().rh(),
        }
    }

    /// Paging is on, if the processor shows it: the model keeps it in
    /// the microcode state, so it gives `None`.
    pub fn paging(&self) -> Option<bool> {
        match self.view() {
            View::Soft(m) => Some(m.paging),
            View::Uop(_) => None,
        }
    }

    /// Start the program at `addr`: the software processor sets the PC;
    /// the model does the 8080 commands HA (if it runs) and ST.
    pub fn start_at(&mut self, addr: u32) -> Result<(), String> {
        match self.view_mut() {
            ViewMut::Soft(m) => {
                m.pc = Half::wrap(u64::from(addr));
                Ok(())
            }
            ViewMut::Uop(m) => {
                if !halted(m) {
                    m.console_halt().map_err(|s| s.to_string())?;
                }
                boot::Processor::start_at(m, addr);
                m.pending_stop.take().map_or(Ok(()), |s| Err(s.to_string()))
            }
        }
    }

    /// The operator halts the processor: the software processor only
    /// stops; the model does the 8080 command HA, so that it halts at the
    /// end of an instruction.
    pub fn halt(&mut self) -> Result<(), String> {
        match self {
            Cpu::Uop(m) if !halted(m) => m.console_halt().map_err(|s| s.to_string()),
            _ => Ok(()),
        }
    }

    /// Continue after a stop: the model leaves the halt loop with the
    /// 8080 command CO.
    pub fn resume(&mut self) {
        if let Cpu::Uop(m) = self
            && halted(m)
        {
            m.console_continue();
        }
    }

    /// A boot command: `BT` or `MT` with `microcode`, else `LB` or `MB`;
    /// `diag` selects the diagnostic pre-boot of a disk (`BT 1`). The
    /// software processor has no control RAM, so it skips the microcode.
    pub fn boot(
        &mut self,
        disk: bool,
        unit: u16,
        microcode: bool,
        diag: bool,
    ) -> Result<(), BootError> {
        let pre = if diag {
            boot::PreBoot::Diagnostic
        } else {
            boot::PreBoot::Monitor
        };
        match (self, disk) {
            (Cpu::Soft(m), true) => boot::boot_disk_with(m.as_mut(), unit, microcode, pre),
            (Cpu::Soft(m), false) => boot::boot_tape_with(m.as_mut(), unit, microcode),
            (Cpu::Pl(m), true) => boot::boot_disk_with(&mut ***m, unit, microcode, pre),
            (Cpu::Pl(m), false) => boot::boot_tape_with(&mut ***m, unit, microcode),
            (Cpu::Uop(m), true) => boot::boot_disk_with(m.as_mut(), unit, microcode, pre),
            (Cpu::Uop(m), false) => boot::boot_tape_with(m.as_mut(), unit, microcode),
        }
    }

    /// The control RAM, if the processor has one.
    pub fn control_ram(&self) -> Option<&[ks10_core_uop::cram::Microword]> {
        match self {
            Cpu::Soft(_) | Cpu::Pl(_) => None,
            Cpu::Uop(m) => Some(m.cram()),
        }
    }

    /// The control RAM has the ITS microcode; `None` without a control RAM.
    pub fn its_microcode(&self) -> Option<bool> {
        match self {
            Cpu::Soft(_) | Cpu::Pl(_) => None,
            Cpu::Uop(m) => Some(m.its_microcode()),
        }
    }

    /// Load the control RAM as the 8080 does (MEM2CRAM), then start the
    /// microcode (SM): the processor is in the halt loop after it.
    pub fn load_microcode(
        &mut self,
        cram: &[ks10_core_uop::cram::Microword],
    ) -> Result<(), String> {
        match self {
            Cpu::Soft(_) | Cpu::Pl(_) => {
                Err("this processor has no control RAM: use --cpu uop".into())
            }
            Cpu::Uop(m) => {
                m.load_cram(cram);
                boot::Processor::master_reset(m.as_mut());
                Ok(())
            }
        }
    }

    pub fn phys_read(&self, a: u32) -> Option<W36> {
        match self.view() {
            View::Soft(m) => m.mem.get(a as usize),
            View::Uop(m) => m.memory.get(a as usize),
        }
    }

    pub fn phys_write(&mut self, a: u32, w: W36) -> Result<(), String> {
        let ok = match self.view_mut() {
            ViewMut::Soft(m) => m.mem.set(a as usize, w),
            ViewMut::Uop(m) => m.memory.set(a as usize, w),
        };
        ok.then_some(()).ok_or_else(|| format!("{a:o}: no memory"))
    }

    /// AC `k` of the current block.
    pub fn ac(&self, k: usize) -> W36 {
        match self.view() {
            View::Soft(m) => m.ac_get(k, false),
            View::Uop(m) => m.ac(k),
        }
    }

    /// The physical address of a virtual address. The model has no
    /// lookup of the page table for the operator.
    pub fn peek(&self, a: u32, user: bool) -> Result<Option<u32>, String> {
        match self.view() {
            View::Soft(m) => Ok(ks10_core_soft::pager::peek(
                m,
                Half::wrap(u64::from(a)),
                user,
            )),
            View::Uop(_) => Err("a virtual address needs --cpu soft; give a physical one".into()),
        }
    }

    /// The state for `cpu show`: lines of text after the first line, and
    /// the fields for a program.
    pub fn show(&self) -> (String, Vec<(&'static str, serde_json::Value)>) {
        use serde_json::json;
        let acs: Vec<String> = (0..16).map(|k| self.ac(k).halves_text()).collect();
        let ac_text: String = acs
            .chunks(4)
            .enumerate()
            .map(|(k, c)| format!("\nAC {:02o}: {}", 4 * k, c.join("  ")))
            .collect();
        match self.view() {
            View::Soft(m) => {
                // The time base in milliseconds (2^12 units for each).
                let (hi, lo) = m.timer.read(m.count);
                let clock = ((hi.get() << 35) | lo.get()) >> 12;
                let text = format!(
                    "flags {:06o}  clock {clock} ms  paging {}  PI {}\nEBR {}  UBR {}{ac_text}",
                    m.flags.0,
                    if m.paging { "on" } else { "off" },
                    m.pi.word().halves_text(),
                    m.ebr.halves_text(),
                    m.ubr.halves_text(),
                );
                let fields = vec![
                    ("flags", json!(format!("{:06o}", m.flags.0))),
                    ("clock_ms", json!(clock)),
                    ("paging", json!(m.paging)),
                    ("ac", json!(acs)),
                ];
                (text, fields)
            }
            View::Uop(m) => {
                let ucycle = self.ucycle_ns().unwrap_or_default();
                let text = format!(
                    "microcycles {}  micro PC {:04o}  halt loop {}\ntime {} ns  ucycle_ns {ucycle}{ac_text}",
                    m.cycles,
                    m.upc,
                    m.csl.halt_loop,
                    m.time.ns(),
                );
                let fields = vec![
                    ("microcycles", json!(m.cycles)),
                    ("time_ns", json!(m.time.ns())),
                    ("ucycle_ns", json!(ucycle.to_string())),
                    ("upc", json!(format!("{:04o}", m.upc))),
                    ("halt_loop", json!(m.csl.halt_loop)),
                    ("ac", json!(acs)),
                ];
                (text, fields)
            }
        }
    }
}

#[cfg(test)]
impl Cpu {
    /// The software processor, for the tests of the engine.
    pub fn soft(&mut self) -> &mut ks10_core_soft::Machine {
        match self {
            Cpu::Soft(m) => m,
            _ => panic!("the test needs the software processor"),
        }
    }

    pub fn uop_ref(&self) -> &ks10_core_uop::machine::Machine {
        match self {
            Cpu::Uop(m) => m,
            _ => panic!("the test needs the microcode-level model"),
        }
    }

    pub fn soft_ref(&self) -> &ks10_core_soft::Machine {
        match self {
            Cpu::Soft(m) => m,
            _ => panic!("the test needs the software processor"),
        }
    }
}

fn pl_stop(e: ks10_core_pl::Error) -> String {
    match e {
        ks10_core_pl::Error::Stop(s) => soft_stop(s),
        ks10_core_pl::Error::Fault(t) => format!("the core in the PL: {t}"),
    }
}

/// The text of a stop is that of a HALT instruction.
pub fn is_halt(text: &str) -> bool {
    text.starts_with("halt code ")
}

fn soft_stop(s: ks10_core_soft::Stop) -> String {
    use ks10_core_soft::Stop;
    match s {
        Stop::Halt { pc, code } => format!("halt code {code:o} at PC {pc}"),
        Stop::Unimplemented { pc, word } => {
            format!(
                "unimplemented instruction {} at PC {pc}",
                word.halves_text()
            )
        }
        Stop::Limit => "step limit".into(),
        Stop::Debug(h) => h.to_string(),
    }
}

/// The model is halted: the microcode is in the halt loop, and the 8080
/// has not set CONTINUE to leave it (inout, `HALTED`; cmds.m80, COCMD).
fn halted(m: &ks10_core_uop::machine::Machine) -> bool {
    m.csl.halt_loop && !m.csl.cont
}

/// A step of the model. When it enters the halt loop, the processor
/// stopped: the microcode put the halt code in location 0 and the PC in
/// location 1 (inout, `HALTED`).
fn uop_step(
    m: &mut ks10_core_uop::machine::Machine,
    f: impl FnOnce(&mut ks10_core_uop::machine::Machine) -> Result<u64, ks10_core_uop::machine::Stop>,
) -> Result<u64, String> {
    let before = halted(m);
    let n = f(m).map_err(|s| s.to_string())?;
    if !before && halted(m) {
        return Err(format!(
            "halt code {:o} at PC {}",
            m.memory[0].get(),
            m.memory[1].rh()
        ));
    }
    Ok(n)
}
