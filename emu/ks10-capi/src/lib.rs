//! The C interface of the microcode-level model (`ks10-core-uop`), for the
//! co-simulation with the logic in `rtl/` (AGENTS.md, "Rules for the
//! emulator"). spec/capi.toml defines the functions, the status codes and
//! the record; `make gen` writes `tb/gen/ks10_capi.h` and [`capi`] from it.
//!
//! This crate is the second place of `unsafe` (AGENTS.md): a C caller
//! gives raw pointers. Each function checks a pointer for NULL, and no
//! panic crosses the interface: a panic gives `KS10_PANIC` and marks the
//! machine as not usable.

#![allow(unsafe_code)]

#[rustfmt::skip]
pub mod capi;

use std::ffi::{c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub use capi::*;
use ks10_core_uop::alu::W40;
use ks10_core_uop::cram::{CRAM_WORDS, Microword};
use ks10_core_uop::machine::{CycleLog, Machine, RAM_FILE_WORDS};
use ks10_core_uop::record::{self, Record};
use ks10_machine::boot::Processor;
use pdp10::{Half, W36};

/// A model behind the C interface (`ks10_uop`).
pub struct Ks10Uop {
    m: Machine,
    /// The reason of a stop of the model. The machine stays stopped.
    stop: Option<String>,
    /// A panic happened in a call.
    broken: bool,
    /// The memory keeps the log of the device writes: `ks10_uop_step`
    /// turns it on, `ks10_uop_next_record` turns it off.
    logging: bool,
    /// The device writes of the last `ks10_uop_step`: address and word.
    device: Vec<(u32, u64)>,
}

// Each function has the type of spec/capi.toml.
const _: UopNew = ks10_uop_new;
const _: UopNewCram = ks10_uop_new_cram;
const _: UopFree = ks10_uop_free;
const _: UopMasterReset = ks10_uop_master_reset;
const _: UopDeposit = ks10_uop_deposit;
const _: UopExamine = ks10_uop_examine;
const _: UopStart = ks10_uop_start;
const _: UopNextRecord = ks10_uop_next_record;
const _: UopStopText = ks10_uop_stop_text;
const _: UopStep = ks10_uop_step;
const _: UopTakeRecord = ks10_uop_take_record;
const _: UopDeviceWrites = ks10_uop_device_writes;
const _: UopSetRamFile = ks10_uop_set_ram_file;
const _: UopSetAlu = ks10_uop_set_alu;
const _: UopSetFlags = ks10_uop_set_flags;
const _: UopMillisecond = ks10_uop_millisecond;
const _: UopSetConsole = ks10_uop_set_console;

/// A bit of a field of `ks10_ucycle`.
fn bit(on: bool, n: u32) -> u64 {
    u64::from(on) << n
}

/// The record of the microcycle that `m` just ran (spec/capi.toml,
/// `ks10_ucycle`). `log` is the log of that microcycle.
fn ucycle(m: &Machine, log: &CycleLog, device_writes: usize) -> Ks10Ucycle {
    let f = m.vma_flags;
    let c = m.cycle;
    let b = &m.bus;
    let (data_at, data_io) = b.data_in.unwrap_or((0, false));
    let csl = &m.csl;
    let e = m.e603;
    let defined = |v: Option<bool>, n: u32| bit(v.is_some(), n + 8) | bit(v.unwrap_or(false), n);
    let (io, io_word) = match (log.io_read, log.io_write) {
        (Some(Some(a)), _) => (
            1 | bit(true, 1)
                | bit(a.io_data_cycle, 2)
                | u64::from(a.busy.min(255)) << 8
                | u64::from(a.data_at.unwrap_or(0).min(255)) << 16,
            a.word.get(),
        ),
        (Some(None), _) => (1, 0),
        (None, Some(busy)) => (bit(true, 3) | u64::from(busy.min(255)) << 8, 0),
        (None, None) => (0, 0),
    };
    Ks10Ucycle {
        cycles: m.cycles,
        ticks: m.ticks,
        instructions: m.instructions,
        upc: u64::from(m.upc),
        sp: u64::from(m.sp),
        stack: m.stack.map(u64::from),
        r: m.alu.reg.map(|w| w.get()),
        q: m.alu.q.get(),
        dp: log.dp.get(),
        sc: u64::from(m.sc),
        fe: u64::from(m.fe),
        ir: u64::from(m.ir) << 4 | u64::from(m.ac),
        xr: u64::from(m.xr) | bit(m.indirect, 4),
        blocks: u64::from(m.cur_block) | u64::from(m.prev_block) << 3,
        vma: m.vma.get(),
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
        mb: m.mb.get(),
        flags: record::flag_half(m.flags).get(),
        apr_enables: m.apr_enables.get(),
        apr_flags: u64::from(m.apr_flags),
        pi: m.pi.get(),
        bus: bit(b.io_latch, 0)
            | bit(b.io_latch_skip, 1)
            | u64::from(b.io_busy.min(255)) << 8
            | u64::from(data_at.min(255)) << 16
            | bit(data_io, 24)
            | bit(b.reply.is_some(), 25),
        writes: bit(log.ram_write.is_some(), 0)
            | bit(log.mem_write.is_some(), 1)
            | bit(log.page_write, 2)
            | bit(log.cache_write, 3),
        ram_address: log.ram_write.map_or(0, u64::from),
        mem_address: log.mem_write.map_or(0, u64::from),
        io,
        io_word,
        events: bit(log.int_10, 0) | bit(log.corrected, 1),
        bus_req: u64::from(m.io.requests()),
        device_writes: device_writes as u64,
        ram_word: log
            .ram_write
            .map_or(0, |a| m.ram_file[usize::from(a)].get()),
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
            | u64::from(m.bus_requests & 0o177) << 8
            | bit(m.page_write_en, 16)
            | bit(m.vma_sweep, 17)
            | bit(m.xr_prev, 18)
            | bit(m.pxct.on, 20)
            | u64::from(m.pxct.bits & 15) << 24,
        e603: bit(e.func_01, 0)
            | defined(e.carry_02, 1)
            | defined(e.carry_out, 2)
            | defined(e.fl_02, 3)
            | defined(e.qr_37, 4),
    }
}

impl From<Record> for Ks10Record {
    fn from(r: Record) -> Self {
        Ks10Record {
            count: r.count,
            cycles: r.cycles,
            pc: r.pc.get(),
            flags: r.flags.get(),
            ac: r.ac.map(W36::get),
            writes: r.writes,
            write_hash: r.write_hash,
        }
    }
}

/// Run `f` on the machine of `m`, without a panic across the interface.
///
/// # Safety
/// As for the functions of the interface.
unsafe fn with_mut(m: *mut Ks10Uop, f: impl FnOnce(&mut Ks10Uop) -> c_int) -> c_int {
    // SAFETY: `m` is NULL or a pointer from `ks10_uop_new` that the caller
    // has not freed and does not use in another thread at the same time.
    let Some(u) = (unsafe { m.as_mut() }) else {
        return KS10_NULL;
    };
    if u.broken {
        return KS10_PANIC;
    }
    match catch_unwind(AssertUnwindSafe(|| f(u))) {
        Ok(s) => s,
        Err(_) => {
            u.broken = true;
            KS10_PANIC
        }
    }
}

/// Take a stop that `master_reset` or `start_at` left for the next step.
fn pending_stop(u: &mut Ks10Uop) -> c_int {
    match u.m.pending_stop.take() {
        Some(s) => {
            u.stop = Some(s.to_string());
            KS10_STOP
        }
        None => KS10_OK,
    }
}

/// `ks10_uop_new` (spec/capi.toml).
#[unsafe(no_mangle)]
pub extern "C" fn ks10_uop_new(fill: u64) -> *mut Ks10Uop {
    catch_unwind(|| boxed(Machine::its(W40::wrap(fill)))).unwrap_or(std::ptr::null_mut())
}

/// A model behind the C interface, around `m`.
fn boxed(m: Machine) -> *mut Ks10Uop {
    Box::into_raw(Box::new(Ks10Uop {
        m,
        stop: None,
        broken: false,
        logging: false,
        device: Vec::new(),
    }))
}

/// The microwords of `ks10_uop_new_cram`: two values for each word, bits
/// 107 to 64 of the word in the first, bits 63 to 0 in the second
/// (spec/capi.toml). `None` if a first value has bits above bit 43.
fn cram_words(pairs: &[u64]) -> Option<Vec<Microword>> {
    pairs
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[hi, lo]| {
            (hi >> 44 == 0).then(|| Microword::from_bits(u128::from(hi) << 64 | u128::from(lo)))
        })
        .collect()
}

/// `ks10_uop_new_cram` (spec/capi.toml).
///
/// # Safety
/// `words` is NULL or points to `2 * count` values of the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_new_cram(
    fill: u64,
    words: *const u64,
    count: usize,
) -> *mut Ks10Uop {
    if words.is_null() || count != CRAM_WORDS {
        return std::ptr::null_mut();
    }
    // SAFETY: `words` is not NULL and points to 2 * count values (the
    // contract of this function); count is CRAM_WORDS, so the product does
    // not overflow.
    let pairs = unsafe { std::slice::from_raw_parts(words, 2 * count) };
    let Some(cram) = cram_words(pairs) else {
        return std::ptr::null_mut();
    };
    catch_unwind(|| {
        boxed(Machine::new(
            cram,
            ks10_core_uop::ucode::DROM.to_vec(),
            W40::wrap(fill),
        ))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// `ks10_uop_free` (spec/capi.toml).
///
/// # Safety
/// `m` is NULL or a pointer from `ks10_uop_new` that is not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_free(m: *mut Ks10Uop) {
    if !m.is_null() {
        // SAFETY: the contract of this function.
        drop(unsafe { Box::from_raw(m) });
    }
}

/// `ks10_uop_master_reset` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_master_reset(m: *mut Ks10Uop) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            u.m.master_reset();
            u.stop = None;
            pending_stop(u)
        })
    }
}

/// `ks10_uop_deposit` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_deposit(m: *mut Ks10Uop, address: u32, word: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| match W36::new(word) {
            Some(w) if u.m.memory.set(address as usize, w) => KS10_OK,
            _ => KS10_BAD_ARG,
        })
    }
}

/// `ks10_uop_examine` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_examine(
    m: *const Ks10Uop,
    address: u32,
    word: *mut u64,
) -> c_int {
    // SAFETY: as in `with_mut`, for reading.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return KS10_NULL;
    };
    if word.is_null() {
        return KS10_NULL;
    }
    if u.broken {
        return KS10_PANIC;
    }
    let Some(w) = u.m.memory.get(address as usize) else {
        return KS10_BAD_ARG;
    };
    // SAFETY: `word` is not NULL and points to a uint64_t of the caller.
    unsafe { word.write(w.get()) };
    KS10_OK
}

/// `ks10_uop_start` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_start(m: *mut Ks10Uop, address: u32) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if u.stop.is_some() {
                return KS10_STOP;
            }
            if address as usize >= u.m.memory.len() {
                return KS10_BAD_ARG;
            }
            u.m.start_at(address);
            pending_stop(u)
        })
    }
}

/// `ks10_uop_next_record` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_next_record(
    m: *mut Ks10Uop,
    max_cycles: u64,
    record: *mut Ks10Record,
) -> c_int {
    if record.is_null() {
        return KS10_NULL;
    }
    let run = |u: &mut Ks10Uop| {
        if u.stop.is_some() {
            return KS10_STOP;
        }
        if u.logging {
            u.m.memory.log_device_writes(false);
            u.logging = false;
        }
        for _ in 0..max_cycles {
            if let Err(s) = u.m.step() {
                u.stop = Some(s.to_string());
                return KS10_STOP;
            }
            if let Some(r) = u.m.record.take() {
                // SAFETY: `record` is not NULL and points to a ks10_record of
                // the caller (the contract of this function).
                unsafe { record.write(r.into()) };
                return KS10_OK;
            }
        }
        KS10_LIMIT
    };
    // SAFETY: the contract of this function.
    unsafe { with_mut(m, run) }
}

/// `ks10_uop_step` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_step(m: *mut Ks10Uop, ucycle: *mut Ks10Ucycle) -> c_int {
    if ucycle.is_null() {
        return KS10_NULL;
    }
    let run = |u: &mut Ks10Uop| {
        if u.stop.is_some() {
            return KS10_STOP;
        }
        if !u.logging {
            u.m.memory.log_device_writes(true);
            u.logging = true;
        }
        u.m.log = CycleLog::default();
        let r = u.m.step();
        u.device.clear();
        for a in u.m.memory.take_device_log() {
            let w = u.m.memory.get(a as usize).map_or(0, W36::get);
            u.device.push((a, w));
        }
        if let Err(s) = r {
            u.stop = Some(s.to_string());
            return KS10_STOP;
        }
        let log = u.m.log;
        // SAFETY: `ucycle` is not NULL and points to a ks10_ucycle of the
        // caller (the contract of this function).
        unsafe { ucycle.write(self::ucycle(&u.m, &log, u.device.len())) };
        KS10_OK
    };
    // SAFETY: the contract of this function.
    unsafe { with_mut(m, run) }
}

/// `ks10_uop_take_record` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_take_record(m: *mut Ks10Uop, record: *mut Ks10Record) -> c_int {
    if record.is_null() {
        return KS10_NULL;
    }
    let take = |u: &mut Ks10Uop| match u.m.record.take() {
        Some(r) => {
            // SAFETY: `record` is not NULL and points to a ks10_record of the
            // caller (the contract of this function).
            unsafe { record.write(r.into()) };
            KS10_OK
        }
        None => KS10_NONE,
    };
    // SAFETY: the contract of this function.
    unsafe { with_mut(m, take) }
}

/// `ks10_uop_device_writes` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; `addresses` and
/// `words` point to `size` values of the caller, or are NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_device_writes(
    m: *const Ks10Uop,
    addresses: *mut u64,
    words: *mut u64,
    size: usize,
) -> usize {
    // SAFETY: as in `with_mut`, for reading.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return 0;
    };
    if !addresses.is_null() && !words.is_null() {
        for (k, &(a, w)) in u.device.iter().take(size).enumerate() {
            // SAFETY: k < size, and each pointer points to `size` values.
            unsafe {
                addresses.add(k).write(u64::from(a));
                words.add(k).write(w);
            }
        }
    }
    u.device.len()
}

/// `ks10_uop_set_ram_file` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_ram_file(m: *mut Ks10Uop, address: u32, word: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| match W36::new(word) {
            Some(w) if (address as usize) < RAM_FILE_WORDS => {
                u.m.ram_file[address as usize] = w;
                KS10_OK
            }
            _ => KS10_BAD_ARG,
        })
    }
}

/// `ks10_uop_set_alu` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_alu(m: *mut Ks10Uop, index: u32, value: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| match W40::new(value) {
            Some(v) if index < 16 => {
                u.m.alu.reg[index as usize] = v;
                KS10_OK
            }
            Some(v) if index == 16 => {
                u.m.alu.q = v;
                KS10_OK
            }
            _ => KS10_BAD_ARG,
        })
    }
}

/// The 11 bits of the program flags in the left half of a PC word
/// (`record::flag_half`).
const FLAG_BITS: u64 = 0o774740;

/// `ks10_uop_set_flags` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_flags(m: *mut Ks10Uop, flags: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if flags & !FLAG_BITS != 0 {
                return KS10_BAD_ARG;
            }
            u.m.flags = record::flags_of_half(Half::wrap(flags));
            KS10_OK
        })
    }
}

/// `ks10_uop_millisecond` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_millisecond(m: *mut Ks10Uop) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            u.m.millisecond();
            KS10_OK
        })
    }
}

/// `ks10_uop_set_console` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_console(m: *mut Ks10Uop, bits: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if bits & !0o177 != 0 {
                return KS10_BAD_ARG;
            }
            let on = |n: u32| bits >> n & 1 != 0;
            let c = &mut u.m.csl;
            (c.run, c.cont, c.execute, c.trap_en) = (on(0), on(1), on(2), on(3));
            (c.one_ms_en, c.cache_en, c.io_data_cycle) = (on(4), on(5), on(6));
            KS10_OK
        })
    }
}

/// `ks10_uop_stop_text` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_stop_text(
    m: *const Ks10Uop,
    text: *mut c_char,
    size: usize,
) -> usize {
    // SAFETY: as in `with_mut`, for reading.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return 0;
    };
    let Some(s) = &u.stop else {
        return 0;
    };
    if !text.is_null() && size > 0 {
        let n = s.len().min(size - 1);
        // SAFETY: `text` points to `size` bytes of the caller, and n + 1 <=
        // size.
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr().cast::<c_char>(), text, n);
            text.add(n).write(0);
        }
    }
    s.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    // NULL handles and NULL output pointers give KS10_NULL, and a bad
    // address or a word of more than 36 bits gives KS10_BAD_ARG.
    #[test]
    fn null_and_bad_arguments() {
        let null = std::ptr::null_mut();
        assert_eq!(unsafe { ks10_uop_master_reset(null) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_deposit(null, 0, 0) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_examine(null, 0, &mut 0) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_start(null, 0) }, KS10_NULL);
        assert_eq!(
            unsafe { ks10_uop_stop_text(null, std::ptr::null_mut(), 0) },
            0
        );
        let mut r = Ks10Record::default();
        assert_eq!(unsafe { ks10_uop_next_record(null, 1, &mut r) }, KS10_NULL);
        let m = ks10_uop_new(0);
        assert!(!m.is_null());
        assert_eq!(
            unsafe { ks10_uop_next_record(m, 1, std::ptr::null_mut()) },
            KS10_NULL
        );
        assert_eq!(
            unsafe { ks10_uop_examine(m, 0, std::ptr::null_mut()) },
            KS10_NULL
        );
        let words = ks10_machine::MEMORY_WORDS as u32;
        assert_eq!(unsafe { ks10_uop_deposit(m, words, 0) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_deposit(m, 0, 1 << 36) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_examine(m, words, &mut 0) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_start(m, words) }, KS10_BAD_ARG);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
        // SAFETY: NULL is allowed.
        unsafe { ks10_uop_free(null) };
    }

    // A panic inside a call gives KS10_PANIC, and the machine stays not
    // usable.
    #[test]
    fn a_panic_does_not_cross() {
        let m = ks10_uop_new(0);
        assert_eq!(unsafe { with_mut(m, |_| panic!("test")) }, KS10_PANIC);
        assert_eq!(unsafe { ks10_uop_master_reset(m) }, KS10_PANIC);
        assert_eq!(unsafe { ks10_uop_examine(m, 0, &mut 0) }, KS10_PANIC);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    /// A program at 1000 for the records of the microcycles. The
    /// instructions are those of the I/O test of the model
    /// (ks10-core-uop/tests/console.rs) and of ITS (ksdefs, `80INT`).
    fn ucycle_program() -> Vec<(u32, u64)> {
        let sta = u64::from(ks10_machine::devregs::uba::STA);
        let i = |op: u64, ac: u64, e: u64| op << 27 | ac << 23 | e;
        vec![
            (0o1000, i(0o201, 1, 0o13)),          // MOVEI 1,13
            (0o1001, i(0o714, 1, sta)),           // IOWRI 1,UBASTA (adapter 3)
            (0o1002, i(0o710, 2, sta)),           // IORDI 2,UBASTA
            (0o1003, i(0o201, 3, 0o400 | 0o101)), // MOVEI 3,400+"A"
            (0o1004, i(0o202, 3, 0o33)),          // MOVEM 3,33: CTY output
            (0o1005, i(0o700, 4, 0o12000)),       // WRAPR 12000: 80INT
            (0o1006, i(0o701, 3, 0o1100)),        // WRUBR 1100: a sweep
            (0o1007, i(0o254, 0, 0o1007)),        // JRST .
            (0o1100, 0),
        ]
    }

    // The microcycle records of the program. The expected values:
    // - Each step is one microcycle, and an instruction record comes at
    //   the microcycle that the record names (`cycles`), except the
    //   record of the console JRST, which ks10_uop_start runs.
    // - The I/O write and read of UBASTA: the adapter takes the word, and
    //   the read gives PIH and PIL back (spec/devices.toml, `STA`), with
    //   the times of `ks10_machine::bus`.
    // - MOVEM writes 501 at 33 by the processor.
    // - A memory cycle writes the cache directory, and WRUBR ends with a
    //   sweep, which writes the page table (EK-OKS10-TM-002 5.6.3; inout,
    //   `WRUBR`, `SWEEP`).
    // - After 80INT the 8080 takes the character, clears word 33 with a
    //   device write and interrupts the KS10 (INT 10) (ksdefs, "8080
    //   communication area"; cmds.m80, the CTY output).
    #[test]
    fn microcycle_records() {
        use ks10_machine::bus::UBA_BUSY_CYCLES as BUSY;
        let m = ks10_uop_new(0);
        assert_eq!(unsafe { ks10_uop_master_reset(m) }, KS10_OK);
        for (a, w) in ucycle_program() {
            assert_eq!(unsafe { ks10_uop_deposit(m, a, w) }, KS10_OK);
        }
        assert_eq!(unsafe { ks10_uop_start(m, 0o1000) }, KS10_OK);
        let mut u = Ks10Ucycle::default();
        let mut r = Ks10Record::default();
        let (mut io_write, mut io_read, mut mem_write, mut cty) = (false, false, false, false);
        let mut records = 0;
        let mut last = None;
        // The I/O flag of VMA, a word that waits for its data cycle, and
        // the RAM file write of AC 1 by MOVEI 1,13.
        let (mut vma_io, mut waits, mut ac1) = (false, false, false);
        let (mut page, mut cache) = (false, false);
        for _ in 0..200_000 {
            assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
            if let Some(c) = last {
                assert_eq!(u.cycles, c + 1, "one microcycle for each step");
            }
            last = Some(u.cycles);
            match unsafe { ks10_uop_take_record(m, &mut r) } {
                KS10_OK => {
                    records += 1;
                    // ks10_uop_start runs the console JRST; each later
                    // record comes in the step that ends its instruction.
                    if records == 1 {
                        assert!(r.cycles < u.cycles);
                    } else {
                        assert_eq!(r.cycles, u.cycles);
                    }
                    assert_eq!(r.count, u.instructions);
                    assert_eq!(unsafe { ks10_uop_take_record(m, &mut r) }, KS10_NONE);
                }
                s => assert_eq!(s, KS10_NONE),
            }
            if u.io & 8 != 0 {
                assert_eq!(u.io, 8 | u64::from(BUSY) << 8, "the I/O write");
                io_write = true;
            }
            vma_io |= u.vma_flags & 1 << 4 != 0;
            page |= u.writes & 4 != 0;
            cache |= u.writes & 8 != 0;
            waits |= io_read && u.bus & 1 << 25 != 0 && (u.bus >> 16) & 0xff > 0;
            if u.writes & 1 != 0 && u.ram_address == (u.blocks & 7) * 16 + 1 && u.dp == 0o13 {
                ac1 = true;
            }
            if u.io & 1 != 0 {
                let want = 1 | 2 | 4 | u64::from(BUSY) << 8 | u64::from(BUSY + 1) << 16;
                assert_eq!(u.io, want, "the answer of the adapter");
                assert_eq!(u.io_word, 0o13);
                io_read = true;
            }
            if u.writes & 2 != 0 {
                assert_eq!((u.mem_address, u.dp), (0o33, 0o501));
                mem_write = true;
            }
            let n =
                unsafe { ks10_uop_device_writes(m, std::ptr::null_mut(), std::ptr::null_mut(), 0) };
            assert_eq!(n as u64, u.device_writes);
            if n > 0 {
                let (mut a, mut w) = ([9u64; 4], [9u64; 4]);
                let n = unsafe { ks10_uop_device_writes(m, a.as_mut_ptr(), w.as_mut_ptr(), 4) };
                assert_eq!((n, a[0], w[0]), (1, 0o33, 0), "the 8080 clears word 33");
                assert_eq!(u.events & 1, 1, "INT 10");
                cty = true;
                if page {
                    break;
                }
            } else if cty && page {
                break;
            }
            assert_eq!(u.events, 0);
        }
        assert!(io_write && io_read && mem_write && cty);
        assert!(vma_io && waits && ac1 && page && cache);
        // The next microcycle has no device write.
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(u.device_writes, 0);
        assert_eq!(
            unsafe { ks10_uop_device_writes(m, std::ptr::null_mut(), std::ptr::null_mut(), 0) },
            0
        );
        // In the loop: JRST with AC 0 in IR.
        assert_eq!(u.ir, 0o254 << 4);
        // The console JRST and the six instructions before the loop, then
        // passes of JRST .
        assert!(records > 7);
        assert_eq!(unsafe { ks10_uop_step(m, std::ptr::null_mut()) }, KS10_NULL);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The functions that set state between microcycles check their
    // arguments: the RAM file has 1024 words of 36 bits, the 2901 unit 16
    // registers and Q of 40 bits, the flags 11 bits of the left half of a
    // PC word, the console register 7 fields.
    #[test]
    fn set_functions_check_their_arguments() {
        let null = std::ptr::null_mut();
        assert_eq!(unsafe { ks10_uop_set_ram_file(null, 0, 0) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_set_alu(null, 0, 0) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_set_flags(null, 0) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_millisecond(null) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_set_console(null, 0) }, KS10_NULL);
        let m = ks10_uop_new(0);
        assert_eq!(unsafe { ks10_uop_set_ram_file(m, 0o1777, 1) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_ram_file(m, 0o2000, 1) }, KS10_BAD_ARG);
        assert_eq!(
            unsafe { ks10_uop_set_ram_file(m, 0, 1 << 36) },
            KS10_BAD_ARG
        );
        assert_eq!(unsafe { ks10_uop_set_alu(m, 16, (1 << 40) - 1) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_alu(m, 17, 0) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_set_alu(m, 0, 1 << 40) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_set_flags(m, 0o774740) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_flags(m, 0o000020) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_set_console(m, 0o177) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_console(m, 0o200) }, KS10_BAD_ARG);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    /// Step until `done`, at most `limit` microcycles.
    fn step_until(m: *mut Ks10Uop, limit: u32, done: impl Fn(&Ks10Ucycle) -> bool) -> Ks10Ucycle {
        let mut u = Ks10Ucycle::default();
        for _ in 0..limit {
            assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
            if done(&u) {
                return u;
            }
        }
        panic!("no end after {limit} microcycles, upc {:o}", u.upc);
    }

    // The console command SI of a single instruction, from the functions
    // of the C interface alone: power-up to the halt loop, then the AC, the
    // instruction MOVEM 1,2000 at 1000, PC 1000 in the 2901 register A/PC
    // (ks10, `A/PC`), a tick of the 1 ms timer, the flags, and CONTINUE
    // without RUN (cmds.m80, SICMD). The expected values: the microcode
    // halts at HALTLP after one instruction with the halt code 2 in
    // location 0 and the PC 1001 in location 1 (inout, HALTED), and MOVEM
    // stores AC 1 at 2000. The flags are those of the left half of a PC
    // word (PRM 2.9): Trap 1 is bit 10.
    #[test]
    fn a_single_instruction_from_the_console_functions() {
        let haltlp = u64::from(ks10_core_uop::ucode::tag("HALTLP").expect("HALTLP"));
        let pc = ks10_core_uop::ucode::symbol("A", "PC").expect("A/PC") as u32;
        let halted = |u: &Ks10Ucycle| u.upc == haltlp && u.csl & 1 << 7 != 0;
        let m = ks10_uop_new(0);
        let u = step_until(m, 100_000, halted);
        // E603 CARRY 02 and CARRY OUT are defined after a word.
        assert_eq!(u.e603 & 0o3000, 0o3000);
        assert_eq!(
            unsafe { ks10_uop_set_ram_file(m, 1, 0o123456_654321) },
            KS10_OK
        );
        assert_eq!(
            unsafe { ks10_uop_deposit(m, 0o1000, 0o202040_002000) },
            KS10_OK
        );
        let d_1000 = ks10_core_uop::alu::d_input(W36::wrap(0o1000)).get();
        assert_eq!(unsafe { ks10_uop_set_alu(m, pc, d_1000) }, KS10_OK);
        // 1 MSEC EN, then a tick: the 1 ms flag and, after a microcycle,
        // its copy are 1.
        assert_eq!(unsafe { ks10_uop_set_console(m, 1 << 4) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_millisecond(m) }, KS10_OK);
        let u = step_until(m, 1, |_| true);
        assert_eq!((u.latches & 6, u.csl & 0o177), (6, 1 << 4));
        assert!(halted(&u), "CONTINUE is 0: the halt loop");
        assert_eq!(unsafe { ks10_uop_set_flags(m, 1 << (17 - 10)) }, KS10_OK);
        let u = step_until(m, 1, |_| true);
        assert_eq!(u.flags, 1 << (17 - 10));
        assert_eq!(unsafe { ks10_uop_set_console(m, 1 << 1) }, KS10_OK);
        step_until(m, 50, |u| u.csl & 1 << 7 == 0);
        step_until(m, 20_000, halted);
        let word = |a: u32| {
            let mut w = 0;
            assert_eq!(unsafe { ks10_uop_examine(m, a, &mut w) }, KS10_OK);
            w
        };
        assert_eq!(word(0), 2);
        assert_eq!(word(1) & 0o777777, 0o1001);
        assert_eq!(word(0o2000), 0o123456_654321);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    /// The words of `ks10_uop_new_cram` for a control RAM of
    /// `(address, 108-bit word)` pairs, the other words 0.
    fn cram_pairs(words: &[(usize, u128)]) -> Vec<u64> {
        let mut v = vec![0u64; 2 * CRAM_WORDS];
        for &(a, w) in words {
            v[2 * a] = (w >> 64) as u64;
            v[2 * a + 1] = w as u64;
        }
        v
    }

    // ks10_uop_new_cram checks its arguments: a NULL array, a count other
    // than 2048 and a first value with bits above bit 43 give NULL.
    #[test]
    fn new_cram_checks_its_arguments() {
        let v = cram_pairs(&[]);
        assert!(unsafe { ks10_uop_new_cram(0, std::ptr::null(), CRAM_WORDS) }.is_null());
        assert!(unsafe { ks10_uop_new_cram(0, v.as_ptr(), CRAM_WORDS - 1) }.is_null());
        assert!(unsafe { ks10_uop_new_cram(0, v.as_ptr(), CRAM_WORDS + 1) }.is_null());
        let mut bad = v.clone();
        bad[2 * 0o1234] = 1 << 44;
        assert!(unsafe { ks10_uop_new_cram(0, bad.as_ptr(), CRAM_WORDS) }.is_null());
        bad[2 * 0o1234] = (1 << 44) - 1;
        let m = unsafe { ks10_uop_new_cram(0, bad.as_ptr(), CRAM_WORDS) };
        assert!(!m.is_null(), "bits 107 to 64 of a word are allowed");
        // SAFETY: from ks10_uop_new_cram, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // A hand-made control RAM. The bits of the fields are those of the
    // ITS microcode source (ks10, "MICROCODE FIELDS"), with bit 0 of MICRO
    // in bit 107: J <0:11>, DISP <57:62>, SKIP <63:68>, T <70:71>. DISP and
    // SKIP 70 (octal) enable no group, so the next address is J. The
    // expected values: word 0 goes to 1234 with T 0 (2 ticks), word 1234
    // to 3001 with T 3 (5 ticks); upc 3001 reads word 3001 & 3777 = 3001,
    // which goes to 5. Bit 81 of MICRO (bit 26 of the number) is a bit
    // that the RAM file does not carry: it has no effect.
    #[test]
    fn new_cram_runs_the_given_words() {
        let at = |first: u32, last: u32, v: u128| {
            v << (107 - last) & ((1u128 << (last - first + 1)) - 1) << (107 - last)
        };
        let word =
            |j: u128, t: u128| at(0, 11, j) | at(57, 62, 0o70) | at(63, 68, 0o70) | at(70, 71, t);
        let v = cram_pairs(&[
            (0, word(0o1234, 0) | 1 << 26),
            (0o1234, word(0o7001, 3)),
            (0o3001, word(5, 1)),
        ]);
        let m = unsafe { ks10_uop_new_cram(0, v.as_ptr(), CRAM_WORDS) };
        assert!(!m.is_null());
        let mut u = Ks10Ucycle::default();
        let mut path = Vec::new();
        for _ in 0..3 {
            assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
            path.push((u.upc, u.ticks));
        }
        assert_eq!(path, [(0o1234, 2), (0o7001, 7), (0o5, 10)]);
        // SAFETY: from ks10_uop_new_cram, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The ITS microcode through ks10_uop_new_cram gives the same
    // microcycles as ks10_uop_new, which builds its control RAM in the
    // model (`Machine::its`): the power-up sequence to the halt loop, with
    // both fills of the tests.
    #[test]
    fn new_cram_with_the_its_words_equals_new() {
        let words: Vec<(usize, u128)> = ks10_core_uop::ucode::CRAM
            .iter()
            .map(|&(a, w)| (usize::from(a), w))
            .collect();
        let v = cram_pairs(&words);
        for fill in [0, 0xa5a5a5a5a5] {
            let a = ks10_uop_new(fill);
            let b = unsafe { ks10_uop_new_cram(fill, v.as_ptr(), CRAM_WORDS) };
            let (mut ua, mut ub) = (Ks10Ucycle::default(), Ks10Ucycle::default());
            let mut halted = false;
            for _ in 0..2000 {
                assert_eq!(unsafe { ks10_uop_step(a, &mut ua) }, KS10_OK);
                assert_eq!(unsafe { ks10_uop_step(b, &mut ub) }, KS10_OK);
                assert_eq!(ua, ub, "microcycle {}", ua.cycles);
                halted |= ua.csl & 1 << 7 != 0;
            }
            assert!(halted, "power-up reaches the halt loop");
            // SAFETY: from ks10_uop_new and ks10_uop_new_cram, freed once.
            unsafe {
                ks10_uop_free(a);
                ks10_uop_free(b);
            }
        }
    }

    // The stop text is cut to the buffer and ends with 0.
    #[test]
    fn stop_text() {
        let m = ks10_uop_new(0);
        // SAFETY: from ks10_uop_new.
        unsafe { (*m).stop = Some("abcdef".into()) };
        let mut buf: [c_char; 4] = [0x7f; 4];
        assert_eq!(
            unsafe { ks10_uop_stop_text(m, buf.as_mut_ptr(), buf.len()) },
            6
        );
        assert_eq!(buf.map(|c| u8::from_ne_bytes(c.to_ne_bytes())), *b"abc\0");
        let mut r = Ks10Record::default();
        assert_eq!(unsafe { ks10_uop_next_record(m, 10, &mut r) }, KS10_STOP);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }
}
