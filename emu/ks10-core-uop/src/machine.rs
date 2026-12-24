//! The machine: the microsequencer and the data path around the
//! arithmetic unit (docs/data-path.md; docs/microcode-model.md, "The
//! model").
//!
//! A function has one of two states: modelled, or a stop with
//! [`Stop::Unmodelled`]. The model never guesses a value.

use ks10_machine::boot;
use ks10_machine::bus::{self, Answer, ConsoleRegister, ReadCycle};
use ks10_machine::console::Console as Cty;
use ks10_machine::memory::{Memory, Read};
use ks10_machine::state::ProcState;
use ks10_machine::time::{HostClock, TimeBase};
use ks10_machine::unibus::{Io, level_bit};
use pdp10::instructions as ins;
use pdp10::{Half, W36};

use crate::alu::{self, Alu, Controls, Outputs, W40};
use crate::cram::Microword;
use crate::drom::DROM_WORDS;
use crate::fields::{Field, u};
use crate::record::{self, Record};

/// The number of words of the RAM file (DPE7, DPE8).
pub const RAM_FILE_WORDS: usize = 1024;

pub use ks10_machine::MEMORY_WORDS;
pub use ks10_machine::time::Increment;

/// The microcycles that `master_reset` and `start_at` wait for the
/// microcode, as the delay loops of the 8080 do (cmds.m80, HLTCM, DNF).
const CONSOLE_WAIT_CYCLES: u64 = 100_000;

/// The kinds of an entry of [`Machine::trace`].
pub const TRACE_READ: u64 = 0;
pub const TRACE_FETCH: u64 = 1;
pub const TRACE_WRITE: u64 = 2;
pub const TRACE_DEVICE_WRITE: u64 = 3;

/// An entry of [`Machine::trace`]: the address in bits 0 to 21, the kind
/// in bits 22 and 23, the instruction count in bits 24 to 63.
pub fn trace_entry(instructions: u64, kind: u64, address: usize) -> u64 {
    instructions << 24 | kind << 22 | (address as u64 & 0o17777777)
}

/// APR flag 27, NXM, in [`Machine::apr_flags`] (bit 0 is flag 31).
const APR_NXM: u8 = 1 << (31 - 27);
/// APR flag 28, bad memory data.
const APR_BAD_DATA: u8 = 1 << (31 - 28);
/// APR flag 29, corrected memory data.
const APR_CORRECTED: u8 = 1 << (31 - 29);

/// Why the machine stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The microinstruction at `addr` needs a function that the model does
    /// not have yet.
    Unmodelled { addr: u16, what: String },
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stop::Unmodelled { addr, what } => write!(f, "not modelled at {addr:04o}: {what}"),
        }
    }
}

/// The register E603 of DPE5: values of the previous cycle. Each line is
/// 0 at power on, for each fill (archive/ucode-core/docs/pl-core.md, decision 30).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags603 {
    pub func_01: bool,
    pub carry_02: bool,
    pub carry_out: bool,
    pub fl_02: bool,
    pub qr_37: bool,
}

/// The program flags (M8620-0-DPE9 rev A1, E209, E210, E305).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PcFlags {
    pub ov: bool,
    pub cry0: bool,
    pub cry1: bool,
    pub fov: bool,
    pub fpd: bool,
    pub user: bool,
    /// PCU in executive mode, USER IOT in user mode: one flip-flop (E210 R1).
    pub pcu: bool,
    pub trap2: bool,
    pub trap1: bool,
    pub fxu: bool,
    pub nodiv: bool,
}

/// The bits of byte 1 to 5 for the byte insertion of DBM (M8621-0-DPM1
/// rev B, E72, E86: SEL 2 of 00–06, 07–13, 14–20, 21–27, 28–35).
const BYTE_BITS: [(u32, u32); 5] = [(0, 6), (7, 13), (14, 20), (21, 27), (28, 35)];

/// DBM input 7, the number field in both halves (ks10, "DBM": "#"). It
/// also gives the RAM file address of `RAMADR` 7 and the input of
/// `SPEC/FLAGS`, for each value of DBM (archive/ucode-core/docs/pl-core.md, decision 31).
fn number_word(mw: Microword) -> W36 {
    let n = u64::from(get(mw, u::NUM));
    W36::wrap((n << 18) | n)
}

/// DBM input 1, `BYTES` **[manual]** (M8621-0-DPM1 and DPM2 rev B, input
/// 1D of each 74LS151): bit b is SCAD 01–07 in turn (SCAD 1 + b mod 7)
/// for bits 00–34. Bit 35 is DP 35 (DPM2 E188: 1D is on the line of 3D);
/// this function gives 0 there, and the callers add DP 35. `scad` has
/// SCAD 00 at the left.
fn bytes(scad: u16) -> W36 {
    let bit = |k: u32| u64::from((scad >> (9 - k)) & 1);
    W36::wrap((0..35).fold(0, |v, b| v | bit(1 + b % 7) << (35 - b)))
}

/// BYTE DISP 09–11 (bits 09–11 of the address) for the byte pointer on
/// DP **[manual]** (M8620-0-DPE3 rev B, E77, E47, E18, E10, E9). E77 and
/// E47 enable the decoder E18 if S (DP 06–11) is 7. E18 decodes DP 00–02,
/// and the mixer E10 by DP 03–05 picks P = 1, 8, 15, 22 or 29: the
/// positions of the five 7-bit bytes. For such a pointer, E9 gives NOT
/// DP 01, NOT DP 02 and NOT DP 04; else 0. The codes agree with the
/// dispatch of the microcode **[microcode]** (simple, `LDB1`: 001 byte 1,
/// 010 byte 2, 100 byte 3, 101 byte 4, 111 byte 5).
fn byte_disp(dp: W36) -> u16 {
    let (p, size) = (dp.field(0, 5), dp.field(6, 11));
    if size != 7 || ![1, 8, 15, 22, 29].contains(&p) {
        return 0;
    }
    u16::from(!dp.bit(1)) << 2 | u16::from(!dp.bit(2)) << 1 | u16::from(!dp.bit(4))
}

/// The VMA flags (M8621-0-DPM4 rev B, E82, E90, E189).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmaFlags {
    pub user: bool,
    pub fetch: bool,
    pub physical: bool,
    pub previous: bool,
    pub io: bool,
    pub wru: bool,
    pub vector: bool,
    pub io_byte: bool,
    /// VMA EXTENDED: VMA 14–17 go to the bus.
    pub extended: bool,
}

/// The type of the memory cycle (M8621-0-DPM5 rev B, E33).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cycle {
    pub read: bool,
    pub write_test: bool,
    pub write: bool,
    pub cache_inhibit: bool,
}

/// The PXCT register (M8621-0-DPMA rev B, E71).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pxct {
    pub on: bool,
    /// B09 to B12 in bits 3 to 0.
    pub bits: u8,
}

/// An entry of the page table **[manual]** (M8621-0-DPM6 rev C, E130 to
/// E192): 14 bits, with no CACHEABLE bit and no parity
/// (archive/ucode-core/docs/pl-core.md, decision 33). The default is the entry at power on:
/// not valid, for each fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageEntry {
    pub valid: bool,
    pub writeable: bool,
    pub user: bool,
    /// Physical page bits 16–26.
    pub page: u16,
}

impl PageEntry {
    /// The entry as a value of `uop_page_table` of the processor state
    /// (spec/state.toml): bits 0–10 the page, bit 11 USER, bit 12
    /// writeable, bit 13 valid.
    pub fn value(self) -> u16 {
        u16::from(self.valid) << 13
            | u16::from(self.writeable) << 12
            | u16::from(self.user) << 11
            | (self.page & 0o3777)
    }

    /// The entry of a value of 14 bits ([`PageEntry::value`]). The bits
    /// above bit 13 are ignored; `ProcState::check` refuses them.
    pub fn of_value(v: u16) -> Self {
        PageEntry {
            valid: v & 1 << 13 != 0,
            writeable: v & 1 << 12 != 0,
            user: v & 1 << 11 != 0,
            page: v & 0o3777,
        }
    }
}

/// The console board: its inputs to the processor and the HALT LOOP flag
/// (M8616-0-CSL4 rev C). The 8080 sets RUN, CONTINUE and EXECUTE through
/// register 212, TRAP EN through register 205 and 1 MSEC EN and CACHE EN
/// through register 100 (hcore.m80, condef.m80).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Csl {
    pub run: bool,
    pub cont: bool,
    pub execute: bool,
    pub trap_en: bool,
    pub one_ms_en: bool,
    pub cache_en: bool,
    /// HALT LOOP (E161): the microcode sets and clears it.
    pub halt_loop: bool,
    /// The console instruction register, I/O address 0,,200000: the word
    /// that the 8080 writes to registers 102 to 112 (cmds.m80, EXINT,
    /// WDATP).
    pub data: W36,
    /// The console answers a read with I/O DATA CYCLE, not DATA CYCLE:
    /// register 114 (DTARB) bit 1 (cmds.m80, EXINT: "SET BIT FOR "I/O DATA
    /// CYCLE"").
    pub io_data_cycle: bool,
}

/// The state of the KS10 bus for the I/O cycles of the processor
/// (docs/microcode-model.md, "I/O cycles"). An answered cycle sets I/O
/// LATCH at once; there is no I/O BUSY time and no data cycle
/// (archive/ucode-core/docs/pl-core.md, decision 34).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bus {
    /// I/O LATCH (CRA2 E148 R2) and the copy that `SKIP/-IO BUSY` reads
    /// (CRA2 E98 R1).
    pub io_latch: bool,
    pub io_latch_skip: bool,
    /// A read, WRU or vector cycle sent its command, and the word that
    /// completes it has not run yet. The core keeps the reply of the PS
    /// for that word (`IO_REPLY`), with or without an answer.
    pub read_pending: bool,
    /// The answer word of that cycle; `None` if no controller answered.
    pub reply: Option<W36>,
}

/// An I/O read, WRU or vector cycle that sent its command in a
/// microcycle: the request of the core to the PS and the answer
/// (archive/ucode-core/docs/pl-core.md, "Stops inside a microcycle").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoRead {
    /// The bus address of VMA after its load ([`Machine::bus_address`]).
    pub address: u32,
    /// VMA I/O BYTE.
    pub byte: bool,
    /// The cycle on the bus, with the PI level of a WRU or vector cycle.
    pub cycle: ReadCycle,
    /// The answer of `ks10_machine::bus::read`; `None` if no controller
    /// answered.
    pub answer: Option<Answer>,
}

/// An I/O write that sent its data in a microcycle: the request of the
/// core to the PS and whether a controller took it (archive/ucode-core/docs/pl-core.md,
/// "Stops inside a microcycle").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoWrite {
    /// The bus address of VMA before the clock of the word.
    pub address: u32,
    /// VMA I/O BYTE.
    pub byte: bool,
    /// DP of the word that completes the cycle.
    pub data: W36,
    /// A controller took the word (`ks10_machine::bus::write`): the write
    /// sets I/O LATCH.
    pub taken: bool,
}

/// What a microcycle wrote, and what the bus and the devices gave in it,
/// for the co-simulation with the logic (`ks10-capi`; archive/ucode-core/docs/pl-core.md,
/// "Verification"). The model sets a field when the event happens and
/// does not clear it: the caller clears the log before a step. `dp` is
/// set in each microcycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CycleLog {
    /// DP: bits 0 to 35 of the output of the 2901 unit (bits −2 to 37).
    pub dp: W36,
    /// The address of the RAM file word that the microcycle wrote.
    pub ram_write: Option<u16>,
    /// The address of the main memory word that the processor wrote.
    pub mem_write: Option<u32>,
    /// The microcycle wrote the page table, with the VMA before its load.
    pub page_write: bool,
    /// An I/O read, WRU or vector cycle sent its command.
    pub io_read: Option<IoRead>,
    /// An I/O write sent its data.
    pub io_write: Option<IoWrite>,
    /// The CTY service of the 8080 gave INT 10.
    pub int_10: bool,
    /// A device read of corrected data preset APR flag 29.
    pub corrected: bool,
    /// The MSEC counter carried at the end of the microcycle: the 1 ms
    /// tick (docs/time.md, "Who reads the counters").
    pub tick: bool,
    /// The requests of the devices (`Io::requests`) after the I/O cycles
    /// of the microcycle and before its devices. A word without the step
    /// of the data path (a page fail) keeps the value that the caller set
    /// before it ([`crate::ucycle::Stepper`]).
    pub io_bus_req: u8,
    /// [`Machine::device_deadline`] after the I/O cycles of the
    /// microcycle and before its devices, if it has an I/O cycle; else 0.
    pub io_deadline: u64,
}

/// The most microcycles of a pass of the idle loop that
/// [`Machine::step_idle`] waits for. A pass takes 6 **[measured]**
/// (2026-11-29, the boot of ITS on the model).
const IDLE_PASS_CYCLES: usize = 64;

/// The longest loop, in instructions, that [`Machine::step_idle`] looks
/// for in the PCs of the last instructions (a wait loop of TOPS-10 7.04
/// has 6 **[measured]**, 2026-11-29).
const LOOP_PERIOD_MAX: usize = 16;

/// The PCs of the last instruction boundaries that the model keeps: two
/// passes of the longest loop.
const PC_RING: usize = 2 * LOOP_PERIOD_MAX;

/// The instructions to wait after a loop that changed the state, before
/// the next try; it doubles at each failure, up to [`LOOP_RETRY_MAX`].
const LOOP_RETRY_MIN: u64 = 256;
const LOOP_RETRY_MAX: u64 = 1 << 20;

/// The most microcycles of one instruction of a pass of a loop: more
/// stops the try (the instruction goes on with `step`).
const LOOP_INSTRUCTION_CYCLES: u64 = 100_000;

/// The state of [`Machine::idle_view`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct IdleView {
    e603: Flags603,
    q: W40,
    micro: (u16, [u16; 16], u8, u16, u16),
    inst: (u16, u8, u8, bool, bool),
    blocks: (u8, u8),
    vma: (W36, VmaFlags, bool, u16),
    memory: (bool, Cycle, bool, W36, Pxct),
    latches: (bool, bool, bool, bool),
    apr: (W36, u8, bool, bool, W36),
    requests: (bool, u8),
    csl: Csl,
    bus: Bus,
    flags: (PcFlags, bool),
    other: (u64, u16),
    quiet: bool,
    cty_output: usize,
}

/// The microcode-level machine.
pub struct Machine {
    /// The control RAM ([`Machine::cram`]); `decoded` has the same words
    /// decoded. `cram_write` changes both.
    cram: Vec<Microword>,
    decoded: Vec<Decoded>,
    pub drom: Vec<u64>,
    pub alu: Alu,
    pub e603: Flags603,
    pub ram_file: Vec<W36>,
    /// The address of the current microinstruction.
    pub upc: u16,
    /// The subroutine stack: 16 places and a 4-bit counter **[manual]**
    /// (M8622-0-CRA3 rev B, E32, E78, E56, E149; docs/discrepancies.md).
    pub stack: [u16; 16],
    pub sp: u8,
    /// The step counter and the floating exponent register (DPM4), 10 bits.
    pub sc: u16,
    pub fe: u16,
    /// IR: opcode and AC (DPEA E307, E309).
    pub ir: u16,
    pub ac: u8,
    /// XR and the indirect bit (DPEA E311).
    pub xr: u8,
    pub indirect: bool,
    /// The current and previous AC block (DPE5 E308).
    pub cur_block: u8,
    pub prev_block: u8,
    /// XR PREV (DPEA E311).
    pub xr_prev: bool,
    /// VMA (DPM4), as the DP word that loaded it: bits 14–35 are the
    /// register.
    pub vma: W36,
    pub vma_flags: VmaFlags,
    /// VMA SWEEP **[manual]** (DPM4 E189 R1): SET SWEEP of the word that
    /// loaded VMA.
    pub vma_sweep: bool,
    /// The page table by VMA 18–26: two halves of 256 entries by VMA 18.
    /// Each entry is invalid at power on (archive/ucode-core/docs/pl-core.md, decision 33).
    /// The processor has no cache directory (decision 29).
    pub page_table: Vec<PageEntry>,
    /// PAGE WRITE EN **[manual]** (DPMC E3 R0): `SPEC/PAGE WRITE` of the
    /// last word.
    pub page_write_en: bool,
    /// The DPE copy of VMA bits 26–35 (DPE5 E318, E324).
    pub vma_ram: u16,
    /// The cycle type (DPM5 E33) and MEMORY CYCLE (DPM6 E16 R0).
    pub cycle: Cycle,
    pub memory_cycle: bool,
    /// INT and 1MS as DPM6 E16 R3 and R2 latched them at MEM WAIT.
    pub int_latched: bool,
    pub one_ms_latched: bool,
    /// The memory buffer (DPM8, DPM9 receive latches).
    pub mb: W36,
    /// Main memory, by physical address.
    pub memory: Memory,
    pub pxct: Pxct,
    /// The DP word of the last `SPEC/APR EN` (DPMB E123, E132; DPEB E173).
    pub apr_enables: W36,
    /// The APR flags 24–31 **[manual]** (M8621-0-DPMB rev B, E159, E158,
    /// E139, E147): bit 7 is flag 24, bit 0 is flag 31.
    pub apr_flags: u8,
    /// NXM ERR (DPMC E10 R3): a memory cycle that no memory answered
    /// ([`Machine::nonexistent_memory`]).
    pub nxm_err: bool,
    /// BAD DATA ERR (DPMC E10 R0): a memory cycle of the processor that
    /// got BUS BAD DATA CYCLE ([`Machine::bad_data`]).
    pub bad_data_err: bool,
    /// The DP word of the last `SPEC/LDPI` (DPEB E175, E126, E140). The
    /// registers hold the complement of DP.
    pub pi: W36,
    /// INTERRUPT REQ (DPEB E167 R7).
    pub interrupt_req: bool,
    /// The bus PI requests that DPEB E167 R0–R6 latched at the last clock,
    /// as a mask of levels (`unibus::level_bit`).
    pub bus_requests: u8,
    /// The 1 ms flag (DPMC E1) and its copy (DPMC E3 R3).
    pub one_ms: bool,
    pub one_ms_sync: bool,
    pub csl: Csl,
    pub bus: Bus,
    /// The Unibus adapters and their devices.
    pub io: Io,
    /// The completed instructions: the `SPEC/NICOND` words.
    pub instructions: u64,
    /// The events of the time base while the processor clock was stopped
    /// ([`Machine::idle`]).
    pub idle: u64,
    /// The time base: `time_ns` and the MSEC counter (docs/time.md). In
    /// device time, each microcycle is one event of `ucycle_ns`
    /// ([`Machine::set_ucycle_ns`]).
    pub time: TimeBase,
    /// The wall clock (`neoks10 run --pace normal`): the time base takes
    /// the events of the host time, not of the microcycles. Not
    /// repeatable (docs/time.md, "Device time and the wall clock").
    pub wall_clock: bool,
    /// The host time of the wall clock.
    host: HostClock,
    /// The CTY service of the 8080 (the communication words 32 and 33).
    pub cty: Cty,
    /// The diagnostic address register of the CRA (CSL4 CRAM ADR LOAD;
    /// EK-OKS10-TM-002 5.3.8), 12 bits.
    pub diag_address: u16,
    /// CRA/M RESET has cleared the microinstruction register, and the
    /// processor clock has not run since (EK-OKS10-TM-002 5.4.6).
    pub mir_clear: bool,
    /// A model of the CSL board is the console (`emu/ks10-csl`): the CTY
    /// service above does not run, and the doorbell sets `csl_interrupt`.
    pub csl_model: bool,
    /// CSL4 10 INT (E161), preset by the doorbell when `csl_model` is set;
    /// the model of the board takes it.
    pub csl_interrupt: bool,
    /// A stop of `master_reset` or `start_at`, which the next `step`
    /// returns.
    pub pending_stop: Option<Stop>,
    /// TRAP CYCLE (CRA2 E159).
    pub trap_cycle: bool,
    pub flags: PcFlags,
    pub cycles: u64,
    /// A trace of the main memory cycles on the bus, if not `None`
    /// (docs/mem-path-experiment.md, Part A): one entry for each read and
    /// write of the processor and each write of a device, see
    /// [`trace_entry`].
    pub trace: Option<Vec<u64>>,
    pub ticks: u64,
    /// The record of the last completed instruction (`record`). `step`
    /// sets it at the end of a `NICOND` word; a caller can take it.
    pub record: Option<Record>,
    /// The breakpoint, the watch address and the stop count of the
    /// operator. The model compares the addresses of the memory cycles, as
    /// the watch registers of a core in the PL do (docs/memory-word.md,
    /// "Watch registers"); a caller does the stops (`neoks10`).
    pub debug: ks10_machine::debug::Debug,
    /// The log of the last microcycles ([`CycleLog`]).
    pub log: CycleLog,
    /// A `NICOND` word is in progress: `step` takes the record at its end.
    record_due: bool,
    /// The last `step` ended an instruction ([`Machine::step_idle`]).
    at_boundary: bool,
    /// The 2901 register PC (ks10, `A/PC`) **[microcode]**.
    pc_register: usize,
    /// The number of control RAM words that differ from the ITS microcode
    /// ([`Machine::its_microcode`]).
    its_mismatch: usize,
    /// The memory writes since the last record, and their hash.
    writes: u64,
    write_hash: u64,
    /// The I/O cycles on the bus, read and write (`step_idle`).
    io_cycles: u64,
    /// The microcycles that read DBM input 2, the MSEC counter
    /// (`step_idle`).
    time_reads: u64,
    /// The PC and the user flag at the last instruction boundaries, in a
    /// ring; `pc_count` is the number of boundaries.
    pc_ring: [u32; PC_RING],
    pc_count: u64,
    /// No loop is tried before this device time; the wait after the last
    /// failure.
    loop_retry: (u64, u64),
}

fn get(mw: Microword, f: Field) -> u32 {
    mw.get(f)
}

/// The values of a microword that depend on it alone, decoded when the
/// word enters the control RAM. They are the same information as the
/// fields; a microcycle then reads them in place of the fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Decoded {
    spec_low: u32,
    spec_en: u32,
    dest: u32,
    multi_prec: bool,
    divide: bool,
    ad: u32,
    rsrc: u8,
    a: u8,
    b: u8,
    cry38: bool,
    inhibit_carry_18: bool,
    clkl: bool,
    clkr: bool,
    num: u32,
    mem: bool,
    spec_mem_wait: bool,
    spec_mem_clr: bool,
    fmwrite: bool,
    ir_load: bool,
    xr_load: bool,
    load_sc: bool,
    load_fe: bool,
    disp: u32,
    /// The word needs SCAD of the DP of the word: a load of SC or FE, the
    /// dispatch on SCAD 00, EXP TEST.
    scad_needed: bool,
    pc_flags: bool,
    ash_test: bool,
    exp_test: bool,
    set_sweep: bool,
    ldvma: bool,
    page_write: bool,
    load_pi: bool,
    t: u64,
}

impl Decoded {
    fn new(mw: Microword) -> Decoded {
        let spec = get(mw, u::SPEC);
        let (spec_low, spec_en) = (spec & 7, spec >> 3);
        let dest = get(mw, u::DEST);
        let load_sc = get(mw, u::LOADSC) != 0;
        let load_fe = get(mw, u::LOADFE) != 0;
        let disp = get(mw, u::DISP);
        Decoded {
            spec_low,
            spec_en,
            dest,
            multi_prec: get(mw, u::MULTI_PREC) != 0,
            divide: get(mw, u::DIVIDE) != 0,
            ad: get(mw, u::AD),
            rsrc: get(mw, u::RSRC) as u8,
            a: get(mw, u::A) as u8,
            b: get(mw, u::B) as u8,
            cry38: get(mw, u::CRY38) != 0,
            inhibit_carry_18: spec_en & 4 != 0 && spec_low == 0,
            clkl: get(mw, u::CLKL) != 0,
            clkr: get(mw, u::CLKR) != 0,
            num: get(mw, u::NUM),
            mem: get(mw, u::MEM) != 0,
            spec_mem_wait: spec_en & 1 != 0 && spec_low == 7,
            spec_mem_clr: spec_en & 2 != 0 && spec_low == 7,
            fmwrite: get(mw, u::FMWRITE) != 0,
            ir_load: spec_en & 4 != 0 && spec_low == 1,
            xr_load: spec_en & 2 != 0 && spec_low == 1,
            load_sc,
            load_fe,
            disp,
            scad_needed: load_sc
                || load_fe
                || (disp >> 3 & 1 == 0 && disp & 7 == 7)
                || (spec_en & 4 != 0 && spec_low == 5),
            pc_flags: spec_en & 4 != 0 && spec_low == 6,
            ash_test: spec_en & 4 != 0 && spec_low == 4,
            exp_test: spec_en & 4 != 0 && spec_low == 5,
            set_sweep: spec_en & 2 != 0 && spec_low == 4,
            ldvma: get(mw, u::LDVMA) != 0,
            page_write: spec_en & 1 != 0 && spec_low == 4,
            load_pi: spec_en & 4 != 0 && spec_low == 3,
            t: u64::from(get(mw, u::T)),
        }
    }
}

/// The control RAM of the ITS microcode (`ucode`): the U words at their
/// addresses, and `None` at the other addresses.
fn its_cram() -> &'static [Option<Microword>] {
    static CRAM: std::sync::OnceLock<Vec<Option<Microword>>> = std::sync::OnceLock::new();
    CRAM.get_or_init(|| {
        let mut cram = vec![None; crate::cram::CRAM_WORDS];
        for &(a, w) in crate::ucode::CRAM {
            cram[usize::from(a)] = Some(Microword::from_bits(w));
        }
        cram
    })
}

/// The error of a function that needs the ITS microcode in the control
/// RAM ([`Machine::its_microcode`]).
const NOT_ITS: &str = "the control RAM does not have the ITS microcode: the processor state of a checkpoint is defined for the ITS microcode only (spec/state.toml)";

/// The highest level (1 is the highest) of a 7-bit mask in which level n
/// is bit 7 − n.
fn highest_level(mask: u8) -> Option<u8> {
    (mask != 0).then(|| mask.leading_zeros() as u8)
}

impl Machine {
    /// The machine with the control RAM and the dispatch ROM of the ITS
    /// microcode (`ucode`, assembled by spec/micro.py). `fill` as in
    /// [`Machine::new`].
    pub fn its(fill: W40) -> Self {
        let cram = its_cram().iter().map(|w| w.unwrap_or_default()).collect();
        Machine::new(cram, crate::ucode::DROM.to_vec(), fill)
    }

    /// The machine with the given control RAM, for example a DEC
    /// microcode, and the dispatch ROM of the KS10. The console loads only
    /// the control RAM (docs/microcode-model.md, "The dispatch ROM"); the
    /// D words of the ITS listing 262 and of the DEC listings V117 and
    /// V130 are the same **[measured]** (2026-11-29, a comparison of the D
    /// lines of the three listings). `fill` as in [`Machine::new`].
    pub fn with_microcode(cram: Vec<Microword>, fill: W40) -> Self {
        Machine::new(cram, crate::ucode::DROM.to_vec(), fill)
    }

    /// The control RAM has the ITS microcode of `ucode`: each word of
    /// `ucode` at its address. The other addresses do not count: the
    /// microcode does not reach them, and a RAM file can have any words
    /// there. Functions that
    /// read the state of the processor from the places where the ITS
    /// microcode keeps it need this: the checkpoints
    /// ([`Machine::processor_state`]) and the passes of the ITS idle loop
    /// ([`Machine::step_idle`]).
    pub fn its_microcode(&self) -> bool {
        self.its_mismatch == 0
    }

    /// Put a control RAM word, and keep the decoded word and the count of
    /// [`Machine::its_microcode`].
    fn set_cram_word(&mut self, a: usize, mw: Microword) {
        if let Some(its) = its_cram()[a] {
            self.its_mismatch -= usize::from(self.cram[a] != its);
            self.its_mismatch += usize::from(mw != its);
        }
        self.cram[a] = mw;
        self.decoded[a] = Decoded::new(mw);
    }

    /// Load the whole control RAM, as the 8080 does with MEM2CRAM
    /// (cmds.m80, MEM2CRAM): a CRAM address and eight CRAM writes for each
    /// word, from address 0 to 3777. The 8080 does this before it starts
    /// the microcode (BT.GO, SM1), so a caller does a master reset after
    /// it. The diagnostic address stays as it is: only the cleared word of
    /// the microinstruction register reads it (archive/ucode-core/docs/pl-core.md, decision
    /// 37).
    pub fn load_cram(&mut self, cram: &[Microword]) {
        assert_eq!(cram.len(), crate::cram::CRAM_WORDS);
        for (a, mw) in cram.iter().enumerate() {
            self.set_cram_word(a, *mw);
        }
    }

    /// A machine with the given control RAM and dispatch ROM. `fill` is
    /// the content at power on of the state that no reset defines: the
    /// 2901 registers, the RAM file and main memory get `fill`, and the
    /// other registers and flags get 0 if `fill` is 0 and all ones if not
    /// (docs/microcode-model.md, "The initial state"). A correct run does
    /// not depend on `fill`, except where the hardware does too: the halt
    /// code that power-up writes to location 0 (the same section).
    pub fn new(cram: Vec<Microword>, drom: Vec<u64>, fill: W40) -> Self {
        assert_eq!(cram.len(), crate::cram::CRAM_WORDS);
        assert_eq!(drom.len(), DROM_WORDS);
        let p = fill != W40::ZERO;
        let pw = if p { W36::ONES } else { W36::ZERO };
        let all = |v: u8| if p { v } else { 0 };
        let flags = if p {
            PcFlags {
                ov: true,
                cry0: true,
                cry1: true,
                fov: true,
                fpd: true,
                user: true,
                pcu: true,
                trap2: true,
                trap1: true,
                fxu: true,
                nodiv: true,
            }
        } else {
            PcFlags::default()
        };
        let vma_flags = VmaFlags {
            user: p,
            fetch: p,
            physical: p,
            previous: p,
            io: p,
            wru: p,
            vector: p,
            io_byte: p,
            extended: p,
        };
        let its_mismatch = crate::ucode::CRAM
            .iter()
            .filter(|&&(a, w)| cram[usize::from(a)] != Microword::from_bits(w))
            .count();
        Machine {
            decoded: cram.iter().map(|&w| Decoded::new(w)).collect(),
            cram,
            drom,
            alu: Alu::new(fill),
            e603: Flags603::default(),
            ram_file: vec![alu::word(fill); RAM_FILE_WORDS],
            upc: 0,
            stack: [0; 16],
            sp: 0,
            sc: if p { 0o1777 } else { 0 },
            fe: if p { 0o1777 } else { 0 },
            ir: if p { 0o777 } else { 0 },
            ac: all(15),
            xr: all(15),
            indirect: p,
            cur_block: all(7),
            prev_block: all(7),
            xr_prev: p,
            vma: pw,
            vma_flags,
            vma_sweep: p,
            page_table: vec![PageEntry::default(); 512],
            page_write_en: p,
            vma_ram: if p { 0o1777 } else { 0 },
            cycle: Cycle {
                read: p,
                write_test: p,
                write: p,
                cache_inhibit: p,
            },
            memory_cycle: p,
            int_latched: p,
            one_ms_latched: p,
            mb: pw,
            memory: Memory::from(vec![alu::word(fill); MEMORY_WORDS]),
            pxct: Pxct {
                on: p,
                bits: all(15),
            },
            apr_enables: pw,
            apr_flags: all(0o377),
            nxm_err: p,
            bad_data_err: p,
            pi: pw,
            interrupt_req: p,
            bus_requests: all(0o177),
            one_ms: p,
            one_ms_sync: p,
            csl: Csl::default(),
            bus: Bus::default(),
            io: Io::default(),
            instructions: 0,
            time: TimeBase::default(),
            wall_clock: false,
            host: HostClock::default(),
            cty: Cty::default(),
            diag_address: 0,
            mir_clear: false,
            csl_model: false,
            csl_interrupt: false,
            idle: 0,
            pending_stop: None,
            trap_cycle: p,
            flags,
            cycles: 0,
            trace: None,
            ticks: 0,
            record: None,
            debug: ks10_machine::debug::Debug::default(),
            log: CycleLog::default(),
            record_due: false,
            at_boundary: false,
            pc_register: crate::ucode::symbol("A", "PC").expect("the symbol A/PC") as usize,
            its_mismatch,
            writes: 0,
            write_hash: record::HASH_START,
            io_cycles: 0,
            time_reads: 0,
            pc_ring: [0; PC_RING],
            pc_count: 0,
            loop_retry: (0, LOOP_RETRY_MIN),
        }
    }

    /// The physical address of a bus cycle (DPM8 E111, E119, E127; DPM9
    /// E153): VMA 18–35, and VMA 14–17 if VMA EXTENDED is 1.
    pub fn bus_address(&self) -> usize {
        let high = if self.vma_flags.extended {
            self.vma.field(14, 17) as usize
        } else {
            0
        };
        (high << 18) | self.vma.field(18, 35) as usize
    }

    /// VMA AC REF (DPM4 E160, E191, E168).
    pub fn ac_ref(&self) -> bool {
        !self.vma_flags.physical && self.vma.field(18, 31) == 0
    }

    /// PREVIOUS EN (DPMA E62, E63): the PXCT bit that the `PXCT` field
    /// selects, if PXCT ON.
    fn previous_en(&self, mw: Microword) -> bool {
        let sel = get(mw, u::PXCT);
        let b = |k: u8| self.pxct.bits >> (3 - k) & 1 != 0;
        let enabled = self.pxct.on && (sel & 1 != 0 || b(0));
        enabled
            && match sel {
                0 => false,
                1 => b(0),
                2 | 3 => b(1),
                4 | 5 => b(2),
                _ => b(3),
            }
    }

    /// INTERRUPT EN, which DPEB E167 latches as INTERRUPT REQ (DPEB E147,
    /// E134, E148): PI ON, and the highest request is above the highest
    /// level in progress. A level requests with a program request, or with
    /// a latched bus request if the level is active (E168, E154, E161).
    fn interrupt_request(&self) -> bool {
        let on = !self.pi.bit(28);
        // The levels in progress: bits 21–27, active low.
        let current = highest_level(!self.pi.field(21, 27) as u8 & 0o177);
        on && self
            .pi_request()
            .is_some_and(|r| current.is_none_or(|c| r < c))
    }

    /// The highest level that requests (E168, E154, E161, E147). The
    /// program requests are bits 11–17 and the active levels bits 29–35,
    /// both active low. Level n is bit 7 − n of each field, as in
    /// `level_bit`.
    fn pi_request(&self) -> Option<u8> {
        let program = !self.pi.field(11, 17) as u8;
        let active = !self.pi.field(29, 35) as u8;
        highest_level((program | (self.bus_requests & active)) & 0o177)
    }

    /// PI NEW (DPEB E147, a 74148 with active low outputs and PI ON at its
    /// enable): the highest level that requests, else 7 **[manual]**. The
    /// drawing names its inputs from D0 (the highest priority) to D7;
    /// level n is at Dn. The microcode dispatches on it to the level
    /// (inout, `PI`: 1001 to 1111 for levels 1 to 7).
    pub fn pi_new(&self) -> u8 {
        if self.pi.bit(28) {
            return 7;
        }
        self.pi_request().unwrap_or(7)
    }

    /// APR INT REQ **[manual]** (M8621-0-DPMB rev B, E131, E140, E135,
    /// E97): an APR flag with its enable, or DP 32 of the last `SPEC/APR
    /// EN` (E123 R2).
    fn apr_int_req(&self) -> bool {
        let en = self.apr_enables.field(24, 31) as u8;
        self.apr_flags & en != 0 || self.apr_enables.bit(32)
    }

    /// The BUS PI REQ lines: the adapters (`devices`, the lines of
    /// `Io::requests`), and APR INT REQ on the level of DP 33–35 of the
    /// last `SPEC/APR EN` **[manual]** (M8620-0-DPEB rev B, E173, E166).
    /// Level 0 selects an output that drives no line.
    fn bus_request_lines(&self, devices: u8) -> u8 {
        let level = self.apr_enables.field(33, 35) as u8;
        let apr = if level != 0 && self.apr_int_req() {
            level_bit(level)
        } else {
            0
        };
        devices | apr
    }

    fn unmodelled(&self, what: impl Into<String>) -> Stop {
        Stop::Unmodelled {
            addr: self.upc,
            what: what.into(),
        }
    }

    /// The RAM file address (M8620-0-DPE6 rev B) for a `RAMADR` code.
    /// Bits 00–02 are 0 unless `RAMADR` bit 4 is 1 (E7, E16, E8). Bits
    /// 03–05 are a block or VMA 29–31 (E3, E14, E15, E13), and bits 06–09
    /// come from E22, E23, E24, E21.
    fn ram_address(&self, mw: Microword) -> Result<usize, Stop> {
        let block = |b: u8| usize::from(b & 7) << 4;
        let vma_ram = usize::from(self.vma_ram & 0o1777);
        Ok(match get(mw, u::RAMADR) {
            0 => block(self.cur_block) | usize::from(self.ac & 15),
            // A 74LS181 on DPE6 combines AC with ACN; ACALU selects the
            // function (ks10, "# REDEFINED WHEN USED AS AC CONTROL"). The
            // address is always AC + ACN, the function ACALU 62: each
            // `RAMADR` 1 word of the supported microcodes has it
            // (archive/ucode-core/docs/pl-core.md, decision 40). `cram::warnings` names a word
            // with another ACALU.
            1 => {
                let n4 = get(mw, u::ACN) as u8;
                block(self.cur_block) | usize::from(self.ac.wrapping_add(n4) & 15)
            }
            // XR: the previous block if XR PREV.
            2 => {
                let b = if self.xr_prev {
                    self.prev_block
                } else {
                    self.cur_block
                };
                block(b) | usize::from(self.xr & 15)
            }
            // VMA: an AC in the current or previous block, or the cache
            // at 1000 plus VMA 27–35.
            4 => {
                if self.ac_ref() {
                    let b = if self.vma_flags.previous {
                        self.prev_block
                    } else {
                        self.cur_block
                    };
                    block(b) | (vma_ram & 15)
                } else {
                    0o1000 | (vma_ram & 0o777)
                }
            }
            6 => vma_ram,
            // #: the bits of the number field that DBM input 7 gives, bits
            // 26–28 and 11–17, for each value of DBM (archive/ucode-core/docs/pl-core.md,
            // decision 31).
            7 => {
                let d = number_word(mw);
                ((d.field(26, 28) as usize) << 7) | d.field(11, 17) as usize
            }
            other => return Err(self.unmodelled(format!("RAMADR {other}"))),
        })
    }

    /// The SCAD output (M8621-0-DPM3 rev B) for the number field of `mw`
    /// and a DP. SCAD has 10 bits, 00 at the left.
    fn scad(&self, mw: Microword, dp: W36) -> u16 {
        let num = get(mw, u::NUM);
        let nb = |k: u32| u16::from((num >> (17 - k)) & 1 != 0);
        // Bit k of SCAD as a value (bit 09 is 1).
        let at = |k: u32, v: u16| v << (9 - k);
        let sel_a = get(mw, u::SCADA);
        let sel_b = get(mw, u::SCADB);
        let dpb = |k: u32| u16::from(dp.bit(k));
        // SCADA bits 00, 08 and 09: SC if # 05 is 0, else # 08, 16 and 17
        // (E28).
        let ends = if nb(5) == 0 {
            self.sc & 0o1003
        } else {
            at(0, nb(8)) | at(8, nb(16)) | at(9, nb(17))
        };
        // SCADA bits 01–07 (E75, E51, E91, E67, E83, E99, E107).
        let a = match sel_a {
            0 => self.sc,
            1 => get(mw, u::S_NUM) as u16,
            // PTR44: 1, 0, 0, 1, 0, 0, DP 06.
            2 => ends | at(1, 1) | at(4, 1) | at(7, dpb(6)),
            // BYTE1 to BYTE5: seven DP bits from DP 00, 07, 14, 21, 28.
            n => {
                let first = 7 * (n - 3);
                (1..=7).fold(ends, |v, k| v | at(k, dpb(first + k - 1)))
            }
        };
        // SCADB (E36, E60, E76, E84, E92).
        let b = match sel_b {
            0 => self.fe,
            // EXP: DP 01–08 XOR DP 00 in bits 02–09 (E68, E100, E41).
            1 => (2..=9).fold(0, |v, k| v | at(k, dpb(k - 1) ^ dpb(0))),
            // SHIFT: DP 18 in bits 00 and 01, DP 28–35 in bits 02–09.
            2 => (2..=9).fold(at(0, dpb(18)) | at(1, dpb(18)), |v, k| {
                v | at(k, dpb(k + 26))
            }),
            // SIZE: DP 06–11 in bits 01–06.
            _ => (1..=6).fold(0, |v, k| v | at(k, dpb(k + 5))),
        };
        let m = 0o1777;
        (match get(mw, u::SCAD) {
            0 => a.wrapping_mul(2),
            1 => a | b,
            2 => a.wrapping_sub(b).wrapping_sub(1),
            3 => a.wrapping_sub(b),
            4 => a.wrapping_add(b),
            5 => a & b,
            6 => a.wrapping_sub(1),
            _ => a,
        }) & m
    }

    /// Run one microinstruction.
    ///
    /// `MULTI SHIFT`: while FE SIGN is 1, the CRA clock stops (CSL5 E52,
    /// E33), and the word runs again. When FE SIGN is 0, the CRA clock runs
    /// and the DPE/M clock is off (CSL5 E52, E45, E54): the word does
    /// nothing in the data path **[manual]** (M8616-0-CSL5 rev D;
    /// EK-OKS10-TM-002 5.4.1, bit 79). It holds what a page fail holds
    /// (archive/ucode-core/docs/pl-core.md, decision 32). While FE SIGN is 1, the DPE/M clock
    /// also needs CSL5 FS (1) (E53), which this model takes as 1
    /// (docs/unknowns.md).
    pub fn step(&mut self) -> Result<(), Stop> {
        let r = self.step_cycle();
        self.at_boundary = self.record_due;
        if self.record_due {
            self.record_due = false;
            self.take_record();
        }
        r
    }

    /// The idle loop, if the last step ended an instruction and the next
    /// one is a pass of the loop: the index in the RAM file of the AC
    /// that the loop counts in. The loop is the one of the ITS null job
    /// **[its]** (its.1652, NULJOB), as `idle_loop` of `ks10-core-soft`:
    /// an `AOJA` in an AC that jumps to itself and does not count in its
    /// own AC.
    fn idle_loop(&self) -> Option<usize> {
        if !self.at_boundary
            || self.csl_model
            || self.flags.trap1
            || self.flags.trap2
            || !self.its_microcode()
        {
            return None;
        }
        let pc = alu::word(self.alu.reg[self.pc_register]).field(18, 35) as usize;
        if pc >= 16 {
            return None;
        }
        let base = usize::from(self.cur_block & 7) << 4;
        let w = self.ram_file[base + pc];
        let ac = w.field(9, 12) as usize;
        // Bits 13 to 17: no indirect, no index; E is the PC.
        let jumps_to_itself = w.field(13, 17) == 0 && w.field(18, 35) as usize == pc;
        (ins::OPS[w.field(0, 8) as usize].name == "AOJA" && jumps_to_itself && ac != pc)
            .then_some(base + ac)
    }

    /// The first device time (ns) at which the 8080 or a device can do
    /// something, if the processor does not change their state: the
    /// minimum of `Console::deadline` with word 32 and `Io::deadline`. The
    /// PS writes it as `DEADLINE` of the core (archive/ucode-core/docs/pl-core.md, decision
    /// 42).
    pub fn device_deadline(&self) -> u64 {
        let cty = self
            .cty
            .deadline(self.memory[ks10_machine::console::CTYIN as usize]);
        cty.min(self.io.deadline())
    }

    /// The passes of `cycles` microcycles each that can go at once: their
    /// microcycles end before the microcycle of the next 1 ms tick, and
    /// before the device time reaches the deadline `deadline` (ns), so
    /// that no tick and no device event comes in them. If a pass reads
    /// DBM input 2 (`reads_time`), they also end before the next change
    /// of the bits that it reads, so that each pass reads the value of the
    /// pass before them. With the wall clock, the passes take no time.
    fn passes_before_events(&self, cycles: u64, deadline: u64, reads_time: bool) -> u64 {
        if self.wall_clock {
            return u64::MAX;
        }
        let mut events = self
            .time
            .events_to_tick()
            .min(self.time.events_to(deadline));
        if reads_time {
            events = events.min(self.time.events_to_dbm_change());
        }
        events.saturating_sub(1) / cycles.max(1)
    }

    /// A pass of `cycles` microcycles from the time base `start` read the
    /// same DBM input 2 in each microcycle, or did not read it: the
    /// passes after it can repeat it ([`Machine::passes_before_events`]).
    fn one_time_value(&self, reads_time: bool, start: &TimeBase, cycles: u64) -> bool {
        !reads_time || self.wall_clock || cycles < start.events_to_dbm_change()
    }

    /// The state that a pass of the idle loop must leave as it is
    /// ([`Machine::step_idle`]): all but the AC of the loop, the 2901
    /// registers that take that AC, the counts and memory.
    fn idle_view(&self) -> IdleView {
        IdleView {
            e603: self.e603,
            q: self.alu.q,
            micro: (self.upc, self.stack, self.sp, self.sc, self.fe),
            inst: (self.ir, self.ac, self.xr, self.indirect, self.xr_prev),
            blocks: (self.cur_block, self.prev_block),
            vma: (self.vma, self.vma_flags, self.vma_sweep, self.vma_ram),
            memory: (
                self.page_write_en,
                self.cycle,
                self.memory_cycle,
                self.mb,
                self.pxct,
            ),
            latches: (
                self.int_latched,
                self.one_ms_latched,
                self.one_ms,
                self.one_ms_sync,
            ),
            apr: (
                self.apr_enables,
                self.apr_flags,
                self.nxm_err,
                self.bad_data_err,
                self.pi,
            ),
            requests: (self.interrupt_req, self.bus_requests),
            csl: self.csl,
            bus: self.bus,
            flags: (self.flags, self.trap_cycle),
            other: (self.idle, self.diag_address),
            quiet: self.pending_stop.is_none() && !self.mir_clear,
            cty_output: self.cty.output.len(),
        }
    }

    /// One [`Machine::step`]. If the last step ended an instruction and
    /// the next instruction is a pass of the idle loop
    /// ([`Machine::idle_loop`]), do that pass instead, and then the next
    /// passes at once, up to the microcycle of the next 1 ms tick, the
    /// first device time at which the 8080 or a device can do something,
    /// and at most up to the instruction count `limit`. Returns the number
    /// of passes done at once. A caller that types on the CTY when its
    /// output is quiet gives that count as `limit` (`Script::due`).
    ///
    /// The passes at once give the state of the same number of passes:
    /// the pass before them must change only the AC of the loop (plus
    /// 1), the 2901 registers that take the new AC, the instruction
    /// count, the microcycles, the ticks and the time base; it must write
    /// no memory and print nothing. Each later pass does the same with
    /// the next value of the AC, and adds the microcycles of the pass to
    /// the time base. If the pass reads DBM input 2, the passes at once
    /// also end before its value changes. Passes that would set a flag (the AC at
    /// 377777,,777777 or 777777,,777777) are done one by one. `step` does
    /// no passes at once; it stays the model for the RTL.
    ///
    /// Without the ITS idle loop, a loop of at most [`LOOP_PERIOD_MAX`]
    /// instructions that leaves the state as it is, for example a wait of
    /// TOPS-10 for the clock or the CTY, also goes at once
    /// ([`Machine::loop_passes`]). The result is then the number of its
    /// instructions done at once. The ITS loop has one instruction, so
    /// the result is always the instructions done at once.
    pub fn step_idle(&mut self, limit: u64) -> Result<u64, Stop> {
        let Some(a) = self.idle_loop() else {
            if let Some(p) = self.loop_period() {
                return self.loop_passes(p, limit);
            }
            self.step()?;
            return Ok(0);
        };
        let deadline = self.device_deadline();
        let view = self.idle_view();
        let (alu_before, ram_before) = (self.alu.reg, self.ram_file.clone());
        let pages = self.page_table.clone();
        let (start, start_time) = (self.instructions, self.now());
        let (cycles, ticks) = (self.cycles, self.ticks);
        let (time_reads, time) = (self.time_reads, self.time);
        let x = W36::wrap(self.ram_file[a].get() + 1);
        // The pass, one microcycle at a time, up to the end of the
        // instruction. A pass of the loop takes 6 microcycles.
        for _ in 0..IDLE_PASS_CYCLES {
            self.step()?;
            if self.at_boundary {
                break;
            }
        }
        let d = alu::d_input(x);
        let regs_take_ac =
            (0..16).all(|k| self.alu.reg[k] == alu_before[k] || self.alu.reg[k] == d);
        let same = self.at_boundary
            && self.instructions == start + 1
            && self.idle_loop() == Some(a)
            && self.ram_file[a] == x
            && self.record.as_ref().is_some_and(|r| r.writes == 0)
            && regs_take_ac
            && self.idle_view() == view
            && view.quiet
            && (0..RAM_FILE_WORDS).all(|k| k == a || self.ram_file[k] == ram_before[k])
            && self.page_table == pages
            && deadline > start_time;
        let pass_cycles = self.cycles - cycles;
        let reads_time = self.time_reads != time_reads;
        if !same || !self.one_time_value(reads_time, &time, pass_cycles) {
            return Ok(0);
        }
        let deadline = deadline.min(self.device_deadline());
        let to_flag = |top: u64| top.wrapping_sub(x.get()) & W36::MASK;
        let n = self
            .passes_before_events(pass_cycles, deadline, reads_time)
            .min(limit.saturating_sub(self.instructions))
            .min(to_flag(W36::SIGN - 1))
            .min(to_flag(W36::MASK));
        if n == 0 {
            return Ok(0);
        }
        let xn = W36::wrap(x.get() + n);
        for (r, before) in self.alu.reg.iter_mut().zip(alu_before) {
            if *r != before {
                *r = alu::d_input(xn);
            }
        }
        self.ram_file[a] = xn;
        self.instructions += n;
        self.cycles += n * pass_cycles;
        self.ticks += n * (self.ticks - ticks);
        if !self.wall_clock {
            let t = self.time.events(n * pass_cycles);
            debug_assert_eq!(t, 0, "a tick in the passes at once");
        }
        self.take_record();
        Ok(n)
    }

    /// The record at the end of a `NICOND` word (`record`).
    fn take_record(&mut self) {
        let pc = alu::word(self.alu.reg[self.pc_register]).field(18, 35) as u32;
        let slot = (self.pc_count % PC_RING as u64) as usize;
        self.pc_ring[slot] = pc | u32::from(self.flags.user) << 18;
        self.pc_count += 1;
        let base = usize::from(self.cur_block & 7) << 4;
        self.record = Some(Record {
            count: self.instructions,
            cycles: self.cycles,
            pc: alu::word(self.alu.reg[self.pc_register]),
            flags: record::flag_half(self.flags),
            ac: std::array::from_fn(|k| self.ram_file[base + k]),
            writes: self.writes,
            write_hash: self.write_hash,
        });
        self.writes = 0;
        self.write_hash = record::HASH_START;
    }

    fn step_cycle(&mut self) -> Result<(), Stop> {
        if let Some(s) = self.pending_stop.take() {
            return Err(s);
        }
        self.microcycle()?;
        self.time_event();
        Ok(())
    }

    /// The end of a microcycle in the time base (docs/time.md, "Who reads
    /// the counters"). In device time the microcycle is one event. A carry
    /// out of the MSEC counter is the 1 ms tick: DPMC E1 takes 1 MSEC EN at
    /// the end of the microcycle, after the copy E3 ← E1 and after `CLR 1
    /// MSEC` of the word (`spec`), so a tick in a word with
    /// `SPEC/CLRCLK` stays pending.
    ///
    /// E1 is clocked by the timer, not by the DPE/M clock **[manual]**
    /// (M8621-0-DPMC rev D, E1; docs/data-path.md, "1 ms timer"). So a
    /// tick sets it also in a page fail and in a `MULTI SHIFT` word with FE
    /// SIGN 0, in which only the copy E3 holds (archive/ucode-core/docs/pl-core.md, decision
    /// 32).
    fn time_event(&mut self) {
        let tick = if self.wall_clock {
            // The host time, at most each 4096 microcycles.
            self.cycles & 0o7777 == 0 && self.host_events()
        } else {
            self.time.event()
        };
        if tick {
            self.timer_tick();
        }
    }

    /// The events of the host time since the last call, with the wall
    /// clock. True if they carried the MSEC counter: several ticks in them
    /// are one, as for the 1 ms flag.
    fn host_events(&mut self) -> bool {
        let n = self.host.poll(&self.time.inc);
        self.time.events(n) > 0
    }

    /// The 1 ms tick: DPMC E1 takes 1 MSEC EN.
    fn timer_tick(&mut self) {
        self.millisecond();
        self.log.tick = true;
    }

    /// The time of one microcycle in device time: `ucycle_ns`, the
    /// increment of each event (docs/time.md, "Device time and the wall
    /// clock"). The counters keep their values.
    pub fn set_ucycle_ns(&mut self, inc: Increment) {
        self.time.set_increment(inc);
    }

    /// One microcycle, without the time base.
    fn microcycle(&mut self) -> Result<(), Stop> {
        // A clear microinstruction register: J 0, no skip, and the
        // dispatch selects the diagnostic address (EK-OKS10-TM-002 5.4.6).
        if self.mir_clear {
            self.step_word(Microword::default(), &Decoded::new(Microword::default()))?;
            self.mir_clear = false;
            return Ok(());
        }
        let i = usize::from(self.upc & 0o3777);
        let (mw, w) = (self.cram[i], self.decoded[i]);
        if get(mw, u::MULTI_SHIFT) == 0 {
            return self.step_word(mw, &w);
        }
        // The data path state that such a word can change.
        if get(mw, u::MEM) != 0 || get(mw, u::FMWRITE) != 0 || get(mw, u::SPEC) >> 3 != 0 {
            return Err(self.unmodelled("MULTI SHIFT with a memory or special function"));
        }
        if self.fe & 0o1000 != 0 {
            let (upc, sp, stack) = (self.upc, self.sp, self.stack);
            self.step_word(mw, &w)?;
            (self.upc, self.sp, self.stack) = (upc, sp, stack);
        } else {
            // The DPE/M clock is off (CSL5 E52, E45, E54), as in a page
            // fail (archive/ucode-core/docs/pl-core.md, decision 32): the 2901 unit, E603, SC,
            // FE, the copy of the 1 ms flag, PAGE WRITE EN, the write of the
            // page table, INTERRUPT REQ and the bus requests hold. The check
            // above leaves these as the only data path state that the word
            // can change. The next address, the bus clock and the counts
            // change.
            let (alu, e603, sc, fe) = (self.alu.clone(), self.e603, self.sc, self.fe);
            let (int, bus, one_ms_sync) = (self.interrupt_req, self.bus_requests, self.one_ms_sync);
            let page_write_en = std::mem::take(&mut self.page_write_en);
            self.step_word(mw, &w)?;
            (self.alu, self.e603, self.sc, self.fe) = (alu, e603, sc, fe);
            (self.interrupt_req, self.bus_requests) = (int, bus);
            (self.one_ms_sync, self.page_write_en) = (one_ms_sync, page_write_en);
        }
        Ok(())
    }

    fn step_word(&mut self, mw: Microword, w: &Decoded) -> Result<(), Stop> {
        debug_assert_eq!(*w, Decoded::new(mw));
        let (spec_low, spec_en, dest) = (w.spec_low, w.spec_en, w.dest);
        let (multi_prec, divide) = (w.multi_prec, w.divide);
        let f = self.e603;
        // DPE5 E503, E602 (docs/data-path.md, "DIVIDE and MULTI PREC").
        // Each line of E603 is defined (archive/ucode-core/docs/pl-core.md, decision 30).
        let flag_carry_out = divide && f.carry_out;
        let flag_carry_02 = multi_prec && f.carry_02;
        // MULTI SHIFT reaches only F 37 of a left shift of F with the shift
        // style 0 (alu.rs, `into_f37`).
        let flag_fl_02 = multi_prec && f.fl_02;
        let ad = w.ad;
        let func01 = (ad >> 3) & 1 != 0 || (multi_prec && f.func_01) || flag_carry_out;
        let func = ((ad >> 3) as u8 & 0b110) | u8::from(func01);
        let c = Controls {
            func,
            src_left: (ad & 7) as u8,
            src_right: w.rsrc,
            dest: dest as u8,
            a: w.a,
            b: w.b,
            carry_in: w.cry38 || flag_carry_02 || flag_carry_out,
            inhibit_carry_18: w.inhibit_carry_18,
            clock_left: w.clkl,
            clock_right: w.clkr,
            shstyle: spec_low as u8,
            multi_shift: flag_fl_02,
            divide_shift: flag_carry_out,
        };

        // DP before the clock: Y with D = 0, for each user (archive/ucode-core/docs/pl-core.md,
        // decision 30).
        let early = self.alu.early(&c);
        let dp_early = early.y;
        let uses_d = alu::uses_d(c.src_left) || alu::uses_d(c.src_right);
        // USER and PCU before the clock, for a load of VMA (decision 32).
        let flags_before = self.flags;

        // Memory control before the clock: the registers hold the values
        // of the last load (docs/data-path.md, "Memory functions").
        let num = w.num;
        let nb = |k: u32| (num >> (17 - k)) & 1 != 0;
        let mem = w.mem;
        let dw = self.drom_word();
        let drom_bit = |f| crate::drom::drom_field(dw, f) != 0;
        use crate::fields::d;
        // DPM5 E118, E8.
        let mem_en = mem && (nb(16) || (nb(17) && drom_bit(d::COND_FUNC)));
        let (spec_mem_wait, spec_mem_clr) = (w.spec_mem_wait, w.spec_mem_clr);
        let mem_wait = mem_en || spec_mem_wait || spec_mem_clr;
        // DPM5 E30: MEMORY DELAY, the word that completes a cycle.
        let memory_delay = (mem_en || spec_mem_wait) && self.memory_cycle;
        let ac_ref = self.ac_ref();
        let io_cycle = self.vma_flags.io || self.vma_flags.wru || self.vma_flags.vector;
        // The page table entry of a virtual memory cycle with PAGE EN:
        // PAGING OK (DPM6 E47) and PAGED REF (DPM9 E38).
        let page_en = self.apr_enables.bit(23);
        let virtual_cycle = page_en && !self.vma_flags.physical && self.memory_cycle;
        if virtual_cycle && io_cycle {
            return Err(self.unmodelled("a virtual I/O cycle with PAGE EN"));
        }
        let int_or_err = self.int_or_err();
        let entry = if virtual_cycle && !ac_ref {
            Some(self.page_entry())
        } else {
            None
        };
        // PF ERR EN (DPM6 E116 ANY): PAGE FAIL 4 to 6 with PAGING OK.
        let pf_err = !int_or_err && entry.is_some_and(|e| self.page_fails(e));
        // STOP MAIN MEMORY (DPM5 E47): AC REF or DPM6 PAGE FAIL (E54, PAGE
        // FAIL EN: PF ERR EN or INT OR ERR) **[manual]** (M8621-0-DPM5 rev
        // B; DPM6 rev C). The processor has no cache, so no CACHE HIT
        // (archive/ucode-core/docs/pl-core.md, decision 29).
        let stop_main_memory = ac_ref || pf_err || int_or_err;
        // A page fail (DPM6 E72 PAGE FAIL EN: PF ERR EN or INT OR ERR) in
        // the word that completes the cycle: DPM5 E21 PAGE FAIL DELAY,
        // CSL5 E32 PAGE FAIL. Only the CRA clock runs in it.
        if memory_delay && (pf_err || int_or_err) {
            if spec_en & 1 != 0 && spec_low == 5 {
                return Err(self.unmodelled("page fail in a word with SPEC/NICOND"));
            }
            self.page_fail(mw);
            return Ok(());
        }
        // DPM5 E32, E5: with RPW CYCLE (READ and WRITE from the last load,
        // and no stop), a MEM EN word starts no cycle: no bus request
        // (DPM5 E46) and MEMORY CYCLE 0.
        let rpw = self.cycle.read && self.cycle.write && !stop_main_memory;
        let bus_cycle = memory_delay && !stop_main_memory;
        // PAGED REF (DPM8, DPM9 E153 to E179): the physical page from the
        // entry, VMA 27–35 within the page.
        let address = match entry {
            Some(e) => usize::from(e.page) << 9 | self.vma.field(27, 35) as usize,
            None => self.bus_address(),
        };
        if bus_cycle && !io_cycle && address >= self.memory.len() {
            if spec_en & 1 != 0 && spec_low == 5 {
                return Err(self.unmodelled("page fail in a word with SPEC/NICOND"));
            }
            self.nonexistent_memory(mw);
            return Ok(());
        }
        // A read through the memory controller (docs/memory-word.md).
        // Corrected data presets APR flag 29 for one clock (MP00540 MMCA
        // rev B1, E403; DPMB rev B, E147).
        let read = if bus_cycle && !io_cycle && self.cycle.read {
            match self.memory.read(address) {
                Read::Good(w) => Some(w),
                Read::Corrected(w) => {
                    self.apr_flags |= APR_CORRECTED;
                    Some(w)
                }
                Read::Bad(w) => {
                    if spec_en & 1 != 0 && spec_low == 5 {
                        return Err(self.unmodelled("page fail in a word with SPEC/NICOND"));
                    }
                    self.bad_data(mw, w);
                    return Ok(());
                }
            }
        } else {
            None
        };
        if read.is_some()
            && let Some(t) = &mut self.trace
        {
            let kind = if self.vma_flags.fetch {
                TRACE_FETCH
            } else {
                TRACE_READ
            };
            t.push(trace_entry(self.instructions, kind, address));
        }
        // The memory references for the stops of the operator: a cycle of
        // the program to memory, not one that the microcode makes with VMA
        // PHYSICAL (the page tables, the vectors).
        if self.debug.on && memory_delay && !io_cycle && !ac_ref && !self.vma_flags.physical {
            self.debug_ref(address);
        }
        // A read gives MB on DBM MEM. For an AC reference, FORCE RAMFILE
        // makes the DBus take the RAM file (DPM5 E14, DPE3 E70).
        if bus_cycle && self.cycle.read {
            self.mb = match read {
                Some(w) => w,
                None => self.io_read_data()?,
            };
        }
        // DPM5 E14: FORCE RAMFILE for an AC reference.
        let force_ramfile = ac_ref && memory_delay && self.cycle.read;
        // DPMA E22, E54: the RAM file takes the DBus at the end of an AC
        // write. It takes no cache data: the processor has no cache
        // (archive/ucode-core/docs/pl-core.md, decision 29).
        let ramfile_write = self.memory_cycle && mem_wait && ac_ref && !self.cycle.read;

        let (fmwrite, ir_load, xr_load) = (w.fmwrite, w.ir_load, w.xr_load);
        let ram_write = fmwrite || ramfile_write;
        let dbus_needed = uses_d || ram_write || ir_load || xr_load;
        let dbus = if dbus_needed {
            // DBus input 3 with DBM input 2 reads the MSEC counter.
            if get(mw, u::DBUS) == 3 && !force_ramfile && get(mw, u::DBM) == 2 {
                self.time_reads += 1;
            }
            Some(self.dbus(mw, dp_early, force_ramfile)?)
        } else {
            None
        };
        let ram_addr = if ram_write {
            Some(self.ram_address(mw)?)
        } else {
            None
        };
        let d_in = dbus.map(alu::d_input).unwrap_or(W40::ZERO);

        // SCAD of the DP of the word, with the SC of this cycle (before
        // LOADSC): for the loads of SC and FE, the dispatch on SCAD 00 and
        // EXP TEST (decision 30).
        let (load_sc, load_fe) = (w.load_sc, w.load_fe);
        let scad = if w.scad_needed {
            let dp = if uses_d && d_in != W40::ZERO {
                self.alu.y(&c, d_in)
            } else {
                dp_early
            };
            Some(self.scad(mw, alu::word(dp)))
        } else {
            None
        };

        self.check_spec(spec_en, spec_low)?;
        let (pc_flags, ash_test, exp_test) = (w.pc_flags, w.ash_test, w.exp_test);
        // SPEC/FLAGS takes the bits of the number field that DBM input 7
        // gives, for each value of DBM (decision 31).
        let dbm_flags = pc_flags.then(|| number_word(mw));
        // SET SWEEP also loads VMA **[manual]** (DPE5 VMA EN, E205, E601).
        let set_sweep = w.set_sweep;
        let vma_en = (mem && (w.ldvma || (nb(12) && drom_bit(d::VMA)))) || set_sweep;
        let previous_en = self.previous_en(mw);
        // SPEC/NICOND loads TRAP CYCLE from NICOND before the clock: the
        // value that the dispatch of the word uses (decision 32).
        let nicond = (spec_en & 1 != 0 && spec_low == 5).then(|| self.nicond());

        // The clock. The skip and dispatch conditions see F and DP of this
        // cycle, SC before LOADSC, and E603 before its load.
        let out = self.alu.step_after(&c, d_in, &early);
        let dp = alu::word(out.y);
        self.log.dp = dp;
        let jfcl = self.jfcl(dbm_flags);
        let next = self.next_address(mw, scad, &out, jfcl)?;
        if pc_flags || ash_test || exp_test {
            let exp_scad = if exp_test { scad } else { None };
            self.flags = self.new_flags(dbm_flags, ash_test, exp_scad, &out, jfcl)?;
        }
        if let Some(addr) = ram_addr {
            self.ram_file[addr] = dbus.expect("the DBus of a RAM file write");
            self.log.ram_write = Some(addr as u16);
        }
        // A write takes DP of the word that completes the cycle (DPM8,
        // DPM9 MIX: DP in the data phase). DPMA WRITE CYCLE needs NOT MEM
        // READ (DPMA E17, E21, E14).
        let mut io_taken = false;
        // The word has an I/O cycle: a write that sends its data, or a
        // read, WRU or vector cycle that sends its command.
        let mut io_now = false;
        if bus_cycle && self.cycle.write && !self.cycle.read {
            if io_cycle {
                io_now = true;
                // An I/O write: the data goes to the controller in this
                // word. If the controller takes it, I/O LATCH sets at the
                // clock (archive/ucode-core/docs/pl-core.md, decision 34).
                let a = address as u32;
                let byte = self.vma_flags.io_byte;
                let now = self.now();
                io_taken = bus::write(&mut self.io, &mut self.memory, a, dp.get(), byte, now);
                self.io_cycles += 1;
                self.log.io_write = Some(IoWrite {
                    address: a,
                    byte,
                    data: dp,
                    taken: io_taken,
                });
                self.device_reads();
                if self.trace.is_some() {
                    self.trace_device_writes();
                }
            } else {
                self.memory.write(address, dp);
                self.log.mem_write = Some(address as u32);
                if let Some(t) = &mut self.trace {
                    t.push(trace_entry(self.instructions, TRACE_WRITE, address));
                }
                self.writes += 1;
                self.write_hash = record::hash_write(self.write_hash, address as u64, dp);
            }
        }
        if let Some(s) = scad {
            if load_sc {
                self.sc = s;
            }
            if load_fe {
                self.fe = s;
            }
        }
        if ir_load {
            let w = dbus.expect("the DBus of an IR load");
            self.ir = w.field(0, 8) as u16;
            self.ac = w.field(9, 12) as u8;
        }
        if xr_load {
            let w = dbus.expect("the DBus of an XR load");
            self.indirect = w.bit(13);
            self.xr = w.field(14, 17) as u8;
            self.xr_prev = previous_en;
        }
        if mem_en {
            // DPM5 E48, E66: the number field, DP, the DROM, or 0.
            let sel = (u8::from(nb(12)) << 1) | u8::from(nb(13));
            let new = match sel {
                0 => Cycle {
                    read: nb(3),
                    write_test: nb(4),
                    write: nb(5),
                    cache_inhibit: nb(7),
                },
                1 => Cycle {
                    read: dp.bit(3),
                    write_test: dp.bit(4),
                    write: dp.bit(5),
                    cache_inhibit: dp.bit(7),
                },
                2 => Cycle {
                    read: drom_bit(d::READ),
                    write_test: drom_bit(d::TEST),
                    write: drom_bit(d::WRITE),
                    cache_inhibit: false,
                },
                _ => Cycle::default(),
            };
            self.cycle = new;
        }
        let mut started = false;
        if mem_wait {
            // DPM5 E5 (SYNC is 1 at the clock) and DPM6 E16.
            let start = mem_en && !rpw && (self.cycle.read || self.cycle.write);
            self.memory_cycle = start;
            started = start;
            // CLEAR MEM CYCLE (DPM5 E54) ends the hold of NXM ERR and BAD
            // DATA ERR (DPMC E4).
            self.nxm_err = false;
            self.bad_data_err = false;
            self.int_latched = self.interrupt_req;
            self.one_ms_latched = self.one_ms_sync;
        }
        // The page table takes the VMA of the cycle, before VMA loads.
        if self.page_write_en {
            self.write_page_table(dp);
            self.log.page_write = true;
        }
        self.page_write_en = w.page_write;
        if vma_en {
            let p = (previous_en, spec_en & 2 != 0 && spec_low == 0);
            self.load_vma(dp, nb, p, flags_before);
            self.vma_sweep = set_sweep;
        }
        // I/O LATCH at the clock: its copy, `CLR IO LATCH`, then the write
        // of the word and the cycle that starts in it (decision 34).
        // `CLR IO BUSY` (group 10, code 3) has no effect.
        self.bus_clock(spec_en & 1 != 0 && spec_low == 2);
        if io_taken {
            self.bus.io_latch = true;
        }
        let f = self.vma_flags;
        if started && self.cycle.read && (f.io || f.wru || f.vector) {
            io_now = true;
            self.io_command()?;
        }
        // The requests and the deadline after the I/O cycles of the word
        // and before its devices: the PS gives them to the core at an I/O
        // stop (archive/ucode-core/docs/pl-core.md, decision 54). The deadline only in a word
        // with an I/O cycle.
        let devices = self.io.requests();
        self.log.io_bus_req = devices;
        if io_now {
            self.log.io_deadline = self.device_deadline();
        }
        // DPEB E167 at each clock: the bus request lines and INTERRUPT EN,
        // from the registers before this clock.
        let bus_next = self.bus_request_lines(devices);
        let int_next = self.interrupt_request();
        self.spec(mw, spec_en, spec_low, &out, nicond);
        if w.load_pi {
            self.pi = dp;
        }
        self.interrupt_req = int_next;
        self.bus_requests = bus_next;
        self.e603 = Flags603 {
            func_01: func01,
            carry_02: out.carry_02,
            carry_out: out.carry_out,
            fl_02: out.fl_02,
            qr_37: out.qr_37,
        };
        self.cycles += 1;
        self.ticks += 2 + w.t;
        self.upc = next;
        Ok(())
    }

    /// The entries that VMA selects in a table of two halves: the left half
    /// if `bit` is 0, the right half if `bit` is 1 or VMA SWEEP **[manual]**
    /// (DPM6 and DPM7: the chip selects of the RAM pairs).
    fn halves(&self, bit: bool, index: usize) -> [Option<usize>; 2] {
        let left = (!bit).then_some(index);
        let right = (bit || self.vma_sweep).then_some(256 | index);
        [left, right]
    }

    /// PAGE WRITE **[manual]** (DPMA E119, E134): the entry by VMA 18–26
    /// takes DP 18, 21, VMA USER and DP 25–35 (DPM6). The entry has no
    /// CACHEABLE bit, so DP 22 goes nowhere (archive/ucode-core/docs/pl-core.md, decision
    /// 33). The write takes place in the next word **[microcode]**
    /// (itspag: "Load page table on next instruction").
    fn write_page_table(&mut self, dp: W36) {
        let e = PageEntry {
            valid: dp.bit(18),
            writeable: dp.bit(21),
            user: self.vma_flags.user,
            page: dp.field(25, 35) as u16,
        };
        let index = self.vma.field(19, 26) as usize;
        for k in self.halves(self.vma.bit(18), index).into_iter().flatten() {
            self.page_table[k] = e;
        }
    }

    /// Load VMA and the VMA flags (DPM4 E55, E54, E74, E82, E90, E189).
    /// With `DP FUNC`, E82 takes WRU from DP 11 and E90 takes VECTOR, I/O
    /// BYTE and VMA I/O from DP 12, 13 and 10 (M8621-0-DPM4, E115, E72).
    /// `previous` is PREVIOUS EN and `SPEC/PREVIOUS`. `flags` are the
    /// program flags before the clock of the word: VMA takes USER and PCU
    /// as they are before the loads of the word (archive/ucode-core/docs/pl-core.md, decision
    /// 32).
    fn load_vma(
        &mut self,
        dp: W36,
        nb: impl Fn(u32) -> bool,
        (previous_en, spec_previous): (bool, bool),
        flags: PcFlags,
    ) {
        self.vma = dp;
        self.vma_ram = dp.field(26, 35) as u16;
        let user_flag = flags.user;
        let f = if nb(13) {
            VmaFlags {
                user: dp.bit(0),
                fetch: dp.bit(2),
                physical: dp.bit(8),
                previous: dp.bit(9),
                io: dp.bit(10),
                wru: dp.bit(11),
                vector: dp.bit(12),
                io_byte: dp.bit(13),
                extended: nb(15),
            }
        } else {
            let previous = previous_en || spec_previous;
            VmaFlags {
                user: (!nb(1) && !self.csl.execute && user_flag)
                    || (nb(2) && user_flag)
                    || nb(0)
                    || (previous && flags.pcu),
                fetch: nb(2),
                physical: nb(8),
                previous,
                io: false,
                wru: false,
                vector: false,
                io_byte: false,
                extended: nb(15),
            }
        };
        self.vma_flags = f;
    }

    /// The DBus (DPE3, DPE4). FORCE RAMFILE turns the DBM select into the
    /// RAM file select (M8620-0-DPE3 rev B, E70).
    /// `dp` is DP before the clock (archive/ucode-core/docs/pl-core.md, decision 30).
    fn dbus(&self, mw: Microword, dp: W40, force_ramfile: bool) -> Result<W36, Stop> {
        let mut sel = get(mw, u::DBUS);
        if force_ramfile && sel == 3 {
            sel = 2;
        }
        match sel {
            0 => Ok(self.dbus_pc_flags()),
            1 => Ok(alu::word(dp)),
            2 => {
                let a = self.ram_address(mw)?;
                Ok(self.ram_file[a])
            }
            3 => self.dbm(mw, alu::word(dp)),
            other => Err(self.unmodelled(format!("DBUS {other}"))),
        }
    }

    /// DBus input 0 **[manual]** (M8620-0-DPE3 and DPE4 rev B, input 0 of
    /// each 74LS153): the program flags in bits 00–06 and 09–12, PI NEW in
    /// 19–21, 1 in 22–25 (+3V), VMA 26–35 (DPE5 E156, E176, which load
    /// with VMA), and 0 in the other bits.
    fn dbus_pc_flags(&self) -> W36 {
        let f = self.flags;
        let left = [
            (0, f.ov),
            (1, f.cry0),
            (2, f.cry1),
            (3, f.fov),
            (4, f.fpd),
            (5, f.user),
            (6, f.pcu),
            (9, f.trap2),
            (10, f.trap1),
            (11, f.fxu),
            (12, f.nodiv),
        ]
        .iter()
        .filter(|(_, v)| *v)
        .fold(0u64, |acc, (b, _)| acc | 1 << (17 - b));
        let right = u64::from(self.pi_new()) << 14 | 0o17 << 10 | self.vma.field(26, 35);
        W36::wrap(left << 18 | right)
    }

    /// The DBM mixer (M8621-0-DPM1 and DPM2 rev B). `dp` is DP before the
    /// clock: Y with D = 0 (archive/ucode-core/docs/pl-core.md, decision 30). If DP depends
    /// on D, DP and the DBus form a loop that the hardware does not define;
    /// the inputs of DP then take Y with D = 0.
    fn dbm(&self, mw: Microword, dp: W36) -> Result<W36, Stop> {
        let dbm = get(mw, u::DBM);
        match dbm {
            0 => Ok(self.dbm_apr(mw, dp)),
            1 => {
                let b = bytes(self.scad(mw, dp)).get();
                Ok(W36::wrap(b | u64::from(dp.bit(35))))
            }
            2 => Ok(self.dbm_exp(mw, dp)),
            // SPEC 1 to 5 insert a byte; 6 and 7 are "SAME AS ZERO" (ks10,
            // "MICROCODE FIELDS -- SPEC", the DBM table).
            3 if matches!(get(mw, u::SPEC) & 7, 0 | 6 | 7) => Ok(dp),
            // DPM1 E94 decodes SPEC 1 to 5 while DBM SEL 4 is 0 and DBM
            // SEL 1 is 1, and clears SEL 2 of that byte (E72, E86): the
            // byte takes input 1 **[manual]** (M8621-0-DPM1 rev B). The
            // other bits are DP.
            3 => {
                let (first, last) = BYTE_BITS[(get(mw, u::SPEC) & 7) as usize - 1];
                let b = bytes(self.scad(mw, dp)).get();
                // Bit 35 of input 1 is DP 35: byte 5 keeps it.
                let mask = (((1u64 << (last - first + 1)) - 1) << (35 - last)) & !1;
                Ok(W36::wrap((dp.get() & !mask) | (b & mask)))
            }
            4 => Ok(dp.swap()),
            // VMA FLAGS,,VMA.
            5 => {
                let f = self.vma_flags;
                let c = self.cycle;
                let bits = [
                    (0, f.user),
                    (2, f.fetch),
                    (3, c.read),
                    (4, c.write_test),
                    (5, c.write),
                    (7, c.cache_inhibit),
                    (8, f.physical),
                    (9, f.previous),
                    (10, f.io),
                    (11, f.wru),
                    (12, f.vector),
                    (13, f.io_byte),
                ];
                let left = bits
                    .iter()
                    .filter(|(_, v)| *v)
                    .fold(0u64, |acc, (b, _)| acc | 1 << (17 - b));
                let left = left | self.vma.field(14, 17);
                Ok(W36::wrap(left << 18 | self.vma.field(18, 35)))
            }
            6 => Ok(self.mb),
            7 => Ok(number_word(mw)),
            other => Err(self.unmodelled(format!("DBM {other}, SPEC {:o}", get(mw, u::SPEC)))),
        }
    }

    /// DBM input 2, `EXP` **[manual]** (M8621-0-DPM1 and DPM2 rev B,
    /// input 2D of each 74LS151): bit 00 is 0, bits 01–08 are SCAD 02–09,
    /// bits 09–17 are DP 09–17, bits 18–23 are 0, bits 24–33 are DPMC MSEC
    /// COUNT 24–33, and bits 34–35 are 0. The MSEC counter (DPMC E181,
    /// E189, E180) counts 4.1 MHz in 12 bits; its carry is the 1 ms tick,
    /// and its two low bits do not reach DBM. It is the MSEC counter of
    /// the time base (docs/time.md, "Who reads the counters").
    fn dbm_exp(&self, mw: Microword, dp: W36) -> W36 {
        let scad = self.scad(mw, dp);
        let exponent = u64::from(scad) & 0o377; // SCAD 02-09
        let left = exponent << 9 | dp.field(9, 17);
        W36::wrap(left << 18 | self.time.dbm_count())
    }

    /// DBM input 0 **[manual]** (M8621-0-DPM1 and DPM2 rev B, input 0D of
    /// each 74LS151). Bits 00–16 are SCAD 01–07 in turn, as input 1, and
    /// bit 17 is SCAD 00. Bits 18–21 are the page fail dispatch (DPM6),
    /// 22 TRAP EN, 23 PAGE EN, 24–31 the APR flags, 32 APR INT REQ. The
    /// inputs of bits 33–35 are open: the model takes them as 1
    /// **[estimate]** (docs/unknowns.md).
    fn dbm_apr(&self, mw: Microword, dp: W36) -> W36 {
        let scad = self.scad(mw, dp);
        let mut left = bytes(scad).lh().get() & !1;
        left |= u64::from((scad >> 9) & 1);
        let e = self.apr_enables;
        let right = u64::from(self.pf_disp()) << 14
            | u64::from(e.bit(22)) << 13
            | u64::from(e.bit(23)) << 12
            | u64::from(self.apr_flags) << 4
            | u64::from(self.apr_int_req()) << 3
            | 0o7;
        W36::wrap(left << 18 | right)
    }

    /// The page table entry of VMA 18–26 (DPM6).
    fn page_entry(&self) -> PageEntry {
        self.page_table[self.vma.field(18, 26) as usize]
    }

    /// The page fail conditions of DPM6 E116 for an entry: not valid,
    /// USER differs (E124), a write test of a page that is not writeable
    /// (E41) **[manual]** (M8621-0-DPM6 rev C).
    fn page_fails(&self, e: PageEntry) -> bool {
        !e.valid || e.user != self.vma_flags.user || (!e.writeable && self.cycle.write_test)
    }

    /// INT OR ERR **[manual]** (M8621-0-DPM6 rev C, E15, E9): INT or 1MS
    /// (DPM6 E16, latched at MEM WAIT) in a memory cycle that is virtual
    /// and not a write, or NXM ERR, or BAD DATA EN. Both inputs of the E9
    /// gate of NXM ERR are NXM ERR H, so a physical reference and a write
    /// fail too. BAD DATA EN is the input of BAD DATA ERR (DPMC E4, E23):
    /// 1 while BAD DATA ERR holds, and in the word that gets the bad data
    /// ([`Machine::bad_data`]).
    fn int_or_err(&self) -> bool {
        (self.memory_cycle
            && !self.vma_flags.physical
            && !self.cycle.write
            && (self.int_latched || self.one_ms_latched))
            || self.nxm_err
            || self.bad_data_err
    }

    /// A memory cycle that no memory answers **[manual]**
    /// (EK-OKS10-TM-002 5.6.5; M8621-0-DPMC rev D, E4, E10). If MEM BUSY
    /// does not come within three bus cycles of a BUS MEM CYCLE (COM/ADR
    /// +2), NXM ERR sets. It holds until CLEAR MEM CYCLE (DPM5 E54: MEM
    /// WAIT AND SYNC). An I/O cycle is no BUS MEM CYCLE (DPMC E39). NXM
    /// ERR presets APR flag 27 (M8621-0-DPMB rev B, E139) and gives INT
    /// OR ERR, so the word that waits for the memory page-fails (DPM5
    /// E21). The microcode dispatches on code 5 (itspag, `PFD`, `HARD`).
    ///
    /// The model has no wait cycles: the word takes no time for the
    /// three bus cycles **[estimate]** (docs/unknowns.md).
    fn nonexistent_memory(&mut self, mw: Microword) {
        self.nxm_err = true;
        self.apr_flags |= APR_NXM;
        self.page_fail(mw);
    }

    /// A read of the processor that got BUS BAD DATA CYCLE **[manual]**
    /// (M8621-0-DPMC rev D, E37, E4, E10, E23). E4 gives BAD DATA EN from
    /// BAD DATA in a BUS MEM CYCLE; E10 R0 loads it at T CLK J as BAD
    /// DATA ERR, which holds until CLEAR MEM CYCLE, as NXM ERR does. BAD
    /// DATA EN gives INT OR ERR (DPM6 E9), so the word that completes the
    /// cycle page-fails. BAD DATA ERR presets APR flag 28 (DPMB rev B,
    /// E139) and gives 1 in PF DISP 02 (DPM6 E115). MB takes the word.
    fn bad_data(&mut self, mw: Microword, w: W36) {
        self.mb = w;
        self.bad_data_err = true;
        self.apr_flags |= APR_BAD_DATA;
        self.page_fail(mw);
    }

    /// A page fail in the word that completes a memory cycle **[manual]**.
    /// DPM5 E21 gives PAGE FAIL DELAY: MEMORY DELAY AND PAGE FAIL EN AND
    /// NOT VMA JUST LOADED (M8621-0-DPM5 rev B). CSL5 E32 then gives PAGE
    /// FAIL, which turns off the DPE/M clock (E54; M8616-0-CSL5 rev D):
    /// the word changes nothing in the data path. The CRA clock runs:
    /// CRA2 E34 moves the stack as for a CALL, so that the stack holds the
    /// address of the word, and the page fail sets all bits of the next
    /// address (M8622-0-CRA2 rev B; CRA1). The microcode returns to the
    /// word with `RETURN [0]` (itspag, `PAGE-CONTINUE`).
    ///
    /// The model has no wait cycles. VMA JUST LOADED does not delay a
    /// page fail: it is 0 in the word that completes the cycle, as after a
    /// wait for the memory **[estimate]** (docs/unknowns.md;
    /// archive/ucode-core/docs/pl-core.md, decision 33).
    fn page_fail(&mut self, mw: Microword) {
        self.sp = (self.sp + 1) & 15;
        self.stack[usize::from(self.sp)] = self.upc;
        self.bus_clock(false);
        self.cycles += 1;
        self.ticks += 2 + u64::from(get(mw, u::T));
        self.upc = 0o7777;
    }

    /// The page fail dispatch PF DISP 10, 04, 02, 01 **[manual]**
    /// (M8621-0-DPM6 rev C, E116, E115, E9, E47, E124, E41). PAGING OK
    /// enables the 74148 E116; the drawing names its inputs from D0 (the
    /// highest) to D7, so D4 to D7 are its inputs 3 to 0: page not valid,
    /// USER of the page and of VMA differ, and on D6 and D7 (one line) a
    /// write test of a page that is not writeable. Its outputs are active
    /// low. The codes agree with the
    /// dispatch of the microcode **[microcode]** (itspag, `PFD`: 12
    /// nonexistent page, 13 exec/user mismatch, 10 read-only page, 11 the
    /// 1 ms timer). NXM ERR gives 1 in PF DISP 04 and BAD DATA ERR gives
    /// 1 in PF DISP 02 (E115). With INT OR ERR, PAGING OK is 0 and E116
    /// is off, so NXM alone gives code 5 (itspag, `PFD`: "(5) NXM"), and
    /// BAD DATA ERR alone code 3 ("(3) Parity").
    fn pf_disp(&self) -> u8 {
        let f = self.vma_flags;
        let int_or_err = self.int_or_err();
        let paging_ok = !self.ac_ref() && self.apr_enables.bit(23) && !f.physical && !int_or_err;
        // The highest active input of E116, if it is enabled.
        let mut input = None;
        if paging_ok {
            let e = self.page_entry();
            input = [
                (3, !e.valid),
                (2, e.user != f.user),
                (1, !e.writeable && self.cycle.write_test),
            ]
            .iter()
            .find(|(_, on)| *on)
            .map(|&(k, _)| k);
        }
        // E116 outputs A0–A2, active low; all 1 if disabled or no input.
        let a = !input.unwrap_or(0u8) & 7;
        let d01 = a & 1;
        let d02 = u8::from(a & 2 == 0 || self.bad_data_err);
        let d04 = u8::from(a & 4 == 0 || self.nxm_err);
        let d10 = u8::from(!int_or_err);
        d10 << 3 | d04 << 2 | d02 << 1 | d01
    }

    /// JFCL 09–12 (DPE9 E107, E109): a flag, its AC bit, and JFCL EN (DBM
    /// 14 with SPEC/PC FLAGS, E110).
    fn jfcl(&self, dbm: Option<W36>) -> [bool; 4] {
        let Some(dbm) = dbm else { return [false; 4] };
        let en = dbm.bit(14);
        let f = self.flags;
        let ac = |b: u8| self.ac & b != 0;
        [
            f.ov && ac(8) && en,
            f.cry0 && ac(4) && en,
            f.cry1 && ac(2) && en,
            f.fov && ac(1) && en,
        ]
    }

    /// The program flags after the clock (DPE9). `dbm` is the DBM mixer for
    /// SPEC/PC FLAGS, `None` for ASH TEST and EXP TEST. `exp_scad` is the
    /// SCAD output of an EXP TEST word.
    fn new_flags(
        &self,
        dbm: Option<W36>,
        ash_test: bool,
        exp_scad: Option<u16>,
        out: &Outputs,
        jfcl: [bool; 4],
    ) -> Result<PcFlags, Stop> {
        let f = self.flags;
        let pf = dbm.is_some();
        let n = |i: u32| dbm.is_some_and(|w| w.bit(i));
        let load = n(15);
        let carry = n(17);
        let dp = alu::word(out.y);
        let dp_sign = out.y.get() >> 39 & 1 != 0;
        let overflow = dp_sign != dp.bit(0);
        let pick = |dp_bit: u32, flag: bool| if load { dp.bit(dp_bit) } else { flag };
        let mut g = f;
        if pf {
            // E305, E306, E204, E401.
            g.cry0 = (pick(1, f.cry0) && !jfcl[1]) || (carry && out.carry_out);
            let dp_cry1 = carry && (overflow ^ out.carry_out);
            g.cry1 = (pick(2, f.cry1) && !jfcl[2]) || dp_cry1;
            g.fpd = (pick(4, f.fpd) || n(4)) && !n(3);
            // E210, E211, E106, E110, E302.
            g.user = (f.user && n(5)) || (load && dp.bit(5));
            g.pcu = (load && dp.bit(6) && !f.user)
                || (!load && f.pcu)
                || (f.user && n(9))
                || (n(5) && f.pcu && dp.bit(6) && load);
            g.trap2 = (dp.bit(9) && n(15)) || n(7);
            g.nodiv = n(2) || pick(12, f.nodiv);
        }
        // E209, E205, E107, E207, E206, E501, E208. EXP TEST tests SCAD 01
        // (X: OV, TRAP 1, FOV; E501) and SCAD 00 (FXU; E206 pins 12, 13
        // and 1, rev B E84). E206 drives D3 of E209 without an inversion,
        // and the FXU flag is the Q-bar output, pin 14.
        let x = exp_scad.is_some_and(|s| s >> 8 & 1 != 0);
        let u = exp_scad.is_some_and(|s| s >> 9 & 1 != 0);
        let p = (ash_test && dp.bit(1) != dp.bit(2)) || (carry && overflow);
        g.ov = p || x || pick(0, f.ov) && !jfcl[0] || n(0);
        g.trap1 = p || x || (load && dp.bit(10)) || n(8);
        g.fov = x || (pick(3, f.fov) && !jfcl[3]) || n(1);
        g.fxu = pick(11, f.fxu) || u;
        Ok(g)
    }

    /// Stop before the clock if a special function is not modelled.
    fn check_spec(&self, en: u32, low: u32) -> Result<(), Stop> {
        // Group 40 (DPE5 E102): 0 CRY 18 INH, 1 IR LOAD, 3 PI LOAD,
        // 4 ASH TEST, 5 EXP TEST, 6 PC FLAGS, 7 AC BLOCKS EN.
        if en & 4 != 0 && !matches!(low, 0 | 1 | 3 | 4 | 5 | 6 | 7) {
            return Err(self.unmodelled(format!("SPEC group 40, code {low}")));
        }
        // Group 20 (DPMA E78): 0 PREVIOUS, 1 XR LOAD, 3 APR FLAGS, 4 SET
        // SWEEP, 5 APR EN, 6 PXCT OFF, 7 MEM CLR.
        if en & 2 != 0 && !matches!(low, 0 | 1 | 3 | 4 | 5 | 6 | 7) {
            return Err(self.unmodelled(format!("SPEC group 20, code {low}")));
        }
        // Group 10 (CRA2 E97, DPMA E2): 0 CONSOLE, 1 CLR 1 MSEC, 2 CLR IO
        // LATCH, 3 CLR IO BUSY, 4 PAGE WRITE, 5 NICOND, 6 PXCT EN, 7 MEM
        // WAIT: all are modelled.
        Ok(())
    }

    /// The special functions after the clock, except PI LOAD. `nicond` is
    /// NICOND 09–11 before the clock, for `SPEC/NICOND`.
    fn spec(&mut self, mw: Microword, en: u32, low: u32, out: &Outputs, nicond: Option<u16>) {
        let dp = alu::word(out.y);
        if en & 4 != 0 && low == 7 {
            // AC BLOCKS EN: DP 06–08 to the current block, DP 09–11 to the
            // previous block (DPE5 E308).
            self.cur_block = dp.field(6, 8) as u8;
            self.prev_block = dp.field(9, 11) as u8;
        }
        if en & 2 != 0 && low == 5 {
            self.apr_enables = dp;
        }
        if en & 2 != 0 && low == 3 {
            // SPEC/APR FLAGS clocks the APR flags from DP 24–31 **[manual]**
            // (DPMB, DPM5 CLK APR FLAGS). Flag 25 presets CSL4 E161, the
            // interrupt of the 8080 (M8616-0-CSL4 rev C): the doorbell.
            // The preset of flag 27 holds it while NXM ERR is 1 (E139).
            let mut new = dp.field(24, 31) as u8;
            if new & !self.apr_flags & 0o100 != 0 {
                if self.csl_model {
                    self.csl_interrupt = true;
                } else {
                    self.cty.doorbell(self.now());
                }
            }
            if self.nxm_err {
                new |= APR_NXM;
            }
            if self.bad_data_err {
                new |= APR_BAD_DATA;
            }
            self.apr_flags = new;
        }
        if en & 1 != 0 {
            let num = get(mw, u::NUM);
            let nb = |k: u32| (num >> (17 - k)) & 1 != 0;
            match low {
                // CONSOLE (CSL4 E171, E149, E135, E161).
                0 => {
                    let c = &mut self.csl;
                    c.cont &= !nb(12);
                    c.execute &= !nb(13);
                    c.run &= !nb(14);
                    if nb(15) {
                        c.halt_loop = true;
                    }
                    if nb(16) {
                        c.halt_loop = false;
                    }
                }
                // NICOND: TRAP CYCLE is NOT NICOND 09 (CRA2 E159), from
                // NICOND before the clock: the value of the dispatch of the
                // word (archive/ucode-core/docs/pl-core.md, decision 32). The word ends an
                // instruction; the devices run to its time.
                5 => {
                    self.trap_cycle = nicond.unwrap_or_else(|| self.nicond()) < 4;
                    self.instruction_boundary();
                }
                // PXCT EN, with PXCT OFF from group 20 (DPMA E71).
                6 => {
                    self.pxct = Pxct {
                        on: !(en & 2 != 0),
                        bits: dp.field(9, 12) as u8,
                    }
                }
                _ => {}
            }
        }
        // DPMC E1, E3: the copy follows E1 at each clock; CLR 1 MSEC clears
        // E1 after the clock.
        self.one_ms_sync = self.one_ms;
        if en & 1 != 0 && low == 1 {
            self.one_ms = false;
        }
    }

    /// The end of an instruction. The 8080 and the devices run to the
    /// device time before it counts this instruction, in the order of
    /// `ks10-core-soft` (`Machine::step`).
    fn instruction_boundary(&mut self) {
        self.run_devices();
        self.instructions += 1;
        self.record_due = true;
    }

    /// The device time: `time_ns` of the time base, in whole ns
    /// (docs/time.md). Each device event of `ks10-machine` has a time in
    /// it.
    pub fn now(&self) -> u64 {
        self.time.ns()
    }

    /// The CTY service of the 8080 and the devices run to the device time.
    /// With the wall clock, the time base first takes the host time.
    fn run_devices(&mut self) {
        if self.wall_clock && self.host_events() {
            self.timer_tick();
        }
        let now = self.now();
        if !self.csl_model && self.cty.run(now, self.instructions, &mut self.memory) {
            self.int_10();
            self.log.int_10 = true;
        }
        self.io.poll(now);
        if !self.io.events.is_empty() {
            self.io.run_events(&mut self.memory, now);
            self.device_reads();
        }
        if self.trace.is_some() {
            self.trace_device_writes();
        }
    }

    /// The device writes of the log of the memory into the trace.
    fn trace_device_writes(&mut self) {
        let log = self.memory.take_device_log();
        if let Some(t) = &mut self.trace {
            for a in log {
                t.push(trace_entry(
                    self.instructions,
                    TRACE_DEVICE_WRITE,
                    a as usize,
                ));
            }
        }
    }

    /// A device read with corrected data presets APR flag 29: MMCA
    /// CORRECTED DATA has no gate for the cycles of the processor
    /// (MP00540 MMCA rev B1, E403; DPMB rev B, E147) **[estimate]**
    /// (docs/memory-word.md, open item 1).
    fn device_reads(&mut self) {
        if self.memory.take_device_corrected() {
            self.apr_flags |= APR_CORRECTED;
            self.log.corrected = true;
        }
    }

    /// `events` of the time base while the processor clock is stopped: the
    /// 1 ms clock ticks, and the devices run at their times, as at an
    /// instruction boundary; no microcycle runs and no instruction counts.
    /// A model of the CSL board calls it; the processor does not run.
    pub fn idle(&mut self, events: u64) {
        let mut left = events;
        while left > 0 {
            self.run_devices();
            // Up to the next tick or the next device time, whichever is
            // first; the devices run before the next part.
            let to_device = self.time.events_to(self.device_deadline()).max(1);
            let k = left.min(self.time.events_to_tick()).min(to_device);
            if self.time.events(k) > 0 {
                self.timer_tick();
            }
            self.idle += k;
            left -= k;
        }
    }

    /// A 1 ms tick of the timer (DPMC E1): E1 takes 1 MSEC EN. The time
    /// base gives the ticks; a caller can give one more, as the PS of the
    /// core of step R1c does (`ks10-pl`).
    pub fn millisecond(&mut self) {
        self.one_ms = self.csl.one_ms_en;
    }

    /// The host time, with [`Machine::wall_clock`]: the time base takes
    /// the events of the host time since the last call. The microcode
    /// takes a tick (the time base and the interval are in the RAM file),
    /// so the result is always true, as for a tick at which the interval
    /// of `ks10-core-soft` expires.
    pub fn tick(&mut self) -> bool {
        if self.wall_clock && self.host_events() {
            self.timer_tick();
        }
        true
    }

    /// The 2901 register `name` of the ITS microcode (field `A`).
    fn reg_index(name: &str) -> usize {
        crate::ucode::symbol("A", name).map_or(0, |v| v as usize)
    }

    /// The RAM file address of the workspace word `name` (field `WORK`).
    fn work_index(name: &str) -> usize {
        crate::ucode::symbol("WORK", name).map_or(0, |v| v as usize)
    }

    fn reg36(&self, name: &str) -> W36 {
        alu::word(self.alu.reg[Self::reg_index(name)])
    }

    fn work(&self, name: &str) -> W36 {
        self.ram_file[Self::work_index(name)]
    }

    /// The processor state of a checkpoint (spec/state.toml,
    /// docs/checkpoint.md). The model must be at an instruction boundary:
    /// at the end of a `NICOND` word. Each field comes from the place
    /// where the ITS microcode keeps it; `spec/state.toml` gives them. A
    /// 1 ms tick that the microcode has not taken yet (the 1 ms flag is
    /// set) is a tick that is due (`tick_due`). The time base gives
    /// `time_ns`, the MSEC counter, their remainders and `ucycle_ns`; the
    /// model has no rate and no instruction count of a tick (`per_ms` and
    /// `last_tick` 0). In the halt loop the state is that of the halt: the
    /// 2901 register PC holds the address at which CONT fetches (inout,
    /// CONT). The state of the model (`uop_state`) has the page table and
    /// the copy of the 1 ms flag (DPMC E3), so that a model that loads it
    /// repeats the run of this model (docs/checkpoint.md, decision 4).
    ///
    /// A model that loads the state starts at the NICOND dispatch without
    /// a fetch: at `START`, which starts the fetch and goes to `XCTGO`
    /// (simple, `START`). If this model is at `XCTGO` with the fetch in
    /// progress (the dispatch `NICOND-FETCH`), the loader thus runs one
    /// word more. The state is then that before the `NICOND` word took
    /// the fetch: the time base is that of one event before, the due tick
    /// is the copy of the 1 ms flag (DPMC E3), which the `NICOND` word
    /// took before a tick at its end, and the copy is the 1 ms flag that
    /// DPM6 E16 latched for the fetch. The loader runs that event in its
    /// `START` word, latches the same flag for its fetch, and reaches
    /// `XCTGO` with the state of this model.
    pub fn processor_state(&self) -> Result<ProcState, String> {
        if !self.its_microcode() {
            return Err(NOT_ITS.into());
        }
        if !self.at_boundary && !self.csl.halt_loop {
            return Err("the model is not at an instruction boundary".into());
        }
        let apr = self.work("APR");
        let (flg, pi) = (self.reg36("FLG"), self.reg36("PI"));
        let mut t = self.time;
        let (mut tick_due, mut one_ms_copy) = (self.one_ms, self.one_ms_sync);
        let nicond_fetch = crate::ucode::tag("NICOND").map(|n| n | 0o17);
        if self.at_boundary && Some(self.upc) == nicond_fetch && t.back() {
            (tick_due, one_ms_copy) = (self.one_ms_sync, self.one_ms_latched);
        }
        let (ucycle_q, ucycle_r, ucycle_d) = t.inc.ns_parts();
        let half = |w: W36| Half::wrap(w.field(18, 35));
        Ok(ProcState {
            ac: self.ram_file[..128].to_vec(),
            pc: half(self.reg36("PC")),
            flags: record::flag_half(self.flags),
            oneproc: match (flg.bit(8), flg.bit(10)) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            },
            apr_enables: apr.field(24, 31) as u8,
            apr_flags: self.apr_flags,
            apr_level: apr.field(33, 35) as u8,
            pi_on: pi.bit(28),
            pi_active: pi.field(29, 35) as u8,
            pi_requested: pi.field(11, 17) as u8,
            pi_in_progress: pi.field(21, 27) as u8,
            paging: apr.field(22, 23) == 3,
            ebr: self.reg36("EBR"),
            ubr: self.reg36("UBR"),
            dbr: ["DBR1", "DBR2", "DBR3", "DBR4"]
                .iter()
                .map(|n| self.work(n))
                .collect(),
            hsb: self.work("HSBADR"),
            pcst: self.work("PCST"),
            time: vec![self.work("TIME0"), self.work("TIME1")],
            period: self.work("PERIOD"),
            ttg: self.work("TTG"),
            quantum: self.work("QUAN"),
            count: self.instructions,
            last_tick: 0,
            per_ms: 0,
            time_ns: t.ns(),
            time_rem: t.ns_rem(),
            msec: t.msec() as u16,
            msec_rem: t.msec_rem(),
            ucycle_q,
            ucycle_r,
            ucycle_d,
            tick_due,
            uop_state: true,
            uop_page_table: self.page_table.iter().map(|e| e.value()).collect(),
            uop_one_ms_copy: one_ms_copy,
        })
    }

    /// Clear the page table as the microcode clears it: CLRPT writes DP 0
    /// into each entry (inout, CLRPT). A checkpoint of the software
    /// processor does not have the page table, so its load clears it.
    pub fn clear_page_table(&mut self) {
        self.page_table
            .iter_mut()
            .for_each(|e| *e = PageEntry::default());
    }

    /// Set the processor state of a checkpoint, and start the processor
    /// at the instruction boundary. The model must have reached the halt
    /// loop after a reset (`console_reset`): the microcode then has its
    /// constants in the 2901 and in the RAM file. The page table and the
    /// copy of the 1 ms flag come from the state of the model
    /// (`uop_state`); a state without it (from `ks10-core-soft`) clears
    /// the page table. The microcode continues as after a
    /// `NEXT INST` word without a fetch: at `NICOND` with the dispatch of
    /// NICOND 09–11, so that a trap or a halt that is due comes first
    /// (simple, `NICOND`); the normal case is `START`, which fetches the
    /// instruction at PC. A 1 ms tick that is due sets the 1 ms flag.
    /// Without the state of the model, its copy is set too, unless the
    /// tick came in the `NICOND` word, the last event of the time base
    /// (`TimeBase::ticked_last`). The time base takes `time_ns`, the MSEC
    /// counter and `ucycle_ns` of the state; a state without `ucycle_ns`
    /// (`ucycle_d` 0: from `ks10-core-soft`) keeps the `ucycle_ns` of the
    /// model, with the remainders 0. If `running` is false, the microcode
    /// stays in the halt loop: the console command CO then continues at
    /// PC (inout, CONT).
    pub fn set_processor_state(&mut self, s: &ProcState, running: bool) -> Result<(), String> {
        s.check()?;
        if !self.its_microcode() {
            return Err(NOT_ITS.into());
        }
        let mut time = self.time;
        if s.ucycle_d != 0 {
            time.inc = Increment::new(s.ucycle_q, s.ucycle_r, s.ucycle_d)
                .map_err(|e| format!("ucycle_ns: {e}"))?;
        } else if s.time_rem != 0 || s.msec_rem != 0 {
            return Err("a remainder of the time base without ucycle_ns".into());
        }
        time.set(s.time_ns, s.time_rem, u64::from(s.msec), s.msec_rem)?;
        if !self.csl.halt_loop {
            return Err("the microcode is not in the halt loop".into());
        }
        let nicond_tag = crate::ucode::tag("NICOND").ok_or("no tag NICOND")?;
        self.ram_file[..128].copy_from_slice(&s.ac);
        let set_reg = |m: &mut Machine, name: &str, w: W36| {
            m.alu.reg[Self::reg_index(name)] = alu::d_input(w);
        };
        let set_work = |m: &mut Machine, name: &str, w: W36| {
            m.ram_file[Self::work_index(name)] = w;
        };
        set_reg(self, "PC", W36::from_halves(Half::ZERO, s.pc));
        set_reg(self, "EBR", s.ebr);
        set_reg(self, "UBR", s.ubr);
        // FLG.1PROC and FLG.2PROC: bits 8 and 10 of the left half (the
        // number field bits 98 and 100 with HOLD RIGHT).
        let flg =
            (u64::from(s.oneproc >= 1) << (35 - 8)) | (u64::from(s.oneproc == 2) << (35 - 10));
        set_reg(self, "FLG", W36::wrap(flg));
        // The RDPI word (inout, RDPI) and the PI hardware as LOADPI loads
        // it: .NOT. (PI.RH AND PI.LH ,, PI.RH).
        let pi = W36::from_halves(
            Half::wrap(u64::from(s.pi_requested)),
            Half::wrap(
                (u64::from(s.pi_in_progress) << 8)
                    | (u64::from(s.pi_on) << 7)
                    | u64::from(s.pi_active),
            ),
        );
        set_reg(self, "PI", pi);
        let t0 = W36::from_halves(
            Half::wrap(pi.field(18, 35) & pi.field(0, 17)),
            Half::wrap(pi.field(18, 35)),
        );
        self.pi = W36::wrap(!t0.get() & W36::MASK);
        // WORK[APR] (inout, WRAPR, WREBR) and the APR enables that SET APR
        // ENABLES loaded from it.
        let apr = W36::from_halves(
            Half::ZERO,
            Half::wrap(
                (if s.paging { 0o30000 } else { 0 })
                    | (u64::from(s.apr_enables) << 4)
                    | u64::from(s.apr_level),
            ),
        );
        set_work(self, "APR", apr);
        self.apr_enables = apr;
        self.apr_flags = s.apr_flags;
        for (n, w) in ["DBR1", "DBR2", "DBR3", "DBR4"].iter().zip(&s.dbr) {
            set_work(self, n, *w);
        }
        set_work(self, "HSBADR", s.hsb);
        set_work(self, "PCST", s.pcst);
        set_work(self, "TIME0", s.time[0]);
        set_work(self, "TIME1", s.time[1]);
        set_work(self, "PERIOD", s.period);
        set_work(self, "TTG", s.ttg);
        set_work(self, "QUAN", s.quantum);
        self.flags = record::flags_of_half(s.flags);
        // LOAD AC BLOCKS from UBR (DPE5 E308).
        self.cur_block = s.ubr.field(6, 8) as u8;
        self.prev_block = s.ubr.field(9, 11) as u8;
        (self.instructions, self.idle) = (s.count, 0);
        self.time = time;
        // A due tick: DPMC E1 is set. Without the state of the model, its
        // copy E3 took E1 at the clock of the NICOND word, before a tick at
        // the end of that word.
        self.one_ms = s.tick_due;
        if s.uop_state {
            for (e, v) in self.page_table.iter_mut().zip(&s.uop_page_table) {
                *e = PageEntry::of_value(*v);
            }
            self.one_ms_sync = s.uop_one_ms_copy;
        } else {
            self.clear_page_table();
            self.one_ms_sync = s.tick_due && !self.time.ticked_last();
        }
        self.record = None;
        self.record_due = false;
        if !running {
            self.at_boundary = false;
            return Ok(());
        }
        let c = &mut self.csl;
        (c.run, c.cont, c.execute, c.halt_loop) = (true, false, false, false);
        self.memory_cycle = false;
        self.pxct = Pxct::default();
        self.trap_cycle = self.nicond() < 4;
        self.upc = nicond_tag | self.nicond();
        self.at_boundary = true;
        self.writes = 0;
        self.write_hash = record::HASH_START;
        Ok(())
    }

    /// NICOND 09–11 (CRA2 E147, DPE9 E125): the first active input of
    /// 0 EA1, 1 TRAP 3, 2 TRAP 2, 3 TRAP 1, 4 EF1, 5 not RUN, 6 EK1, 7.
    /// EA1, EF1 and EK1 are inactive (docs/data-path.md, "NICOND").
    fn nicond(&self) -> u16 {
        let trap_en = self.csl.trap_en && self.apr_enables.bit(22);
        let f = self.flags;
        if trap_en && f.trap2 && f.trap1 {
            1
        } else if trap_en && f.trap2 {
            2
        } else if trap_en && f.trap1 {
            3
        } else if !self.csl.run {
            5
        } else {
            7
        }
    }

    /// The highest PI level in progress, PI CURRENT (DPEB E134). The WRU
    /// cycle sends it on bus data 15 to 17 (DPEB E96; EK-OKS10-TM-002
    /// 5.6.6).
    fn pi_current(&self) -> Option<u8> {
        (1..=7).find(|n| !self.pi.bit(20 + u32::from(*n)))
    }

    /// I/O LATCH at the clock of a microcycle (CRA2 E148, E183, E184),
    /// before the cycles of the word set it: E98 takes the old I/O LATCH
    /// (DISP & SKIP EN with SYNC, E31), so `SKIP/-IO BUSY` reads the copy
    /// from the end of the previous microcycle, and `CLR IO LATCH` clears
    /// the latch (archive/ucode-core/docs/pl-core.md, decision 34).
    fn bus_clock(&mut self, clr_latch: bool) {
        let b = &mut self.bus;
        b.io_latch_skip = b.io_latch;
        b.io_latch = b.io_latch && !clr_latch;
    }

    /// The command/address cycle of an I/O read, a WRU cycle or a vector
    /// cycle (EK-OKS10-TM-002 5.3.6, 5.3.7), after the clock of the word
    /// that starts it. The controller reads its register now. The answer
    /// comes from `ks10_machine::bus`: its word reaches MB in the word that
    /// completes the cycle, and it sets I/O LATCH at once if it has I/O
    /// DATA CYCLE (archive/ucode-core/docs/pl-core.md, decision 34). A cycle with no answer
    /// leaves the latch at 0.
    fn io_command(&mut self) -> Result<(), Stop> {
        let address = self.bus_address() as u32;
        let f = self.vma_flags;
        self.bus.reply = None;
        self.bus.read_pending = false;
        let cycle = if f.wru || f.vector {
            let Some(level) = self.pi_current() else {
                return Err(self.unmodelled("WRU or vector cycle with no PI level in progress"));
            };
            if f.wru {
                ReadCycle::Wru { level }
            } else {
                ReadCycle::Vector { address, level }
            }
        } else {
            ReadCycle::Read {
                address,
                byte: f.io_byte,
            }
        };
        let console = ConsoleRegister {
            data: self.csl.data,
            io_data_cycle: self.csl.io_data_cycle,
        };
        let now = self.now();
        self.io_cycles += 1;
        let answer = match bus::read(&mut self.io, &self.memory, console, cycle, now) {
            Ok(a) => a,
            Err(bus::Unmodelled(what)) => return Err(self.unmodelled(what)),
        };
        self.log.io_read = Some(IoRead {
            address,
            byte: f.io_byte,
            cycle,
            answer,
        });
        self.bus.read_pending = true;
        if let Some(a) = answer {
            self.bus.reply = Some(a.word);
            self.bus.io_latch |= a.sets_latch;
        }
        Ok(())
    }

    /// The word of an I/O read for the word that completes the cycle: the
    /// answer to its command.
    fn io_read_data(&mut self) -> Result<W36, Stop> {
        self.bus.read_pending = false;
        self.bus.reply.take().ok_or_else(|| {
            self.unmodelled("I/O read that no controller answers: the processor waits")
        })
    }

    /// Run until `done` is true, for at most `limit` microcycles. Returns
    /// whether `done` became true.
    pub fn run_until(&mut self, limit: u64, done: impl Fn(&Machine) -> bool) -> Result<bool, Stop> {
        for _ in 0..limit {
            if done(self) {
                return Ok(true);
            }
            self.step()?;
        }
        Ok(done(self))
    }

    /// The console command SM and the start of a boot command (cmds.m80,
    /// SM1, BT.GO). MRINT: RUN, EXECUTE and CONTINUE to 0, CRAM RESET, DP
    /// RESET and the bus RESET (hcore.m80, MRCMD, MRINT). Then the 8080
    /// deposits all ones in location 0, sets the CRAM address to 0, starts
    /// the clock and waits for HALT LOOP. BT.GO then sets the default
    /// enables: 1 MSEC EN and CACHE EN (condef.m80, DEFLTE), TRAP EN
    /// (TRPDEF). Which registers DP RESET clears is not modelled
    /// (docs/unknowns.md); the power-up sequence sets the state that the
    /// microcode uses.
    ///
    /// The clears of MRINT are one control, [`Machine::ctrl_master_reset`]
    /// (archive/ucode-core/docs/pl-core.md, decision 37).
    ///
    /// While SM1 runs, register 100 has only the parity bits (PARBT AND
    /// 140), so 1 MSEC EN and CACHE EN are 0. The wait in HLTCM (DELAY.
    /// with 255 loops of DCR, PUSH, POP and JNZ: 9180 8080 states) takes
    /// more than 1 ms **[estimate]**: the 8080A runs at 3 MHz or less. So
    /// the 1 ms flag (DPMC E1) takes 0 at least once.
    fn console_reset(&mut self) -> Result<(), Stop> {
        self.ctrl_master_reset();
        self.memory.set(0, W36::ONES);
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| m.csl.halt_loop)? {
            return Err(self.unmodelled("the microcode does not reach the halt loop"));
        }
        self.millisecond();
        let c = &mut self.csl;
        (c.one_ms_en, c.cache_en, c.trap_en) = (true, true, true);
        Ok(())
    }

    /// A memory reference of the program at `address`, for
    /// [`Machine::debug`]: a fetch for the breakpoint on a physical
    /// address, a read or a write for the watch address.
    fn debug_ref(&mut self, address: usize) {
        let a = address as u32;
        if self.cycle.read && self.vma_flags.fetch {
            let pc = self.vma.field(18, 35) as u32;
            self.debug.fetch_ref(self.instructions, a, pc);
        } else if self.cycle.read {
            self.debug.data_ref(a, false);
        } else if self.cycle.write {
            self.debug.data_ref(a, true);
        }
    }

    /// The console command HA **[its]** (cmds.m80, HACMD, HLTCM): RUN,
    /// EXECUTE and CONTINUE 0 (a write of 212/0), then a wait for the halt
    /// loop. The microcode halts at the end of the instruction (inout,
    /// `HALTED`).
    pub fn console_halt(&mut self) -> Result<(), Stop> {
        let c = &mut self.csl;
        (c.run, c.execute, c.cont) = (false, false, false);
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| m.csl.halt_loop)? {
            return Err(self.unmodelled("the microcode does not reach the halt loop after HA"));
        }
        Ok(())
    }

    /// The console command CO (cmds.m80, COCMD): CONTINUE and RUN (a write
    /// of 212/5). The microcode leaves the halt loop.
    pub fn console_continue(&mut self) {
        let c = &mut self.csl;
        (c.execute, c.cont, c.run) = (false, true, true);
    }

    /// The console command SI **[its]** (cmds.m80, SICMD): CONTINUE (a
    /// write of 212/1) with RUN 0. The microcode clears CONTINUE (DNF),
    /// does one instruction and halts again.
    pub fn console_single(&mut self) -> Result<(), Stop> {
        let c = &mut self.csl;
        (c.execute, c.cont, c.run) = (false, true, false);
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| !m.csl.cont)? {
            return Err(self.unmodelled("the microcode does not clear CONTINUE after SI"));
        }
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| m.csl.halt_loop)? {
            return Err(self.unmodelled("the microcode does not halt after SI"));
        }
        Ok(())
    }

    /// The PC: the right half of the 2901 register `A/PC`.
    pub fn pc(&self) -> W36 {
        alu::word(self.alu.reg[self.pc_register])
    }

    /// AC `k` of the current AC block (RAM file locations 0–177).
    pub fn ac(&self, k: usize) -> W36 {
        self.ram_file[(usize::from(self.cur_block & 7) << 4) + (k & 15)]
    }

    /// The processor is at the start of a pass of the ITS idle loop, or of
    /// a short loop that [`Machine::step_idle`] tries
    /// ([`Machine::loop_period`]).
    pub fn in_idle_loop(&self) -> bool {
        self.idle_loop().is_some() || self.loop_period().is_some()
    }

    /// The PC of the boundary `k` boundaries before the last one.
    fn pc_back(&self, k: usize) -> u32 {
        let i = (self.pc_count - 1 - k as u64) % PC_RING as u64;
        self.pc_ring[i as usize]
    }

    /// The period of a loop of at most [`LOOP_PERIOD_MAX`] instructions,
    /// if the last two passes had the same PCs and the model may try it:
    /// at an instruction boundary, not with the CSL model, the trace or a
    /// stop of the operator, and not before the wait after a failure.
    fn loop_period(&self) -> Option<usize> {
        if !self.at_boundary
            || self.csl_model
            || self.trace.is_some()
            || self.debug.on
            || self.instructions < self.loop_retry.0
        {
            return None;
        }
        (1..=LOOP_PERIOD_MAX).find(|&p| {
            self.pc_count >= 2 * p as u64
                && self.pc_back(0) == self.pc_back(p)
                && (1..p).all(|k| self.pc_back(k) == self.pc_back(k + p))
        })
    }

    /// Do `n` instructions with `step`, with a trace of the memory
    /// references. Returns the trace, or `None` if an instruction took more
    /// than [`LOOP_INSTRUCTION_CYCLES`].
    fn traced_instructions(&mut self, n: u64) -> Result<Option<Vec<u64>>, Stop> {
        self.trace = Some(Vec::new());
        let end = self.instructions + n;
        let mut r = Ok(true);
        while r == Ok(true) && !(self.instructions == end && self.at_boundary) {
            let (i, c) = (self.instructions, self.cycles);
            while self.instructions == i {
                if let Err(e) = self.step() {
                    r = Err(e);
                    break;
                }
                if self.cycles - c > LOOP_INSTRUCTION_CYCLES {
                    r = Ok(false);
                    break;
                }
            }
        }
        let t = self.trace.take().unwrap_or_default();
        r.map(|ok| ok.then_some(t))
    }

    /// A failed try of a loop: wait, twice as long as the last time.
    fn loop_failed(&mut self) -> Result<u64, Stop> {
        let wait = self.loop_retry.1;
        self.loop_retry = (self.instructions + wait, (wait * 2).min(LOOP_RETRY_MAX));
        Ok(0)
    }

    /// The passes of a loop of `p` instructions at once
    /// ([`Machine::step_idle`]). A pass A finds the memory words that the
    /// loop writes. A pass B must then leave all the state as it was: the
    /// registers, the RAM file, the page table, those memory words, and
    /// the rest of [`Machine::idle_view`]; it must write no other memory
    /// word, do no I/O cycle and print nothing. Then each later pass is the
    /// same as pass B, up to the microcycle of the next 1 ms tick and the
    /// device deadline: the model adds their instructions, microcycles,
    /// ticks and time, and the record is that of the end of pass B with
    /// the new counts. If pass B reads the MSEC counter (DBM input 2, as
    /// `RDTIME` does), the bits that it reads must not change in pass B,
    /// and the passes at once end before they change.
    fn loop_passes(&mut self, p: usize, limit: u64) -> Result<u64, Stop> {
        let p = p as u64;
        // Passes A and B run as `step` does: they must end before `limit`.
        // A tick or a device event in them changes the state, and the try
        // fails.
        if self.instructions + 2 * p >= limit {
            self.step()?;
            return Ok(0);
        }
        let Some(a) = self.traced_instructions(p)? else {
            return self.loop_failed();
        };
        let of_kind = |t: &[u64], kind: u64| -> Vec<usize> {
            t.iter()
                .filter(|e| (**e >> 22) & 3 == kind)
                .map(|e| (*e & 0o17777777) as usize)
                .collect()
        };
        let written: std::collections::BTreeSet<usize> =
            of_kind(&a, TRACE_WRITE).into_iter().collect();
        if !of_kind(&a, TRACE_DEVICE_WRITE).is_empty() || !self.at_boundary {
            return self.loop_failed();
        }
        let deadline = self.device_deadline();
        let view = self.idle_view();
        let (regs, ram) = (self.alu.reg, self.ram_file.clone());
        let pages = self.page_table.clone();
        let words: Vec<_> = written.iter().map(|&w| self.memory.stored(w)).collect();
        let (start, io) = (self.instructions, self.io_cycles);
        let (cycles, ticks) = (self.cycles, self.ticks);
        let (time_reads, time) = (self.time_reads, self.time);
        let Some(b) = self.traced_instructions(p)? else {
            return self.loop_failed();
        };
        let same = self.at_boundary
            && self.instructions == start + p
            && of_kind(&b, TRACE_WRITE).iter().all(|w| written.contains(w))
            && of_kind(&b, TRACE_DEVICE_WRITE).is_empty()
            && self.io_cycles == io
            && view.quiet
            && self.idle_view() == view
            && self.alu.reg == regs
            && self.ram_file == ram
            && self.page_table == pages
            && written
                .iter()
                .zip(&words)
                .all(|(&w, s)| self.memory.stored(w) == *s)
            && self.device_deadline() == deadline
            && deadline > self.now();
        let pass_cycles = self.cycles - cycles;
        let reads_time = self.time_reads != time_reads;
        if !same || !self.one_time_value(reads_time, &time, pass_cycles) {
            return self.loop_failed();
        }
        self.loop_retry.1 = LOOP_RETRY_MIN;
        let k = self
            .passes_before_events(pass_cycles, deadline, reads_time)
            .min(limit.saturating_sub(1 + self.instructions) / p);
        if k == 0 {
            return Ok(0);
        }
        self.instructions += k * p;
        self.cycles += k * pass_cycles;
        self.ticks += k * (self.ticks - ticks);
        if !self.wall_clock {
            let t = self.time.events(k * pass_cycles);
            debug_assert_eq!(t, 0, "a tick in the passes at once");
        }
        if let Some(r) = &mut self.record {
            r.count = self.instructions;
            r.cycles = self.cycles;
        }
        Ok(k * p)
    }

    /// The console command ST (cmds.m80, STINT, EXINT, COCMD): EXECUTE of
    /// JRST `addr`, then CONTINUE and RUN. The 8080 checks that the
    /// microcode clears CONTINUE (DNF). With RUN 0, the microcode halts at
    /// the end of the JRST (inout, `HALTED`: halt code 2 in location 0, PC
    /// in location 1, the halt status block). LONG.DELAY gives it the time
    /// to reach the halt loop before CONTINUE and RUN.
    fn console_start(&mut self, addr: u32) -> Result<(), Stop> {
        let c = &mut self.csl;
        c.data = W36::wrap(0o254000 << 18 | u64::from(addr & 0o777777));
        c.io_data_cycle = true;
        (c.execute, c.cont) = (true, true);
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| !m.csl.cont)? {
            return Err(self.unmodelled("the microcode does not clear CONTINUE after EXECUTE"));
        }
        if !self.run_until(CONSOLE_WAIT_CYCLES, |m| m.csl.halt_loop)? {
            return Err(self.unmodelled("the microcode does not halt after EXECUTE"));
        }
        self.console_continue();
        Ok(())
    }

    /// The master reset of the core in the PL, `CTRL.MASTER_RESET`
    /// (archive/ucode-core/docs/pl-core.md, decision 37): the microcode address 0; RUN,
    /// CONTINUE, EXECUTE, 1 MSEC EN, CACHE EN and HALT LOOP 0; DP RESET
    /// (the APR flags, NXM ERR, BAD DATA ERR); the bus RESET (the bus
    /// state, and the devices of the model, which are on the PS for the
    /// core); and PAGE WRITE EN 0. The cleared word of the
    /// microinstruction register could do a page write that a word before
    /// the reset asked for; no supported microcode sees it, so the reset
    /// clears PAGE WRITE EN. No microcycle runs. The console then runs
    /// the microcode to the halt loop (`console_reset`).
    pub fn ctrl_master_reset(&mut self) {
        let c = &mut self.csl;
        (c.run, c.cont, c.execute) = (false, false, false);
        (c.one_ms_en, c.cache_en) = (false, false);
        c.halt_loop = false;
        self.bus_reset();
        self.dp_reset();
        self.page_write_en = false;
        self.upc = 0;
    }

    /// Set the size of main memory to `words`: a memory cycle to a word
    /// at `words` or above is a nonexistent memory (NXM ERR). The words
    /// below keep their data. The guest memory of the system in the PL
    /// has `MEM_WORDS` words (spec/regmap.toml), fewer than
    /// [`MEMORY_WORDS`]. A larger `words` changes nothing.
    pub fn set_memory_words(&mut self, words: usize) {
        self.memory.truncate(words);
    }

    /// The bus RESET of the console (register 100 bit 7): the Unibus
    /// adapters and the bus state.
    pub fn bus_reset(&mut self) {
        self.io.reset(&mut self.memory);
        self.bus = Bus::default();
    }

    /// DP RESET (register 204 bit 2) clears the APR flags **[manual]**
    /// (CSL4 E156; M8621-0-DPMA rev B, E23, E87; DPMB). RESET A also gives
    /// MEM WAIT (DPM5 E8), so CLEAR MEM CYCLE clears NXM ERR (DPMC E4).
    pub fn dp_reset(&mut self) {
        self.apr_flags = 0;
        self.nxm_err = false;
        self.bad_data_err = false;
    }

    /// CRA/M RESET (register 204 bit 0) clears the microinstruction
    /// register (EK-OKS10-TM-002 5.4.6).
    pub fn cram_reset(&mut self) {
        self.mir_clear = true;
    }

    /// CSL4 INT 10 L, a pulse of the 8080 write to 116, presets APR flag 31
    /// **[manual]** (M8616-0-CSL4 rev C, E171, E170, E163; DPMB E158).
    pub fn int_10(&mut self) {
        self.apr_flags |= 1;
    }

    /// The doorbell to the CSL board since the last call (`csl_interrupt`).
    pub fn take_doorbell(&mut self) -> bool {
        std::mem::take(&mut self.csl_interrupt)
    }

    /// Run microcycles for at least `n` ticks, or to a stop. Returns the
    /// ticks that ran: the last microcycle can end after `n`.
    pub fn run_ticks(&mut self, n: u64) -> Result<u64, Stop> {
        let start = self.ticks;
        while self.ticks - start < n {
            self.step()?;
        }
        Ok(self.ticks - start)
    }

    /// CRAM ADR LOAD: the diagnostic address register takes the 12 bits
    /// that CRA R CLK latched (EK-OKS10-TM-002 5.3.8).
    pub fn cram_address_load(&mut self, data: u16) {
        self.diag_address = data & 0o7777;
    }

    /// CRAM WRITE with diagnostic function `function`: 12 bits of the
    /// control RAM word at the diagnostic address (`cram::write_segment`).
    /// With the microinstruction register clear, the dispatch selects the
    /// diagnostic address, so it is the address of the control RAM
    /// (EK-OKS10-TM-002 5.4.6).
    /// The control RAM.
    pub fn cram(&self) -> &[Microword] {
        &self.cram
    }

    pub fn cram_write(&mut self, function: u8, data: u16) -> Result<(), &'static str> {
        if function > 7 {
            return Err("a CRAM write with DIAG 10");
        }
        if !self.mir_clear {
            return Err("a CRAM write without CRA/M RESET");
        }
        let a = usize::from(self.diag_address & 0o3777);
        self.set_cram_word(a, crate::cram::write_segment(self.cram[a], function, data));
        Ok(())
    }

    fn drom_word(&self) -> u64 {
        self.drom[usize::from(self.ir & 0o777)]
    }

    /// The address of the next microinstruction (CRA1, CRA2, DPEA), and
    /// the stack.
    fn next_address(
        &mut self,
        mw: Microword,
        scad: Option<u16>,
        out: &Outputs,
        jfcl: [bool; 4],
    ) -> Result<u16, Stop> {
        use crate::drom::drom_field;
        use crate::fields::d;
        let dw = self.drom_word();
        let dr = |f| drom_field(dw, f) as u16;
        let ad_zero = out.adl_zero() && out.adr_zero();
        let y = alu::word(out.y);
        let diag = if self.mir_clear { self.diag_address } else { 0 };

        // Skip: bit 11.
        let skip = get(mw, u::SKIP);
        let (en, sel) = (skip >> 3, skip & 7);
        let mut skip_bit = false;
        if sel != 0 {
            if en & 4 == 0 {
                skip_bit |= match sel {
                    1 => out.carry_out,
                    2 => out.adl_zero(),
                    3 => out.adr_zero(),
                    4 => !self.flags.user,
                    5 => self.flags.fpd,
                    6 => self.ac == 0,
                    7 => self.interrupt_req,
                    _ => return Err(self.unmodelled(format!("SKIP group 40, input {sel}"))),
                };
            }
            if en & 2 == 0 {
                skip_bit |= match sel {
                    1 => out.carry_02,
                    2 => out.adl_sign(),
                    3 => out.adr_sign(),
                    4 => self.flags.pcu,
                    // JFCL SKIP (DPE9 E108).
                    5 => jfcl.iter().any(|b| *b),
                    // DP CRY1: DP SIGN XOR DP 00 (DP OVERFLOW), XOR CARRY OUT
                    // (M8620-0-DPE9 rev A1, E504). DP is Y.
                    6 => {
                        let v = out.y.get();
                        let overflow = (v >> 39 & 1) != (v >> 37 & 1);
                        overflow ^ out.carry_out
                    }
                    // TXXX: DROM TXXX EN (a copy of DROM bit 9) XOR AD=0
                    // (DPEA E319; EK-OKS10-TM-002 5.4.2).
                    7 => ((dw >> (35 - 9)) & 1 != 0) ^ ad_zero,
                    _ => return Err(self.unmodelled(format!("SKIP group 20, input {sel}"))),
                };
            }
            if en & 1 == 0 {
                skip_bit |= match sel {
                    1 => self.trap_cycle,
                    2 => ad_zero,
                    3 => self.sc & 0o1000 != 0,
                    // CRA2 E98: the console and the 1 ms flag.
                    4 => self.csl.execute,
                    // -IO BUSY: NOT I/O LATCH (CRA2 E98 D1).
                    5 => !self.bus.io_latch_skip,
                    6 => !self.csl.cont,
                    7 => !self.one_ms_sync,
                    _ => return Err(self.unmodelled(format!("SKIP group 10, input {sel}"))),
                };
            }
        }

        // Dispatch.
        let disp = get(mw, u::DISP);
        let (en, sel) = (disp >> 3, disp & 7);
        let ret = en & 2 == 0 && sel & 3 == 1;
        let call = get(mw, u::CALL) != 0;
        if ret && call {
            return Err(self.unmodelled("CALL and RETURN together"));
        }
        let sbr_ret = self.stack[usize::from(self.sp & 15)];
        // DPEA E118: AC replaces the low four bits of the ROM J.
        let j_low = if dr(d::ACDISP) != 0 {
            u16::from(self.ac & 15)
        } else {
            dr(d::J) & 15
        };
        let a_eq_j = dr(d::I) != 0;
        let mut low = 0u16; // bits 08–11
        let mut high = 0u16; // bits 00–07
        if en & 4 == 0 {
            low |= match sel {
                0 => 0,
                1 => y.field(18, 21) as u16,
                2 => j_low,
                3 => {
                    if a_eq_j {
                        j_low
                    } else {
                        dr(d::A)
                    }
                }
                4 => {
                    (u16::from(ad_zero) << 3)
                        | ((y.field(8, 9) as u16) << 1)
                        | u16::from(out.y.get() >> 39 & 1 != 0)
                }
                5 => y.field(32, 35) as u16,
                6 => dr(d::A),
                _ => dr(d::B),
            };
        }
        if en & 2 == 0 {
            let rom_j_high = (dr(d::J) >> 4) & 15;
            high |= match sel & 3 {
                // The diagnostic address register (CRA1 E516 to E521). It
                // reads 0 outside the cleared word of the microinstruction
                // register (archive/ucode-core/docs/pl-core.md, decision 37).
                0 => diag >> 4 & 0o377,
                1 => sbr_ret >> 4,
                2 => 0b0011_0000 | rom_j_high,
                _ => {
                    let aread_04_07 = if a_eq_j { rom_j_high } else { 0b0010 };
                    (if a_eq_j { 0b0011_0000 } else { 0 }) | aread_04_07
                }
            };
        }
        if en & 1 == 0 {
            low |= match sel {
                0 => diag & 15,
                1 => sbr_ret & 15,
                2 => {
                    // MUL: 0, FLAG QR 37, FK2, 0. FK2 is a backplane pin
                    // with no known source; it does not matter if J has
                    // bit 10 set.
                    if get(mw, u::J) & 2 == 0 {
                        return Err(self.unmodelled("DISP/MUL with J bit 10 clear (FK2)"));
                    }
                    u16::from(self.e603.qr_37) << 2
                }
                // PAGE FAIL: the backplane inputs EU1, FE2, FL2 and FS2
                // are 0 (archive/ucode-core/docs/pl-core.md, decision 33).
                3 => 0,
                // NICOND: MEMORY CYCLE and NICOND 09–11.
                4 => (u16::from(self.memory_cycle) << 3) | self.nicond(),
                5 => byte_disp(y),
                6 => {
                    let jrst0 = self.ir == 0o254 && self.ac == 0;
                    (u16::from(!jrst0) << 3)
                        | (u16::from(self.indirect) << 2)
                        | (u16::from(self.xr == 0) << 1)
                }
                // SCAD 0 (sel is 3 bits).
                _ => {
                    let s = scad.expect("SCAD for DISP/SCAD0");
                    u16::from(s & 0o1000 != 0) << 1
                }
            };
        }
        let next = (get(mw, u::J) as u16 | (high << 4) | low | u16::from(skip_bit)) & 0o7777;
        if call {
            self.sp = (self.sp + 1) & 15;
            self.stack[usize::from(self.sp)] = self.upc;
        }
        if ret {
            self.sp = self.sp.wrapping_sub(1) & 15;
        }
        Ok(next)
    }
}

impl boot::Processor for Machine {
    fn bus(&mut self) -> (&mut Memory, &mut Io, u64) {
        let now = self.now();
        (&mut self.memory, &mut self.io, now)
    }

    fn master_reset(&mut self) {
        if let Err(s) = self.console_reset() {
            self.pending_stop = Some(s);
        }
    }

    fn start_at(&mut self, addr: u32) {
        if self.pending_stop.is_none()
            && let Err(s) = self.console_start(addr)
        {
            self.pending_stop = Some(s);
        }
    }

    fn has_control_ram(&self) -> bool {
        true
    }

    fn load_control_ram(&mut self, ram_file: &[W36]) {
        let cram = crate::cram::cram_from_ram_file_unchecked(ram_file)
            .expect("the boot commands read a whole RAM file");
        self.load_cram(&cram);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cram::CRAM_WORDS;

    // A device read of a word with one wrong check bit gives corrected
    // data (EK-OKS10-TM-002 Table 5-6), presets APR flag 29 and is in the
    // log of the microcycle.
    #[test]
    fn a_corrected_device_read_is_in_the_log() {
        let mut m = Machine::its(W40::ZERO);
        assert!(m.memory.inject(0o100, W36::ZERO, 1));
        m.memory.device_read(0o100);
        m.device_reads();
        assert!(m.log.corrected);
        assert_eq!(m.apr_flags & APR_CORRECTED, APR_CORRECTED);
    }

    /// A word of the number field with the given bits (0 at the left).
    fn num(bits: &[u32]) -> u32 {
        bits.iter().fold(0, |a, b| a | 1 << (17 - b))
    }

    /// A cycle that starts with the number field `start` at address 100
    /// and completes in the next word with DP = 5. The word at 100 is 7.
    fn run_cycle(start: &[u32]) -> Machine {
        // MEM, the number field, DEST/A (Y is the A register), DBUS/DP,
        // RAMADR/VMA, no dispatch.
        let word = |n: u32, a: u32, j: u32| {
            Microword::from_bits(0)
                .with(u::MEM, 1)
                .with(u::DBUS, 1)
                .with(u::RAMADR, 4)
                .with(u::NUM, n)
                .with(u::A, a)
                .with(u::DISP, 0o70)
                .with(u::J, j)
        };
        let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
        cram[0] = word(num(start), 1, 1);
        cram[1] = word(num(&[16]), 3, 2);
        let mut m = Machine::new(cram, vec![0; DROM_WORDS], W40::ZERO);
        m.alu.reg[1] = alu::d_input(W36::wrap(0o100));
        m.alu.reg[3] = alu::d_input(W36::wrap(5));
        m.memory.set(0o100, W36::wrap(7));
        m.step().unwrap();
        m.step().unwrap();
        m
    }

    // Number field bits: 03 READ CYCLE, 05 WRITE CYCLE, 08 PHYSICAL,
    // 14 LDVMA, 16 WAIT (ks10, "# REDEFINED WHEN USED AS MEMORY CYCLE
    // CONTROL").
    #[test]
    fn a_write_cycle_writes_dp_of_the_completing_word() {
        let m = run_cycle(&[5, 8, 14, 16]);
        assert_eq!(m.memory[0o100], W36::wrap(5));
    }

    #[test]
    fn a_cycle_with_read_and_write_reads_and_does_not_write() {
        // DPMA WRITE CYCLE needs NOT MEM READ (DPMA E17, E21).
        let m = run_cycle(&[3, 5, 8, 14, 16]);
        assert_eq!(m.memory[0o100], W36::wrap(7));
        assert_eq!(m.mb, W36::wrap(7));
    }

    #[test]
    fn nxm_err_holds_apr_flag_27() {
        // SPEC/APR FLAGS (group 20, code 3) with DP 0 clears the flags,
        // but the preset of flag 27 holds it while NXM ERR is 1 (DPMB
        // E139).
        for (nxm, want) in [(true, APR_NXM), (false, 0)] {
            let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
            cram[0] = Microword::from_bits(0)
                .with(u::SPEC, 0o23)
                .with(u::DISP, 0o70)
                .with(u::J, 1);
            let mut m = Machine::new(cram, vec![0; DROM_WORDS], W40::ZERO);
            m.apr_flags = APR_NXM;
            m.nxm_err = nxm;
            m.step().unwrap();
            assert_eq!(m.apr_flags, want, "NXM ERR {nxm}");
        }
    }

    #[test]
    fn bad_data_err_holds_apr_flag_28() {
        // The same for flag 28 and BAD DATA ERR (DPMB E139; DPMC E10).
        for (bad, want) in [(true, APR_BAD_DATA), (false, 0)] {
            let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
            cram[0] = Microword::from_bits(0)
                .with(u::SPEC, 0o23)
                .with(u::DISP, 0o70)
                .with(u::J, 1);
            let mut m = Machine::new(cram, vec![0; DROM_WORDS], W40::ZERO);
            m.apr_flags = APR_BAD_DATA;
            m.bad_data_err = bad;
            m.step().unwrap();
            assert_eq!(m.apr_flags, want, "BAD DATA ERR {bad}");
        }
    }

    #[test]
    fn rpw_cycle_starts_no_cycle() {
        // E33 holds READ and WRITE and VMA is not an AC: the next MEM EN
        // word starts nothing (DPM5 E32, E5).
        let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
        cram[0] = Microword::from_bits(0)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[5, 8, 14, 16]))
            .with(u::A, 1)
            .with(u::DISP, 0o70)
            .with(u::J, 1);
        let mut m = Machine::new(cram, vec![0; DROM_WORDS], W40::ZERO);
        m.alu.reg[1] = alu::d_input(W36::wrap(0o100));
        m.vma = W36::wrap(0o200);
        m.vma_flags.physical = true;
        m.cycle = Cycle {
            read: true,
            write: true,
            ..Cycle::default()
        };
        m.step().unwrap();
        assert!(!m.memory_cycle);
        assert!(m.cycle.write && !m.cycle.read);
    }

    // PI REQ and the interrupt request, level by level as on DPEB
    // **[manual]** (E168, E154, E161, E147): level n requests with its
    // program request (bit 10 + n, active low), or with a bus request if
    // it is active (bit 28 + n, active low); level n is in progress if bit
    // 20 + n is 0. The masks of `pi_request` must give the same level.
    #[test]
    fn the_pi_request_is_that_of_the_levels() {
        let mut m = Machine::new(
            vec![Microword::from_bits(0); CRAM_WORDS],
            vec![0; DROM_WORDS],
            W40::ZERO,
        );
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..100_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            m.pi = W36::wrap(x);
            m.bus_requests = (x >> 36) as u8;
            let dp = m.pi;
            let req = (1..=7u8).find(|&n| {
                let k = u32::from(n);
                !dp.bit(10 + k) || (m.bus_requests & level_bit(n) != 0 && !dp.bit(28 + k))
            });
            let current = (1..=7u8).find(|&n| !dp.bit(20 + u32::from(n)));
            let int = !dp.bit(28) && req.is_some_and(|r| current.is_none_or(|c| r < c));
            assert_eq!(m.pi_request(), req, "{:o} {:o}", x, m.bus_requests);
            assert_eq!(m.interrupt_request(), int, "{:o} {:o}", x, m.bus_requests);
        }
    }

    // AC k of block b is RAM file location 20*b + k **[manual]**
    // (M8620-0-DPE6 rev B, as `ram_address` with RAMADR 0).
    #[test]
    fn an_ac_is_in_the_current_block() {
        let mut m = Machine::new(
            vec![Microword::from_bits(0); CRAM_WORDS],
            vec![0; DROM_WORDS],
            W40::ZERO,
        );
        m.cur_block = 3;
        m.ram_file[0o65] = W36::wrap(0o123);
        assert_eq!(m.ac(5).get(), 0o123);
        assert_eq!(m.ac(0o25).get(), 0o123, "k is 4 bits");
    }

    /// A model with a control RAM of zero words: each word jumps to 0.
    fn zero_machine() -> Machine {
        Machine::new(
            vec![Microword::from_bits(0); CRAM_WORDS],
            vec![0; DROM_WORDS],
            W40::ZERO,
        )
    }

    // docs/time.md, "Who reads the counters": each microcycle is an event
    // of ucycle_ns, and the carry of the MSEC counter is the tick. At 250
    // ns each event adds 1.025 counts: the first tick is in microcycle
    // 3997 (4096 / 1.025 = 3996.1).
    #[test]
    fn the_carry_of_the_msec_counter_is_the_tick() {
        let mut m = zero_machine();
        m.set_ucycle_ns(Increment::ns(250).unwrap());
        m.csl.one_ms_en = true;
        m.instructions = 7;
        for _ in 0..3996 {
            m.step().unwrap();
        }
        assert!(!m.one_ms && !m.log.tick);
        assert_eq!(m.now(), 3996 * 250);
        m.step().unwrap();
        assert!(m.one_ms && m.log.tick);
        assert_eq!((m.instructions, m.time.msec()), (7, 0));
        // DBM input 2 reads bits 24 to 33 of the counter.
        assert_eq!(m.time.dbm_count(), 0);
        m.step().unwrap();
        assert_eq!(m.time.dbm_count(), 0);
        for _ in 0..3 {
            m.step().unwrap();
        }
        assert_eq!((m.time.msec(), m.time.dbm_count()), (5, 4));
    }

    // The tick sets E1 at the end of the microcycle, after the copy E3 ← E1
    // and after CLR 1 MSEC: a tick in a SPEC/CLRCLK word stays pending
    // (archive/ucode-core/docs/pl-core.md, decision 36).
    #[test]
    fn a_tick_in_a_clrclk_word_stays_pending() {
        let mut m = zero_machine();
        let clrclk = Microword::from_bits(0).with(u::SPEC, 0o11);
        m.set_cram_word(0, clrclk);
        m.csl.one_ms_en = true;
        let (_, _, mm) = m.time.inc.msec_parts();
        m.time.set(0, 0, 4095, mm - 1).unwrap();
        m.step().unwrap();
        assert_eq!((m.one_ms, m.one_ms_sync), (true, false));
        // The next CLRCLK word copies E1 into E3 and clears E1.
        m.step().unwrap();
        assert_eq!((m.one_ms, m.one_ms_sync), (false, true));
        // Without 1 MSEC EN, E1 takes 0 at the tick.
        m.csl.one_ms_en = false;
        m.set_cram_word(0, Microword::from_bits(0));
        m.one_ms = true;
        m.time.set(0, 0, 4095, mm - 1).unwrap();
        m.step().unwrap();
        assert!(!m.one_ms);
    }

    // The wall clock: the time base takes the host time, not the
    // microcycles.
    #[test]
    fn the_wall_clock_takes_no_time_from_the_microcycles() {
        let mut m = zero_machine();
        m.wall_clock = true;
        for _ in 0..100 {
            m.step().unwrap();
        }
        assert_eq!((m.cycles, m.now()), (100, 0));
        // The first look at the host clock starts it: at most the few ns
        // since then.
        assert!(m.tick());
        assert!(m.now() < 1_000_000_000);
    }

    #[test]
    fn devices_run_before_the_instruction_count_increases() {
        // ks10-core-soft polls the devices before it counts the next
        // instruction (`Machine::step`). The devices run at the device time
        // of the boundary.
        use ks10_machine::unibus::Event;
        let mut m = zero_machine();
        m.instructions = 1000;
        m.time.set(1_000_000, 0, 0, 0).unwrap();
        m.io.events = vec![(1_000_000, Event::Dz), (1_000_001, Event::Dz)];
        m.instruction_boundary();
        assert_eq!(m.io.events, [(1_000_001, Event::Dz)]);
        assert_eq!(m.instructions, 1001);
    }

    #[test]
    fn a_clear_microinstruction_register_dispatches_to_the_diagnostic_address() {
        // EK-OKS10-TM-002 5.4.6: with the register clear, J is 0, no skip,
        // and the dispatch selects the diagnostic address. The word takes
        // 2 ticks (T = 0, 5.2.1). Outside the cleared word, DIAG ADR reads
        // 0 (archive/ucode-core/docs/pl-core.md, decision 37).
        let mut m = Machine::new(
            vec![Microword::from_bits(0); CRAM_WORDS],
            vec![0; DROM_WORDS],
            W40::ZERO,
        );
        m.upc = 0o7;
        m.cram_address_load(0o1234);
        m.cram_reset();
        m.step().unwrap();
        assert_eq!((m.upc, m.mir_clear, m.ticks), (0o1234, false, 2));
        // The next word comes from the control RAM at that address: the
        // zero word there selects DIAG ADR, which reads 0.
        m.cram_address_load(0o2345);
        m.step().unwrap();
        assert_eq!(m.upc, 0);
        // A whole control RAM leaves no diagnostic address either.
        let cram = m.cram().to_vec();
        m.load_cram(&cram);
        m.step().unwrap();
        assert_eq!(m.upc, 0);
    }

    #[test]
    fn the_model_knows_when_the_control_ram_has_the_its_microcode() {
        let mut m = Machine::its(W40::ZERO);
        assert!(m.its_microcode());
        let a = usize::from(crate::ucode::CRAM[5].0);
        let old = m.cram()[a];
        // A CRAM write that changes a word, then one that restores it.
        let first = crate::cram::segment_first(0);
        let piece = |mw: Microword| {
            (crate::cram::to_ram_entry(mw)
                .iter()
                .fold(0u128, |acc, w| (acc << 36) | u128::from(w.get()))
                >> (108 - first - 12)) as u16
                & 0o7777
        };
        m.cram_address_load(a as u16);
        m.cram_reset();
        m.cram_write(0, piece(old) ^ 1).unwrap();
        assert!(!m.its_microcode());
        assert!(m.processor_state().unwrap_err().contains("ITS microcode"));
        m.cram_write(0, piece(old)).unwrap();
        assert_eq!(m.cram()[a], old);
        assert!(m.its_microcode());
        // A word at an address that `ucode` does not use does not count.
        let unused = (0..CRAM_WORDS)
            .find(|a| crate::ucode::CRAM.iter().all(|w| usize::from(w.0) != *a))
            .unwrap();
        let mut other = m.cram().to_vec();
        other[unused] = Microword::from_bits(1);
        m.load_cram(&other);
        assert!(m.its_microcode());
        // A whole control RAM.
        let mut other = m.cram().to_vec();
        other[a] = Microword::from_bits(0);
        m.load_cram(&other);
        assert!(!m.its_microcode());
        let mut d = Machine::with_microcode(other, W40::ZERO);
        assert!(!d.its_microcode());
        d.load_cram(Machine::its(W40::ZERO).cram());
        assert!(d.its_microcode());
    }

    #[test]
    fn idle_time_runs_the_clock_and_the_devices_but_no_instruction() {
        // The CSL model gives time while the processor clock is stopped:
        // the devices run at their times as a boundary does, the 1 ms clock
        // ticks, and no instruction counts. At 40 ns the first tick is in
        // event 24 976 (4096 / 0.164 = 24 975.6).
        use ks10_machine::unibus::Event;
        let mut m = zero_machine();
        m.io.events = vec![(999_960, Event::Dz), (1_000_040, Event::Dz)];
        m.csl.one_ms_en = true;
        m.idle(24_975);
        assert!(!m.one_ms);
        m.idle(25);
        assert!(m.one_ms);
        assert_eq!(m.io.events, [(1_000_040, Event::Dz)]);
        assert_eq!((m.instructions, m.now(), m.idle), (0, 1_000_000, 25_000));
        assert_eq!(m.cycles, 0);
    }

    #[test]
    fn dp_func_loads_the_io_flags_from_their_dp_bits() {
        // `VMA_[] WITH FLAGS` (ks10): number field bit 13 DP FUNC, 14
        // LDVMA. The microcode puts IO CYCLE, WRU CYCLE and VECTOR CYCLE
        // in DP 10, 11 and 12 (ks10, number field bits 10 to 12).
        for (bit, want) in [
            (10, [true, false, false]),
            (11, [false, true, false]),
            (12, [false, false, true]),
        ] {
            let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
            cram[0] = Microword::from_bits(0)
                .with(u::MEM, 1)
                .with(u::NUM, num(&[13, 14]))
                .with(u::A, 1)
                .with(u::DISP, 0o70)
                .with(u::J, 1);
            let mut m = Machine::new(cram, vec![0; DROM_WORDS], W40::ZERO);
            m.alu.reg[1] = alu::d_input(W36::wrap(1 << (35 - bit) | 0o100));
            m.step().unwrap();
            let f = m.vma_flags;
            assert_eq!([f.io, f.wru, f.vector], want, "DP bit {bit}");
        }
    }

    // The codes of the page fail dispatch come from the dispatch table
    // of the microcode, an independent source (itspag, `PFD`: 1
    // interrupt, 10 read-only page, 11 the 1 ms timer, 12 nonexistent
    // page, 13 exec/user mismatch).
    #[test]
    fn the_page_fail_dispatch_gives_the_codes_of_the_microcode() {
        let mut m = Machine::new(
            vec![Microword::from_bits(0); CRAM_WORDS],
            vec![0; DROM_WORDS],
            W40::ZERO,
        );
        m.apr_enables = W36::wrap(1 << (35 - 23)); // PAGE EN
        m.vma = W36::wrap(0o001000); // page 1, not an AC
        m.vma_flags = VmaFlags::default();
        let entry = |valid, writeable, user| PageEntry {
            valid,
            writeable,
            user,
            page: 0,
        };
        let mut code = |e: PageEntry, user: bool, write_test: bool| {
            m.page_table[1] = e;
            m.vma_flags.user = user;
            m.cycle.write_test = write_test;
            m.pf_disp()
        };
        assert_eq!(code(entry(false, true, false), false, false), 0o12);
        assert_eq!(code(entry(true, true, true), false, false), 0o13);
        assert_eq!(code(entry(true, false, false), false, true), 0o10);
        assert_eq!(code(entry(true, true, false), false, true), 0o11);
        // An interrupt in a virtual read: INT OR ERR, code 1.
        m.memory_cycle = true;
        m.int_latched = true;
        m.cycle.write = false;
        assert_eq!(m.pf_disp(), 0o1);
    }

    // The 7-bit bytes of the dispatch table of the microcode (simple,
    // `LDB1`): P = 29, 22, 15, 8, 1 give 1, 2, 4, 5, 7. Other pointers
    // give 0.
    #[test]
    fn the_byte_dispatch_gives_the_codes_of_the_microcode() {
        let ptr = |p: u64, s: u64| W36::wrap(p << 30 | s << 24);
        for (p, want) in [(29, 1), (22, 2), (15, 4), (8, 5), (1, 7)] {
            assert_eq!(byte_disp(ptr(p, 7)), want, "P {p}");
        }
        for (p, s) in [(36, 7), (30, 7), (29, 6), (29, 8), (1, 0o47)] {
            assert_eq!(byte_disp(ptr(p, s)), 0, "P {p} S {s}");
        }
    }

    // DBM BYTES: SCAD 01-07 in each of the five 7-bit bytes, from bit 00
    // (M8621-0-DPM1 and DPM2 rev B, input 1). Bit 35 is DP 35, which the
    // callers add; `bytes` gives 0 there.
    #[test]
    fn bytes_repeats_scad_01_to_07() {
        // SCAD 00 1, SCAD 01-07 = 1000001, SCAD 08-09 = 11.
        let scad = 0b11_0000_0111;
        assert_eq!(bytes(scad), W36::wrap(0o406030_140602));
    }

    /// A machine with `words` at control RAM addresses 0, 1, ...; the
    /// dispatch ROM is all 0.
    fn machine_of(words: &[Microword], fill: W40) -> Machine {
        let mut cram = vec![Microword::from_bits(0); CRAM_WORDS];
        cram[..words.len()].copy_from_slice(words);
        Machine::new(cram, vec![0; DROM_WORDS], fill)
    }

    /// A word with no dispatch, no skip, J `j`, and the halves clocked.
    fn plain(j: u32) -> Microword {
        Microword::from_bits(0)
            .with(u::DISP, 0o70)
            .with(u::SKIP, 0o70)
            .with(u::CLKL, 1)
            .with(u::CLKR, 1)
            .with(u::J, j)
    }

    // The processor has no cache of the KS10 (archive/ucode-core/docs/pl-core.md, decision
    // 29): with CACHE EN and a valid page, each read goes to
    // main memory. A device write between two reads of the same word is
    // seen at the second read, and the RAM file at 1000 to 1777 takes no
    // cache data.
    #[test]
    fn a_read_with_cache_en_goes_to_main_memory() {
        // Word 0: MEM, READ CYCLE (# 03), LDVMA (# 14), WAIT (# 16); VMA
        // from register 1 (DEST/A: Y is A). Word 1: MEM, WAIT; the DBus
        // takes MB (DBUS/DBM, DBM/MEM), and D goes to register 4 (AD/D:
        // OR with the source DZ, DEST 1).
        let start = plain(1)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[3, 14, 16]))
            .with(u::A, 1);
        let done = plain(0)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[16]))
            .with(u::DBUS, 3)
            .with(u::DBM, 6)
            .with(u::AD, 0o37)
            .with(u::RSRC, 7)
            .with(u::DEST, 1)
            .with(u::B, 4);
        let mut m = machine_of(&[start, done], W40::ZERO);
        m.alu.reg[1] = alu::d_input(W36::wrap(0o100));
        m.apr_enables = W36::wrap(1 << (35 - 23)); // PAGE EN
        m.page_table[0] = PageEntry {
            valid: true,
            writeable: true,
            user: false,
            page: 0,
        };
        m.csl.cache_en = true;
        m.memory.set(0o100, W36::wrap(7));
        let before: Vec<W36> = m.ram_file[0o1000..].to_vec();
        for want in [7, 0o1234] {
            m.step().unwrap();
            m.step().unwrap();
            assert_eq!(m.mb, W36::wrap(want));
            assert_eq!(m.alu.reg[4], alu::d_input(W36::wrap(want)));
            assert_eq!(m.ram_file[0o1000..], before[..]);
            // A device write between the two reads.
            m.memory.set(0o100, W36::wrap(0o1234));
        }
    }

    // A word with an ADD of D and A (source DA) whose DBus takes DP
    // (DBUS 1): DP before the clock is Y with D = 0, the A register
    // (archive/ucode-core/docs/pl-core.md, decision 30). With A = 000003,,000000, D is A and
    // the sum D + A is 000006,,000000.
    #[test]
    fn a_d_source_with_dbus_dp_takes_y_with_d_zero() {
        let w = plain(1)
            .with(u::AD, 0o05)
            .with(u::RSRC, 5)
            .with(u::DEST, 1)
            .with(u::A, 1)
            .with(u::B, 2)
            .with(u::DBUS, 1);
        for fill in [W40::ZERO, W40::ONES] {
            let mut m = machine_of(&[w], fill);
            m.alu.reg[1] = alu::d_input(W36::wrap(0o000003_000000));
            m.step().unwrap();
            assert_eq!(m.log.dp, W36::wrap(0o000006_000000));
            assert_eq!(m.alu.reg[2], alu::d_input(W36::wrap(0o000006_000000)));
        }
    }

    // A word in which DP depends on D and the DBus takes SCAD of DP, and
    // which loads SC and FE (decision 30): ADD of D and A, DBUS/DBM,
    // DBM/BYTES, SCAD/A, SCADA/BYTE5, LOADSC, LOADFE. The DBus takes SCAD
    // of Y with D = 0; SC and FE take SCAD of the DP of the word, Y with
    // D equal to the DBus.
    #[test]
    fn sc_and_fe_take_scad_of_the_dp_of_a_word_that_depends_on_d() {
        let w = plain(1)
            .with(u::AD, 0o05)
            .with(u::RSRC, 5)
            .with(u::DEST, 1)
            .with(u::A, 1)
            .with(u::B, 2)
            .with(u::DBUS, 3)
            .with(u::DBM, 1)
            .with(u::SCAD, 7)
            .with(u::SCADA, 7)
            .with(u::LOADSC, 1)
            .with(u::LOADFE, 1);
        for fill in [W40::ZERO, W40::ONES] {
            let mut m = machine_of(&[w], fill);
            // A has DP 34 set. # 05 is 0 and SC is 0, so SCAD bits 00, 08
            // and 09 are 0.
            m.alu.reg[1] = alu::d_input(W36::wrap(0o2));
            m.sc = 0;
            m.step().unwrap();
            // Y with D = 0 is A. SCADA BYTE5 puts DP 28-34 in SCAD 01-07:
            // SCAD is 004. DBM BYTES repeats SCAD 01-07 in each 7-bit
            // byte, with DP 35 (0) in bit 35: the DBus has bits 06, 13, 20,
            // 27 and 34 set, 004020 100402.
            let dbus = 0o004020_100402;
            // DP of the word is D + A: 004020 100404. Its bits 28-34 are
            // 0000010, so SCAD is 010.
            assert_eq!(m.log.dp, W36::wrap(dbus + 2));
            assert_eq!(m.alu.reg[2], alu::d_input(W36::wrap(dbus + 2)));
            assert_eq!((m.sc, m.fe), (0o010, 0o010));
        }
    }

    // The word of the macro []_FE (ks10.47:1637: AD/D, DEST/AD*.5,
    // DBUS/DBM, DBM/DP, SCAD/A+B, SCADA/S#, S#/0, SCADB/FE, BYTE/BYTE5) in
    // the ITS microcode. DP is D, so DP and the DBus form a loop outside
    // byte 5. DP before the clock is Y with D = 0, which is 0 there
    // (decision 30): the DBus is FE 01-07 in bits 28-34 and 0 in the
    // other bits, and B takes half of it. The value of the step R1 model
    // was the same: the test checks that it did not change.
    #[test]
    fn the_byte_insertion_of_fe_leaves_the_other_bits_zero() {
        let at = crate::ucode::CRAM
            .iter()
            .filter(|(_, w)| {
                let w = Microword::from_bits(*w);
                [
                    (u::AD, 0o37),
                    (u::RSRC, 7),
                    (u::DEST, 7),
                    (u::DBUS, 3),
                    (u::DBM, 3),
                    (u::SPEC, 5),
                    (u::SCADA, 1),
                    (u::SCADB, 0),
                ]
                .iter()
                .all(|&(f, v)| w.get(f) == v)
            })
            .map(|(a, _)| *a)
            .collect::<Vec<_>>();
        assert_eq!(at, [0o121, 0o3320], "the words of []_FE");
        for a in at {
            let mut m = Machine::its(W40::ONES);
            let w = m.cram()[usize::from(a)];
            m.upc = a;
            m.fe = 0o123;
            m.step().unwrap();
            // SCAD 01-07 of FE 0123 are 0024; byte 5 puts them in bits
            // 28-34: the DBus is 50. B takes it shifted right with 0 in
            // bit 02 (BYTE5 is the shift style 5): 24 and 0 in bits 36-37.
            assert_eq!(m.alu.reg[w.get(u::B) as usize], W40::wrap(0o120), "{a:o}");
        }
    }

    // The lines of E603 are 0 at power on, for each fill (decision 30): a
    // DISP/MUL word at power on reads FLAG QR 37 as 0.
    #[test]
    fn e603_is_zero_at_power_on() {
        let w = plain(0o102).with(u::DISP, 0o62);
        for fill in [W40::ZERO, W40::ONES] {
            let mut m = machine_of(&[w], fill);
            assert_eq!(m.e603, Flags603::default());
            m.step().unwrap();
            assert_eq!(m.upc, 0o102);
        }
    }

    // The RAM file address of RAMADR 7 and the input of SPEC/FLAGS are the
    // bits of the number field that DBM input 7 gives, for each value of
    // DBM (archive/ucode-core/docs/pl-core.md, decision 31). Here DBM is 6, MB.
    #[test]
    fn ramadr_7_and_spec_flags_take_the_number_field() {
        // FMWRITE of the DBus (MB) with RAMADR 7: the address is # 08-17.
        let w = plain(1)
            .with(u::FMWRITE, 1)
            .with(u::RAMADR, 7)
            .with(u::DBUS, 3)
            .with(u::DBM, 6)
            .with(u::NUM, 0o000123);
        let mut m = machine_of(&[w], W40::ZERO);
        m.mb = W36::wrap(0o377777_777777);
        m.step().unwrap();
        assert_eq!(m.log.ram_write, Some(0o123));
        assert_eq!(m.ram_file[0o123], W36::wrap(0o377777_777777));
        // SPEC/FLAGS (group 40, code 6) with # 00: SET OV.
        let w = plain(1)
            .with(u::SPEC, 0o46)
            .with(u::DBM, 6)
            .with(u::NUM, num(&[0]));
        let mut m = machine_of(&[w], W40::ZERO);
        m.mb = W36::ZERO;
        m.step().unwrap();
        assert!(m.flags.ov);
    }

    // A VMA load takes USER and PCU as they are before the clock of the
    // word, also if SPEC/FLAGS of the same word loads them (decision 32).
    // SPEC/FLAGS with # 15 (LD FLAGS) loads USER from DP 05 and PCU from DP
    // 06. # 14 is LDVMA.
    #[test]
    fn a_vma_load_takes_user_and_pcu_before_the_clock() {
        // DP: bits 05 and 06, and the address 100.
        let dp = W36::wrap(3 << (35 - 6) | 0o100);
        // VMA USER from the USER flag: # 01 and # 02 are 0.
        let w = plain(1)
            .with(u::MEM, 1)
            .with(u::SPEC, 0o46)
            .with(u::NUM, num(&[14, 15]))
            .with(u::A, 1);
        let mut m = machine_of(&[w], W40::ZERO);
        m.alu.reg[1] = alu::d_input(dp);
        m.step().unwrap();
        assert!(m.flags.user && !m.vma_flags.user);
        // VMA USER from PCU: PREVIOUS EN (PXCT 1 with B09) and # 01.
        let w = w.with(u::NUM, num(&[1, 14, 15])).with(u::PXCT, 1);
        let mut m = machine_of(&[w], W40::ZERO);
        m.alu.reg[1] = alu::d_input(dp);
        m.pxct = Pxct { on: true, bits: 8 };
        m.step().unwrap();
        assert!(m.flags.pcu && m.vma_flags.previous && !m.vma_flags.user);
    }

    // SPEC/NICOND loads TRAP CYCLE from NICOND before the clock, the value
    // that the dispatch of the word uses (decision 32). The word also
    // loads the APR enables with TRAP EN (DP 22): SPEC 35 is NICOND and
    // APR EN. With the TRAP 1 flag, NICOND is 7 before the clock and 3
    // after it. The dispatch gives 7, so TRAP CYCLE is 0.
    #[test]
    fn nicond_loads_trap_cycle_from_before_the_clock() {
        let w = plain(0o100)
            .with(u::SPEC, 0o35)
            .with(u::DISP, 0o64)
            .with(u::A, 1);
        let mut m = machine_of(&[w], W40::ZERO);
        m.alu.reg[1] = alu::d_input(W36::wrap(1 << (35 - 22)));
        m.csl.trap_en = true;
        m.csl.run = true;
        m.flags.trap1 = true;
        m.trap_cycle = true;
        m.step().unwrap();
        assert!(m.apr_enables.bit(22), "the APR enables loaded");
        assert_eq!(m.upc, 0o107, "the dispatch on NICOND");
        assert!(!m.trap_cycle);
    }

    // A MULTI SHIFT word with FE SIGN 0 holds what a page fail holds
    // (decision 32): the 2901 unit, E603, SC, FE, the copy of the 1 ms
    // flag, PAGE WRITE EN and the write of the page table, INTERRUPT REQ
    // and the bus requests. The next address and the counts change.
    #[test]
    fn multi_shift_with_fe_sign_0_holds_the_data_path() {
        let w = plain(0o44)
            .with(u::MULTI_SHIFT, 1)
            .with(u::AD, 0o04)
            .with(u::DEST, 1)
            .with(u::A, 1)
            .with(u::B, 2)
            .with(u::LOADSC, 1);
        let mut m = machine_of(&[w], W40::ZERO);
        m.alu.reg[1] = alu::d_input(W36::wrap(5));
        m.fe = 0o0777;
        m.sc = 0o12;
        m.one_ms = true;
        m.page_write_en = true;
        m.vma = W36::wrap(0o1000);
        m.e603.carry_out = true;
        // APR flag 24 with its enable on level 1, and PI 0 (all levels on
        // and requested): the bus request and INTERRUPT REQ would set.
        m.apr_flags = 0o200;
        m.apr_enables = W36::wrap(1 << (35 - 24) | 0o1);
        let (alu, e603) = (m.alu.clone(), m.e603);
        m.step().unwrap();
        assert_eq!((m.alu.clone(), m.e603), (alu, e603));
        assert_eq!((m.sc, m.fe), (0o12, 0o0777));
        assert!(!m.one_ms_sync && m.page_write_en);
        assert_eq!(m.page_table[1], PageEntry::default());
        assert!(!m.log.page_write);
        assert_eq!((m.interrupt_req, m.bus_requests), (false, 0));
        assert_eq!((m.upc, m.cycles), (0o44, 1));
    }

    // Each entry of the page table is invalid at power on, for each fill
    // (archive/ucode-core/docs/pl-core.md, decision 33): a virtual read with PAGE EN of an
    // entry that nothing wrote page-fails in the word that completes it,
    // and the model does not stop.
    #[test]
    fn an_entry_that_nothing_wrote_page_fails() {
        // Word 0: MEM, READ CYCLE (# 03), LDVMA (# 14), WAIT (# 16); VMA
        // from register 1. Word 1: MEM, WAIT.
        let start = plain(1)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[3, 14, 16]))
            .with(u::A, 1);
        let done = plain(2).with(u::MEM, 1).with(u::NUM, num(&[16]));
        for fill in [W40::ZERO, W40::ONES] {
            let mut m = machine_of(&[start, done], fill);
            m.alu.reg[1] = alu::d_input(W36::wrap(0o1100));
            m.apr_enables = W36::wrap(1 << (35 - 23)); // PAGE EN
            m.flags = PcFlags::default();
            (m.nxm_err, m.bad_data_err) = (false, false);
            (m.interrupt_req, m.one_ms, m.one_ms_sync) = (false, false, false);
            (m.memory_cycle, m.cycle) = (false, Cycle::default());
            m.step().unwrap();
            m.step().unwrap();
            assert_eq!(m.upc, 0o7777, "fill {:o}: a page fail", fill.get());
            assert_eq!(m.stack[usize::from(m.sp)], 1, "fill {:o}", fill.get());
            assert!(!m.nxm_err);
            // itspag, `PFD`: 12 nonexistent page.
            assert_eq!(m.pf_disp(), 0o12, "fill {:o}", fill.get());
        }
    }

    // A page write with VMA SWEEP and VMA 18 0 writes the entry of VMA
    // 19-26 in both halves; with VMA 18 1 only in the right half. Without
    // VMA SWEEP, VMA 18 selects the half (archive/ucode-core/docs/pl-core.md, decision 33). The entry takes VALID, WRITEABLE, VMA USER and the
    // page, and not DP 22 (no CACHEABLE).
    #[test]
    fn a_page_write_with_vma_sweep_writes_both_halves() {
        let dp = W36::wrap(1 << (35 - 18) | 1 << (35 - 21) | 1 << (35 - 22) | 0o123);
        let e = PageEntry {
            valid: true,
            writeable: true,
            user: true,
            page: 0o123,
        };
        let written = |m: &Machine| -> Vec<usize> {
            (0..512)
                .filter(|&k| m.page_table[k] != PageEntry::default())
                .collect()
        };
        for (vma, sweep, want) in [
            (0o3000, true, vec![3, 0o403]),
            (0o3000, false, vec![3]),
            (0o403000, false, vec![0o403]),
            (0o403000, true, vec![0o403]),
        ] {
            let mut m = machine_of(&[], W40::ONES);
            m.vma = W36::wrap(vma);
            m.vma_sweep = sweep;
            m.vma_flags.user = true;
            m.write_page_table(dp);
            assert_eq!(written(&m), want, "VMA {vma:o}, sweep {sweep}");
            assert!(want.iter().all(|&k| m.page_table[k] == e));
            assert_eq!(m.page_table[want[0]].value(), 0o34123);
        }
    }

    // A memory cycle to a word at the size of main memory or above is a
    // nonexistent memory (NXM ERR, APR flag 27, a page fail with code 5);
    // the size is that of `set_memory_words` (the guest memory of the
    // system in the PL, MEM_WORDS of spec/regmap.toml).
    #[test]
    fn nxm_at_the_size_of_main_memory() {
        // Word 0: MEM, READ CYCLE (# 03), PHYSICAL (# 08), LDVMA (# 14),
        // WAIT (# 16); VMA from register 1. Word 1: MEM, WAIT.
        let start = plain(1)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[3, 8, 14, 16]))
            .with(u::A, 1);
        let done = plain(2).with(u::MEM, 1).with(u::NUM, num(&[16]));
        let words = 0o200000;
        for (address, nxm) in [(words - 1, false), (words, true), (MEMORY_WORDS - 1, true)] {
            let mut m = machine_of(&[start, done], W40::ZERO);
            m.memory.set(words - 1, W36::wrap(0o4711));
            m.set_memory_words(words);
            assert_eq!(m.memory.len(), words);
            m.alu.reg[1] = alu::d_input(W36::wrap(address as u64));
            m.step().unwrap();
            m.step().unwrap();
            assert_eq!(m.nxm_err, nxm, "{address:o}");
            assert_eq!(m.apr_flags & APR_NXM != 0, nxm, "{address:o}");
            assert_eq!(m.upc, if nxm { 0o7777 } else { 2 }, "{address:o}");
            if nxm {
                assert_eq!(m.pf_disp(), 0o5, "itspag, PFD: (5) NXM");
            } else {
                assert_eq!(m.mb, W36::wrap(0o4711));
            }
        }
    }

    // In a dispatch on the page fail (DISP 03, 23, 43, 63), the inputs
    // EU1, FE2, FL2 and FS2 are 0 (archive/ucode-core/docs/pl-core.md, decision 33). With a
    // dispatch ROM of 0, AREAD 08-11 is 0 and AREAD 04-07 is 0010 (data
    // path, "The next address").
    #[test]
    fn the_page_fail_dispatch_inputs_are_0() {
        for (disp, want) in [
            (0o03, 0o1040),
            (0o23, 0o1000),
            (0o43, 0o1040),
            (0o63, 0o1000),
        ] {
            let w = plain(0o1000).with(u::DISP, disp);
            for fill in [W40::ZERO, W40::ONES] {
                let mut m = machine_of(&[w], fill);
                m.step().unwrap();
                assert_eq!(m.upc, want, "DISP {disp:02o}, fill {:o}", fill.get());
            }
        }
    }

    // The master reset clears PAGE WRITE EN (archive/ucode-core/docs/pl-core.md, decision
    // 37): the first word after the reset does no page write that a word
    // before the reset asked for.
    #[test]
    fn the_master_reset_clears_page_write_en() {
        use ks10_machine::boot::Processor;
        let mut m = Machine::its(W40::ZERO);
        m.master_reset();
        assert!(m.csl.halt_loop);
        m.page_write_en = true;
        m.vma = W36::wrap(0o1000);
        m.log = CycleLog::default();
        m.master_reset();
        assert!(m.csl.halt_loop);
        assert!(!m.log.page_write, "a page write in the master reset");
        assert!(!m.page_write_en);
    }

    // CTRL.MASTER_RESET of the core (decision 37) alone: no microcycle
    // runs; the microcode address is 0, and RUN, CONTINUE, EXECUTE, 1
    // MSEC EN, CACHE EN, HALT LOOP, the APR flags, NXM ERR, BAD DATA ERR,
    // the bus state and PAGE WRITE EN are 0. TRAP EN and the page table
    // stay.
    #[test]
    fn ctrl_master_reset_clears_its_list() {
        let mut m = machine_of(&[], W40::ONES);
        m.csl.trap_en = true;
        m.page_table[5].valid = true;
        m.bus = Bus {
            io_latch: true,
            io_latch_skip: true,
            read_pending: true,
            reply: Some(W36::ONES),
        };
        // Each item of the list is set first, so that a clear that is
        // missing shows.
        let c = &mut m.csl;
        (c.run, c.cont, c.execute) = (true, true, true);
        (c.one_ms_en, c.cache_en, c.halt_loop) = (true, true, true);
        m.upc = 0o3777;
        m.apr_flags = 0o377;
        (m.nxm_err, m.bad_data_err, m.page_write_en) = (true, true, true);
        let cycles = m.cycles;
        m.ctrl_master_reset();
        let c = m.csl;
        assert_eq!(
            [
                c.run,
                c.cont,
                c.execute,
                c.one_ms_en,
                c.cache_en,
                c.halt_loop
            ],
            [false; 6]
        );
        assert_eq!((m.upc, m.apr_flags, m.cycles), (0, 0, cycles));
        assert!(!m.nxm_err && !m.bad_data_err && !m.page_write_en);
        assert_eq!(m.bus, Bus::default());
        assert!(c.trap_en && m.page_table[5].valid);
    }

    // RAMADR 1 is AC + ACN for each ACALU (decision 40).
    #[test]
    fn ramadr_1_is_ac_plus_acn() {
        for acalu in [0o62, 0o25, 0] {
            let w = plain(1)
                .with(u::FMWRITE, 1)
                .with(u::RAMADR, 1)
                .with(u::ACALU, acalu)
                .with(u::ACN, 3)
                .with(u::DBUS, 1)
                .with(u::A, 1);
            let mut m = machine_of(&[w], W40::ZERO);
            m.alu.reg[1] = alu::d_input(W36::wrap(0o4711));
            m.ac = 0o15;
            m.cur_block = 2;
            m.step().unwrap();
            assert_eq!(m.log.ram_write, Some(0o40), "ACALU {acalu:o}");
            assert_eq!(m.ram_file[0o40], W36::wrap(0o4711));
        }
    }

    // The I/O cycles of decision 34 (archive/ucode-core/docs/pl-core.md). The status register
    // of adapter 3 is UBASTA, 3,,763100 (ksdefs, UBASTA); 3,,000100 has no
    // device (docs/unknowns.md). Bits of the VMA flags in DP (ks10, "VMA
    // FLAGS"): 03 READ CYCLE, 05 WRITE CYCLE, 08 PHYSICAL, 10 VMA I/O, 11
    // WRU, 12 VECTOR. Number field bits: 13 the cycle and the flags from
    // DP, 14 LDVMA, 15 EXTENDED ADDRESS, 16 WAIT.
    const IO_STA: u64 = 0o3_763100;
    const IO_NONE: u64 = 0o3_000100;

    /// DP of a word that starts an I/O cycle: the flags `bits` and the
    /// bus address `address`.
    fn io_vma(bits: &[u32], address: u64) -> W36 {
        W36::wrap(bits.iter().fold(address, |a, b| a | 1 << (35 - b)))
    }

    /// A word that starts a cycle with the VMA and the flags of register 1
    /// (DEST/A: Y is A), then goes to `j`.
    fn io_start(j: u32) -> Microword {
        plain(j)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[13, 14, 15, 16]))
            .with(u::A, 1)
    }

    /// A word that completes a cycle with DP of register 3 (the data of a
    /// write), then goes to `j`.
    fn io_complete(j: u32) -> Microword {
        plain(j)
            .with(u::MEM, 1)
            .with(u::NUM, num(&[16]))
            .with(u::A, 3)
    }

    /// A model of `words` with register 1 as the VMA of a cycle and
    /// register 3 as the data.
    fn io_machine(words: &[Microword], vma: W36, data: u64) -> Machine {
        let mut m = machine_of(words, W40::ZERO);
        m.alu.reg[1] = alu::d_input(vma);
        m.alu.reg[3] = alu::d_input(W36::wrap(data));
        m
    }

    // An answered read sets I/O LATCH at the clock of the word that sends
    // the command; the copy for SKIP/-IO BUSY still has the latch from
    // before. A read with no answer leaves the latch at 0. The read waits
    // for the word that completes it, with or without an answer; that word
    // takes the answer into MB. The status register of adapter 3 reads back
    // PIH and PIL (spec/devices.toml, STA: R/W), here 1 and 3 from a write
    // before the read.
    #[test]
    fn a_read_sets_the_latch_at_the_command_word() {
        let words = [io_start(1), io_complete(2)];
        let mut m = io_machine(&words, io_vma(&[3, 8, 10], IO_STA), 0);
        assert!(bus::write(
            &mut m.io,
            &mut m.memory,
            IO_STA as u32,
            0o13,
            false,
            0
        ));
        m.step().unwrap();
        assert_eq!((m.bus.io_latch, m.bus.io_latch_skip), (true, false));
        let r = m.log.io_read.expect("the command of the read");
        assert_eq!((r.address, r.byte), (IO_STA as u32, false));
        assert!(r.answer.is_some_and(|a| a.sets_latch));
        assert!(m.bus.read_pending);
        m.step().unwrap();
        assert_eq!(m.mb.get() & 0o77, 0o13, "PIH and PIL in MB");
        assert_eq!(m.mb, r.answer.unwrap().word);
        assert_eq!((m.bus.io_latch, m.bus.io_latch_skip), (true, true));
        assert!(!m.bus.read_pending && m.bus.reply.is_none());

        let mut m = io_machine(&words, io_vma(&[3, 8, 10], IO_NONE), 0);
        m.step().unwrap();
        assert_eq!(m.log.io_read.map(|r| r.answer), Some(None));
        assert!(!m.bus.io_latch);
        assert!(m.bus.read_pending && m.bus.reply.is_none());
    }

    // SKIP/-IO BUSY reads the copy of I/O LATCH that CRA2 E98 took at the
    // end of the previous microcycle: the latch before that clock. Word 1
    // after the command still sees 0 and skips to 3; word 3 sees the
    // latch of the command word and goes to 4.
    #[test]
    fn skip_io_busy_reads_the_copy_of_the_latch() {
        let skip = |j| plain(j).with(u::SKIP, 0o65);
        let words = [io_start(1), skip(2), plain(0), skip(4), plain(0)];
        let mut m = io_machine(&words, io_vma(&[3, 8, 10], IO_STA), 0);
        m.step().unwrap();
        m.step().unwrap();
        assert_eq!(m.upc, 3);
        m.step().unwrap();
        assert_eq!(m.upc, 4);
    }

    // A write sets I/O LATCH at the clock of the word that sends the data,
    // if a controller takes it. A write to an address with no device
    // leaves it at 0.
    #[test]
    fn a_taken_write_sets_the_latch_at_the_data_word() {
        let words = [io_start(1), io_complete(2)];
        for (address, taken) in [(IO_STA, true), (IO_NONE, false)] {
            let mut m = io_machine(&words, io_vma(&[5, 8, 10], address), 0o13);
            m.step().unwrap();
            assert!(!m.bus.io_latch, "no latch at the start of a write");
            m.step().unwrap();
            let w = m.log.io_write.expect("the data of the write");
            assert_eq!(
                (w.address, w.data, w.taken),
                (address as u32, W36::wrap(0o13), taken)
            );
            assert_eq!(m.bus.io_latch, taken, "address {address:o}");
        }
    }

    // A WRU cycle answers without a data cycle (EK-OKS10-TM-002 5.3.7):
    // it does not set I/O LATCH. A vector cycle that no adapter answers
    // leaves it at 0 too. PI 0 has level 1 in progress (`pi_current`).
    #[test]
    fn wru_and_unanswered_vector_cycles_leave_the_latch() {
        for flag in [11, 12] {
            let words = [io_start(1), io_complete(2)];
            let mut m = io_machine(&words, io_vma(&[3, 8, flag], 0o1_000000), 0);
            m.step().unwrap();
            let r = m.log.io_read.expect("the command");
            assert!(!m.bus.io_latch, "DP bit {flag}");
            if flag == 11 {
                assert_eq!(r.cycle, ReadCycle::Wru { level: 1 });
                assert!(r.answer.is_some_and(|a| !a.sets_latch));
            } else {
                assert_eq!(r.answer, None);
            }
        }
    }

    // CLR IO BUSY has no effect (decision 34): a write, then a word with
    // or without CLR IO BUSY (SPEC 13), CLR IO LATCH (SPEC 12) and a plain
    // word give the same states.
    #[test]
    fn clr_io_busy_has_no_effect() {
        let mut runs = Vec::new();
        for spec in [0o13, 0] {
            let words = [
                io_start(1),
                io_complete(2),
                plain(3).with(u::SPEC, spec),
                plain(4).with(u::SPEC, 0o12),
                plain(5),
            ];
            let mut m = io_machine(&words, io_vma(&[5, 8, 10], IO_STA), 0o13);
            let mut states = Vec::new();
            for _ in 0..5 {
                m.step().unwrap();
                states.push(m.bus);
            }
            runs.push(states);
        }
        assert_eq!(runs[0], runs[1]);
        assert!(runs[0][2].io_latch, "the latch after CLR IO BUSY");
        assert!(!runs[0][4].io_latch && !runs[0][4].io_latch_skip);
    }
}
