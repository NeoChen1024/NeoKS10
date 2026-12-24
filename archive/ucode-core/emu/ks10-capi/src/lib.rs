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

use std::ffi::{CStr, OsStr, c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub use capi::*;
use ks10_core_uop::alu::W40;
use ks10_core_uop::cram::{CRAM_WORDS, Microword};
use ks10_core_uop::machine::{Machine, PageEntry};
use ks10_core_uop::record::Record;
use ks10_core_uop::ucycle::{Stepper, UCycle};
use ks10_machine::boot::Processor;
use pdp10::{Half, W36};

/// A model behind the C interface (`ks10_uop`): the stepper of the model
/// (`ks10_core_uop::ucycle::Stepper`), which keeps the reason of a stop and
/// the device writes of the last microcycle.
pub struct Ks10Uop {
    s: Stepper,
    /// A panic happened in a call.
    broken: bool,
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
const _: UopSetUcycleNs = ks10_uop_set_ucycle_ns;
const _: UopSetTime = ks10_uop_set_time;
const _: UopSetConsole = ks10_uop_set_console;
const _: UopCtrlMasterReset = ks10_uop_ctrl_master_reset;
const _: UopSetMemoryWords = ks10_uop_set_memory_words;
const _: UopPageTable = ks10_uop_page_table;
const _: UopSetPageTable = ks10_uop_set_page_table;
const _: UopDeviceDeadline = ks10_uop_device_deadline;
const _: UopBusRequests = ks10_uop_bus_requests;
const _: UopCtyOutput = ks10_uop_cty_output;
const _: UopScriptAnswer = ks10_uop_script_answer;
const _: UopScriptTick = ks10_uop_script_tick;
const _: UopAttachDisk = ks10_uop_attach_disk;
const _: UopBootDiskLoad = ks10_uop_boot_disk_load;
const _: UopSetConsoleData = ks10_uop_set_console_data;

impl From<&UCycle> for Ks10Ucycle {
    /// The record of the C interface: each field of the record of the model.
    fn from(u: &UCycle) -> Self {
        Ks10Ucycle {
            cycles: u.cycles,
            ticks: u.ticks,
            instructions: u.instructions,
            upc: u.upc.into(),
            sp: u.sp.into(),
            stack: u.stack.map(u64::from),
            r: u.r.map(W40::get),
            q: u.q.get(),
            dp: u.dp.get(),
            sc: u.sc.into(),
            fe: u.fe.into(),
            ir: u.ir.into(),
            xr: u.xr.into(),
            blocks: u.blocks.into(),
            vma: u.vma.get(),
            vma_flags: u.vma_flags.into(),
            cycle: u.cycle.into(),
            mb: u.mb.get(),
            flags: u.flags.into(),
            apr_enables: u.apr_enables.get(),
            apr_flags: u.apr_flags.into(),
            pi: u.pi.get(),
            bus: u.bus.into(),
            writes: u.writes.into(),
            ram_address: u.ram_address.into(),
            mem_address: u.mem_address.into(),
            io: u.io.into(),
            io_address: u.io_address.into(),
            io_word: u.io_word.get(),
            io_write_address: u.io_write_address.into(),
            io_data: u.io_data.get(),
            events: u.events.into(),
            bus_req: u.bus_req.into(),
            io_bus_req: u.io_bus_req.into(),
            io_deadline: u.io_deadline,
            device_writes: u.device_writes,
            ram_word: u.ram_word.get(),
            csl: u.csl.into(),
            latches: u.latches.into(),
            e603: u.e603.into(),
            time_ns: u.time_ns,
            time_rem: u.time_rem,
            msec: u.msec,
            msec_rem: u.msec_rem,
            tick: u.tick,
        }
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

/// Run `f` on the machine of `m` for reading, without a panic across the
/// interface. A panic gives `KS10_PANIC`; the caller frees the machine.
///
/// # Safety
/// As for the functions of the interface.
unsafe fn with_ref(m: *const Ks10Uop, f: impl FnOnce(&Ks10Uop) -> c_int) -> c_int {
    // SAFETY: `m` is NULL or a pointer from `ks10_uop_new` that the caller
    // has not freed and does not change in another thread at the same time.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return KS10_NULL;
    };
    if u.broken {
        return KS10_PANIC;
    }
    catch_unwind(AssertUnwindSafe(|| f(u))).unwrap_or(KS10_PANIC)
}

/// Copy `bytes` with a final 0 into `text`, cut to `size` bytes; returns
/// the length of `bytes`.
///
/// # Safety
/// `text` is NULL or points to `size` bytes of the caller.
unsafe fn copy_text(bytes: &[u8], text: *mut c_char, size: usize) -> usize {
    if !text.is_null() && size > 0 {
        let n = bytes.len().min(size - 1);
        // SAFETY: `text` points to `size` bytes of the caller, and n + 1 <=
        // size.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), text, n);
            text.add(n).write(0);
        }
    }
    bytes.len()
}

/// The text of a C string of the caller; `None` for NULL.
///
/// # Safety
/// `p` is NULL or points to a text with a final 0.
unsafe fn c_text<'a>(p: *const c_char) -> Option<&'a CStr> {
    // SAFETY: the contract of this function.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) })
}

/// Take a stop that `master_reset` or `start_at` left for the next step.
fn pending_stop(u: &mut Ks10Uop) -> c_int {
    match u.s.machine_mut().pending_stop.take() {
        Some(s) => {
            u.s.set_stop(s.to_string());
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
        s: Stepper::new(m),
        broken: false,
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
            u.s.machine_mut().master_reset();
            u.s.clear_stop();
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
            Some(w) if u.s.deposit(address as usize, w) => KS10_OK,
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
    let Some(w) = u.s.examine(address as usize) else {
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
            if u.s.stop_text().is_some() {
                return KS10_STOP;
            }
            if address as usize >= u.s.machine().memory.len() {
                return KS10_BAD_ARG;
            }
            u.s.machine_mut().start_at(address);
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
        if u.s.stop_text().is_some() {
            return KS10_STOP;
        }
        u.s.log_device_writes(false);
        for _ in 0..max_cycles {
            if let Err(s) = u.s.machine_mut().step() {
                u.s.set_stop(s.to_string());
                return KS10_STOP;
            }
            if let Some(r) = u.s.machine_mut().record.take() {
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
    let run = |u: &mut Ks10Uop| match u.s.step() {
        Ok(c) => {
            // SAFETY: `ucycle` is not NULL and points to a ks10_ucycle of
            // the caller (the contract of this function).
            unsafe { ucycle.write(Ks10Ucycle::from(&c)) };
            KS10_OK
        }
        Err(_) => KS10_STOP,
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
    let take = |u: &mut Ks10Uop| match u.s.machine_mut().record.take() {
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
        for (k, &(a, w)) in u.s.device_writes().iter().take(size).enumerate() {
            // SAFETY: k < size, and each pointer points to `size` values.
            unsafe {
                addresses.add(k).write(u64::from(a));
                words.add(k).write(w.get());
            }
        }
    }
    u.s.device_writes().len()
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
            Some(w) if u.s.set_ram_file(address as usize, w) => KS10_OK,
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
            Some(v) if u.s.set_alu(index as usize, v) => KS10_OK,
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
            if flags & !FLAG_BITS != 0 || !u.s.set_flags(Half::wrap(flags)) {
                return KS10_BAD_ARG;
            }
            KS10_OK
        })
    }
}

/// `ks10_uop_set_ucycle_ns` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_ucycle_ns(m: *mut Ks10Uop, q: u64, r: u64, d: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if !u.s.set_ucycle_ns(q, r, d) {
                return KS10_BAD_ARG;
            }
            KS10_OK
        })
    }
}

/// `ks10_uop_set_time` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_time(
    m: *mut Ks10Uop,
    time_ns: u64,
    time_rem: u64,
    msec: u64,
    msec_rem: u64,
) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if !u.s.set_time(time_ns, time_rem, msec, msec_rem) {
                return KS10_BAD_ARG;
            }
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
            if bits & !0o177 != 0 || !u.s.set_console(bits as u32) {
                return KS10_BAD_ARG;
            }
            KS10_OK
        })
    }
}

/// `ks10_uop_ctrl_master_reset` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_ctrl_master_reset(m: *mut Ks10Uop) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            u.s.machine_mut().ctrl_master_reset();
            u.s.clear_stop();
            KS10_OK
        })
    }
}

/// `ks10_uop_set_memory_words` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_memory_words(m: *mut Ks10Uop, words: u32) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            let words = words as usize;
            if words == 0 || words > u.s.machine().memory.len() {
                return KS10_BAD_ARG;
            }
            u.s.machine_mut().set_memory_words(words);
            KS10_OK
        })
    }
}

/// The entries of the page table (docs/pl-core.md, decision 33).
const PAGE_ENTRIES: u32 = 512;

/// `ks10_uop_page_table` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_page_table(
    m: *const Ks10Uop,
    index: u32,
    entry: *mut u64,
) -> c_int {
    // SAFETY: as in `with_mut`, for reading.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return KS10_NULL;
    };
    if entry.is_null() {
        return KS10_NULL;
    }
    if u.broken {
        return KS10_PANIC;
    }
    if index >= PAGE_ENTRIES {
        return KS10_BAD_ARG;
    }
    let v = u.s.machine().page_table[index as usize].value();
    // SAFETY: `entry` is not NULL and points to a uint64_t of the caller.
    unsafe { entry.write(u64::from(v)) };
    KS10_OK
}

/// `ks10_uop_set_page_table` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_page_table(m: *mut Ks10Uop, index: u32, entry: u32) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if index >= PAGE_ENTRIES || entry >> 14 != 0 {
                return KS10_BAD_ARG;
            }
            u.s.machine_mut().page_table[index as usize] = PageEntry::of_value(entry as u16);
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
    let Some(s) = u.s.stop_text() else {
        return 0;
    };
    // SAFETY: the contract of this function.
    unsafe { copy_text(s.as_bytes(), text, size) }
}

/// `ks10_uop_device_deadline` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_device_deadline(
    m: *const Ks10Uop,
    deadline: *mut u64,
    watch: *mut u64,
) -> c_int {
    if deadline.is_null() || watch.is_null() {
        return KS10_NULL;
    }
    let get = |u: &Ks10Uop| {
        let (d, w) = u.s.device_deadline();
        // SAFETY: neither pointer is NULL, and each points to a uint64_t of
        // the caller (the contract of this function).
        unsafe {
            deadline.write(d);
            watch.write(u64::from(w));
        }
        KS10_OK
    };
    // SAFETY: the contract of this function.
    unsafe { with_ref(m, get) }
}

/// `ks10_uop_bus_requests` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; an output pointer to
/// memory of the caller of the size of its type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_bus_requests(m: *const Ks10Uop, lines: *mut u64) -> c_int {
    if lines.is_null() {
        return KS10_NULL;
    }
    let get = |u: &Ks10Uop| {
        // SAFETY: `lines` is not NULL and points to a uint64_t of the
        // caller (the contract of this function).
        unsafe { lines.write(u64::from(u.s.bus_requests())) };
        KS10_OK
    };
    // SAFETY: the contract of this function.
    unsafe { with_ref(m, get) }
}

/// `ks10_uop_cty_output` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; `text` points to
/// `size` bytes of the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_cty_output(
    m: *const Ks10Uop,
    text: *mut c_char,
    size: usize,
) -> usize {
    // SAFETY: as in `with_mut`, for reading.
    let Some(u) = (unsafe { m.as_ref() }) else {
        return 0;
    };
    // SAFETY: the contract of this function.
    unsafe { copy_text(u.s.cty_output(), text, size) }
}

/// `ks10_uop_script_answer` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; `prompt` and `text`
/// point to texts with a final 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_script_answer(
    m: *mut Ks10Uop,
    prompt: *const c_char,
    text: *const c_char,
) -> c_int {
    // SAFETY: the contract of this function.
    let (Some(p), Some(t)) = (unsafe { c_text(prompt) }, unsafe { c_text(text) }) else {
        return KS10_NULL;
    };
    let (Ok(p), Ok(t)) = (p.to_str(), t.to_str()) else {
        return KS10_BAD_ARG;
    };
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            u.s.script_answer(p, t);
            KS10_OK
        })
    }
}

/// `ks10_uop_script_tick` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_script_tick(m: *mut Ks10Uop) -> c_int {
    // SAFETY: the contract of this function.
    unsafe { with_mut(m, |u| c_int::from(u.s.script_tick())) }
}

/// `ks10_uop_attach_disk` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time; `path` points to a
/// text with a final 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_attach_disk(
    m: *mut Ks10Uop,
    unit: u32,
    path: *const c_char,
) -> c_int {
    // SAFETY: the contract of this function.
    let Some(p) = (unsafe { c_text(path) }) else {
        return KS10_NULL;
    };
    let path = std::path::Path::new(OsStr::from_bytes(p.to_bytes()));
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if unit as usize >= ks10_machine::rh11::DRIVES {
                return KS10_BAD_ARG;
            }
            match u.s.attach_disk(unit as usize, path) {
                Ok(()) => KS10_OK,
                Err(_) => KS10_FILE,
            }
        })
    }
}

/// `ks10_uop_boot_disk_load` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_boot_disk_load(m: *mut Ks10Uop, unit: u32) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| {
            if unit as usize >= ks10_machine::rh11::DRIVES {
                return KS10_BAD_ARG;
            }
            match u.s.boot_disk_load(unit as u16) {
                Ok(()) => KS10_OK,
                Err(_) => KS10_BOOT,
            }
        })
    }
}

/// `ks10_uop_set_console_data` (spec/capi.toml).
///
/// # Safety
/// Each pointer is NULL or valid: `m` from `ks10_uop_new` and not freed,
/// and not used by another thread at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ks10_uop_set_console_data(m: *mut Ks10Uop, word: u64) -> c_int {
    // SAFETY: the contract of this function.
    unsafe {
        with_mut(m, |u| match W36::new(word) {
            Some(w) => {
                u.s.set_console_data(w);
                KS10_OK
            }
            None => KS10_BAD_ARG,
        })
    }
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

    // The port of the page table: a write and a read of each half, the
    // power-on entry 0 (not valid), and BAD_ARG for an index above 777 or
    // an entry of more than 14 bits.
    #[test]
    fn the_page_table_port() {
        let m = ks10_uop_new(0o12_2645_5132_2645);
        let mut v = 1;
        assert_eq!(unsafe { ks10_uop_page_table(m, 0o777, &mut v) }, KS10_OK);
        assert_eq!(v, 0);
        assert_eq!(
            unsafe { ks10_uop_set_page_table(m, 0o12, 0o37777) },
            KS10_OK
        );
        assert_eq!(
            unsafe { ks10_uop_set_page_table(m, 0o412, 0o20005) },
            KS10_OK
        );
        assert_eq!(unsafe { ks10_uop_page_table(m, 0o12, &mut v) }, KS10_OK);
        assert_eq!(v, 0o37777);
        assert_eq!(unsafe { ks10_uop_page_table(m, 0o412, &mut v) }, KS10_OK);
        assert_eq!(v, 0o20005);
        assert_eq!(
            unsafe { ks10_uop_set_page_table(m, 0o1000, 0) },
            KS10_BAD_ARG
        );
        assert_eq!(
            unsafe { ks10_uop_set_page_table(m, 0, 1 << 14) },
            KS10_BAD_ARG
        );
        assert_eq!(
            unsafe { ks10_uop_page_table(m, 0o1000, &mut v) },
            KS10_BAD_ARG
        );
        assert_eq!(
            unsafe { ks10_uop_page_table(m, 0, std::ptr::null_mut()) },
            KS10_NULL
        );
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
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
    // - The I/O write and read of UBASTA, 3,,763100 (ksdefs, UBASTA; IOWRI
    //   and IORDI use adapter 3): the adapter takes the word, and the read
    //   gives PIH and PIL back (spec/devices.toml, `STA`). Both set I/O
    //   LATCH (docs/pl-core.md, decision 34), and the answer word waits
    //   for the word that completes the read.
    // - MOVEM writes 501 at 33 by the processor.
    // - WRUBR ends with a sweep, which writes the page table
    //   (EK-OKS10-TM-002 5.6.3; inout, `WRUBR`, `SWEEP`). No microcycle
    //   writes a cache directory (docs/pl-core.md, decision 29).
    // - After 80INT the 8080 takes the character, clears word 33 with a
    //   device write and interrupts the KS10 (INT 10) (ksdefs, "8080
    //   communication area"; cmds.m80, the CTY output).
    #[test]
    fn microcycle_records() {
        let sta = 0o3_000000 | u64::from(ks10_machine::devregs::uba::STA);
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
        // The I/O flag of VMA, a word in which the answer of a read waits,
        // and the RAM file write of AC 1 by MOVEI 1,13.
        let (mut vma_io, mut waits, mut ac1) = (false, false, false);
        let mut page = false;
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
            if u.io & 1 << 16 != 0 {
                assert_eq!(u.io, 1 << 16 | 1 << 18, "the I/O write, taken");
                assert_eq!((u.io_write_address, u.io_data), (sta, 0o13));
                assert_eq!(u.bus & 1, 1, "I/O LATCH");
                io_write = true;
            }
            vma_io |= u.vma_flags & 1 << 4 != 0;
            page |= u.writes & 4 != 0;
            // No cache directory (docs/pl-core.md, decision 29).
            assert_eq!(u.writes & 8, 0, "a write of the cache directory");
            waits |= io_read && u.bus & 4 != 0;
            if u.writes & 1 != 0 && u.ram_address == (u.blocks & 7) * 16 + 1 && u.dp == 0o13 {
                ac1 = true;
            }
            if u.io & 1 != 0 {
                assert_eq!(u.io, 1 | 1 << 7 | 1 << 8, "the answer of the adapter");
                assert_eq!((u.io_address, u.io_word), (sta, 0o13));
                assert_eq!(u.bus & 5, 5, "I/O LATCH and the waiting word");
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
        assert!(vma_io && waits && ac1 && page);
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
        assert_eq!(unsafe { ks10_uop_set_ucycle_ns(null, 40, 0, 1) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_set_time(null, 0, 0, 0, 0) }, KS10_NULL);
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
        // ucycle_ns: 1/65535 ns to 999024 ns, D up to 65535, R below D.
        assert_eq!(unsafe { ks10_uop_set_ucycle_ns(m, 0, 1, 65_535) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_ucycle_ns(m, 999_024, 0, 1) }, KS10_OK);
        for (q, r, d) in [
            (0, 0, 1),
            (999_024, 1, 2),
            (1, 0, 0),
            (1, 0, 65_536),
            (1, 2, 2),
        ] {
            assert_eq!(unsafe { ks10_uop_set_ucycle_ns(m, q, r, d) }, KS10_BAD_ARG);
        }
        // The counters: below their denominators, 12 bits of MSEC.
        assert_eq!(unsafe { ks10_uop_set_ucycle_ns(m, 3, 1, 3) }, KS10_OK);
        assert_eq!(
            unsafe { ks10_uop_set_time(m, 5, 2, 0o7777, 29_999) },
            KS10_OK
        );
        assert_eq!(unsafe { ks10_uop_set_time(m, 5, 3, 0, 0) }, KS10_BAD_ARG);
        assert_eq!(
            unsafe { ks10_uop_set_time(m, 5, 0, 0o10000, 0) },
            KS10_BAD_ARG
        );
        assert_eq!(
            unsafe { ks10_uop_set_time(m, 5, 0, 0, 30_000) },
            KS10_BAD_ARG
        );
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The counters of the time base in the record of each microcycle: each
    // microcycle adds ucycle_ns, and a counter set just before the carry
    // gives the tick in the next microcycle.
    #[test]
    fn the_record_has_the_time_base_and_the_tick() {
        let m = ks10_uop_new(0);
        let mut u = Ks10Ucycle::default();
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(
            (u.time_ns, u.time_rem, u.msec, u.msec_rem, u.tick),
            (40, 0, 0, 1640, 0)
        );
        assert_eq!(unsafe { ks10_uop_set_ucycle_ns(m, 6, 2, 3) }, KS10_OK);
        assert_eq!(
            unsafe { ks10_uop_set_time(m, 1000, 0, 0o7777, 29_999) },
            KS10_OK
        );
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(
            (u.time_ns, u.time_rem, u.msec, u.msec_rem, u.tick),
            (1006, 2, 0, 819, 1)
        );
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(
            (u.time_ns, u.time_rem, u.msec, u.msec_rem, u.tick),
            (1013, 1, 0, 1639, 0)
        );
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
    // (ks10, `A/PC`), a tick of the 1 ms timer (the MSEC counter set
    // before its carry), the flags, and CONTINUE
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
        // 1 MSEC EN, then a tick: the MSEC counter just before its carry.
        // The 1 ms flag is 1 after the next microcycle, its copy after one
        // more.
        assert_eq!(unsafe { ks10_uop_set_console(m, 1 << 4) }, KS10_OK);
        assert_eq!(
            unsafe { ks10_uop_set_time(m, 0, 0, 0o7777, 9_999) },
            KS10_OK
        );
        let u = step_until(m, 1, |_| true);
        assert_eq!((u.latches & 6, u.tick, u.csl & 0o177), (2, 1, 1 << 4));
        let u = step_until(m, 1, |_| true);
        assert_eq!((u.latches & 6, u.tick), (6, 0));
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

    // CTRL.MASTER_RESET through the C interface (docs/pl-core.md,
    // decision 37): with the deposit of all ones in word 0 and the
    // microcycles to the halt loop, the model reaches the halt loop at the
    // same microcycle and address as ks10_uop_master_reset. A pending page
    // write of a word before the reset does not take place.
    #[test]
    fn ctrl_master_reset_and_the_halt_loop_equal_master_reset() {
        let halted = |u: &Ks10Ucycle| u.csl & 1 << 7 != 0;
        let null = std::ptr::null_mut();
        assert_eq!(unsafe { ks10_uop_ctrl_master_reset(null) }, KS10_NULL);
        let a = ks10_uop_new(0);
        let b = ks10_uop_new(0);
        for m in [a, b] {
            step_until(m, 100_000, halted);
            assert_eq!(unsafe { ks10_uop_set_console(m, 0o67) }, KS10_OK);
            // SAFETY: from ks10_uop_new, not freed, one thread.
            unsafe { (*m).s.machine_mut().page_write_en = true };
        }
        assert_eq!(unsafe { ks10_uop_master_reset(a) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_ctrl_master_reset(b) }, KS10_OK);
        // SAFETY: from ks10_uop_new, not freed, one thread.
        let mb = unsafe { &(*b).s };
        assert_eq!(mb.machine().upc, 0);
        assert!(!mb.machine().csl.run);
        assert!(!mb.machine().page_write_en);
        assert_eq!(unsafe { ks10_uop_deposit(b, 0, (1 << 36) - 1) }, KS10_OK);
        let u = step_until(b, 100_000, |u| halted(u) || u.writes & 4 != 0);
        assert!(halted(&u), "no page write before the halt loop");
        // SAFETY: from ks10_uop_new, not freed, one thread.
        let ma = unsafe { (*a).s.machine() };
        assert_eq!((u.cycles, u.upc), (ma.cycles, u64::from(ma.upc)));
        // SAFETY: from ks10_uop_new, freed once.
        unsafe {
            ks10_uop_free(a);
            ks10_uop_free(b);
        }
    }

    // ks10_uop_set_memory_words: words at the new size and above are
    // outside memory for the functions of the interface; the size cannot
    // grow, and 0 is refused.
    #[test]
    fn set_memory_words_limits_the_memory() {
        let null = std::ptr::null_mut();
        assert_eq!(unsafe { ks10_uop_set_memory_words(null, 1) }, KS10_NULL);
        let m = ks10_uop_new(0);
        let words = 0o200000;
        assert_eq!(unsafe { ks10_uop_deposit(m, words, 5) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_set_memory_words(m, words) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_deposit(m, words - 1, 5) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_deposit(m, words, 5) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_examine(m, words, &mut 0) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_start(m, words) }, KS10_BAD_ARG);
        assert_eq!(
            unsafe { ks10_uop_set_memory_words(m, words + 1) },
            KS10_BAD_ARG
        );
        assert_eq!(unsafe { ks10_uop_set_memory_words(m, 0) }, KS10_BAD_ARG);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The stop text is cut to the buffer and ends with 0.
    #[test]
    fn stop_text() {
        let m = ks10_uop_new(0);
        // SAFETY: from ks10_uop_new.
        unsafe { (*m).s.set_stop("abcdef".into()) };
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

    /// The deadline and the watch of the model.
    fn deadline(m: *const Ks10Uop) -> (u64, u64) {
        let (mut d, mut w) = (0, 0);
        assert_eq!(
            unsafe { ks10_uop_device_deadline(m, &mut d, &mut w) },
            KS10_OK
        );
        (d, w)
    }

    // The functions of the device side (docs/pl-core.md, decision 54) on
    // the program of `microcycle_records`:
    // - A word with an I/O cycle gives the deadline after its I/O cycles
    //   (io_deadline): here no device runs in it, so it is the deadline
    //   after the word. A word without one gives 0. No device requests
    //   (the program enables no interrupt), so io_bus_req and bus_req are
    //   0.
    // - The doorbell (WRAPR 12000) asks the 8080 for its service at the
    //   time of the word plus OUTPUT_DELAY, unless an earlier time is due
    //   (ks10_machine::console). After the service the CTY has "A"
    //   (hcore.m80, CTYONLY: code 1 in bits 20-27 prints bits 28-35).
    // - The script types "x" after the prompt "A" when the output is
    //   quiet; then the watch is on word 32 (decision 47) and the input
    //   is due at once, because word 32 is 0.
    #[test]
    fn the_device_side() {
        let m = ks10_uop_new(0);
        assert_eq!(unsafe { ks10_uop_master_reset(m) }, KS10_OK);
        for (a, w) in ucycle_program() {
            assert_eq!(unsafe { ks10_uop_deposit(m, a, w) }, KS10_OK);
        }
        assert_eq!(unsafe { ks10_uop_start(m, 0o1000) }, KS10_OK);
        assert_eq!(deadline(m).1, 0, "no watch without input");
        let mut lines = 9;
        assert_eq!(unsafe { ks10_uop_bus_requests(m, &mut lines) }, KS10_OK);
        assert_eq!(lines, 0);
        let mut u = Ks10Ucycle::default();
        let (mut ios, mut doorbell) = (0, false);
        let mut prev_flags = 0;
        for _ in 0..200_000 {
            let (before, _) = deadline(m);
            let t0 = u.time_ns;
            assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
            assert_eq!((u.io_bus_req, u.bus_req), (0, 0));
            let (after, _) = deadline(m);
            if u.io & (1 | 1 << 16) != 0 {
                assert_eq!(u.io_deadline, after, "the deadline of an I/O word");
                ios += 1;
            } else {
                assert_eq!(u.io_deadline, 0);
            }
            if u.apr_flags & !prev_flags & 0o100 != 0 && t0 != 0 {
                assert_eq!(after, before.min(t0 + ks10_machine::console::OUTPUT_DELAY));
                doorbell = true;
            }
            prev_flags = u.apr_flags;
            if u.device_writes != 0 {
                break;
            }
        }
        assert!(ios >= 2 && doorbell);
        let mut buf: [c_char; 8] = [0x7f; 8];
        assert_eq!(
            unsafe { ks10_uop_cty_output(m, buf.as_mut_ptr(), buf.len()) },
            1
        );
        assert_eq!(
            // c_char is i8 on x86 and u8 on ARM: the byte in both.
            buf[..2]
                .iter()
                .map(|&c| c.to_ne_bytes()[0])
                .collect::<Vec<_>>(),
            b"A\0"
        );
        assert_eq!(
            unsafe { ks10_uop_cty_output(m, std::ptr::null_mut(), 0) },
            1
        );
        let (prompt, text) = (c"A", c"x");
        assert_eq!(
            unsafe { ks10_uop_script_answer(m, prompt.as_ptr(), text.as_ptr()) },
            KS10_OK
        );
        assert_eq!(
            unsafe { ks10_uop_script_answer(m, std::ptr::null(), text.as_ptr()) },
            KS10_NULL
        );
        let mut typed = false;
        for _ in 0..1_000_000 {
            let count = u.instructions;
            assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
            if u.instructions != count {
                match unsafe { ks10_uop_script_tick(m) } {
                    0 => {}
                    1 => {
                        typed = true;
                        break;
                    }
                    s => panic!("ks10_uop_script_tick: {s}"),
                }
            }
        }
        assert!(typed, "the script typed its answer");
        let (d, w) = deadline(m);
        assert_eq!(w, 1 << 31 | 0o32);
        assert!(d <= u.time_ns, "the input is due: {d} {}", u.time_ns);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The arguments of the functions of the device side.
    #[test]
    fn the_device_side_checks_its_arguments() {
        let null = std::ptr::null_mut();
        let mut v = 0;
        assert_eq!(
            unsafe { ks10_uop_device_deadline(null, &mut v, &mut v) },
            KS10_NULL
        );
        assert_eq!(unsafe { ks10_uop_bus_requests(null, &mut v) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_script_tick(null) }, KS10_NULL);
        assert_eq!(unsafe { ks10_uop_set_console_data(null, 0) }, KS10_NULL);
        let m = ks10_uop_new(0);
        assert_eq!(
            unsafe { ks10_uop_device_deadline(m, std::ptr::null_mut(), &mut v) },
            KS10_NULL
        );
        assert_eq!(
            unsafe { ks10_uop_bus_requests(m, std::ptr::null_mut()) },
            KS10_NULL
        );
        assert_eq!(
            unsafe { ks10_uop_set_console_data(m, 1 << 36) },
            KS10_BAD_ARG
        );
        let jrst = 0o254000_001000;
        assert_eq!(unsafe { ks10_uop_set_console_data(m, jrst) }, KS10_OK);
        // SAFETY: from ks10_uop_new.
        assert_eq!(unsafe { (*m).s.machine().csl.data.get() }, jrst);
        let path = c"/nonexistent/rp0.dsk";
        assert_eq!(
            unsafe { ks10_uop_attach_disk(m, 8, path.as_ptr()) },
            KS10_BAD_ARG
        );
        assert_eq!(
            unsafe { ks10_uop_attach_disk(m, 0, path.as_ptr()) },
            KS10_FILE
        );
        assert_eq!(
            unsafe { ks10_uop_attach_disk(m, 0, std::ptr::null()) },
            KS10_NULL
        );
        assert_eq!(unsafe { ks10_uop_boot_disk_load(m, 8) }, KS10_BAD_ARG);
        assert_eq!(unsafe { ks10_uop_boot_disk_load(m, 0) }, KS10_BOOT);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }

    // The disk part of BT on a small image (ks10_machine::boot, after
    // cmds.m80): the home block in block 1 with SIXBIT /HOM/ and the
    // pointer to the page of file pointers in word 103; its word 4 points
    // to the monitor pre-boot, whose first page goes to 1000. Words 36 to
    // 40 get the disk RH11 (1,,776700), the unit and 0. The pointers have
    // the cylinder in bits 0 to 11 and the track and sector in bits 20 to
    // 35. The device writes of the load are not in the next step.
    #[test]
    fn boot_disk_load_reads_the_pre_boot() {
        let sector = |s: u64| s * 128 * 8;
        let mut img = vec![0u8; sector(24) as usize];
        let mut put = |at: u64, w: u64| {
            let a = at as usize;
            img[a..a + 8].copy_from_slice(&w.to_le_bytes());
        };
        put(sector(1), 0o505755_000000);
        put(sector(1) + 0o103 * 8, 0o10);
        put(sector(0o10) + 4 * 8, 0o20);
        for k in 0..512 {
            put(sector(0o20) + k * 8, 0o123_000_000 + k);
        }
        let path = std::env::temp_dir().join(format!("ks10-capi-boot-{}.dsk", std::process::id()));
        std::fs::write(&path, &img).unwrap();
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        let m = ks10_uop_new(0);
        assert_eq!(unsafe { ks10_uop_master_reset(m) }, KS10_OK);
        let mut u = Ks10Ucycle::default();
        // A step first: the log of the device writes is on after it.
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_attach_disk(m, 0, c.as_ptr()) }, KS10_OK);
        assert_eq!(unsafe { ks10_uop_boot_disk_load(m, 0) }, KS10_OK);
        let _ = std::fs::remove_file(&path);
        let mut w = 0;
        for k in 0..512 {
            assert_eq!(unsafe { ks10_uop_examine(m, 0o1000 + k, &mut w) }, KS10_OK);
            assert_eq!(w, 0o123_000_000 + u64::from(k));
        }
        for (a, want) in [(0o36, 0o1_776700), (0o37, 0), (0o40, 0)] {
            assert_eq!(unsafe { ks10_uop_examine(m, a, &mut w) }, KS10_OK);
            assert_eq!(w, want, "word {a:o}");
        }
        assert_eq!(unsafe { ks10_uop_step(m, &mut u) }, KS10_OK);
        assert_eq!(u.device_writes, 0);
        // SAFETY: from ks10_uop_new, freed once.
        unsafe { ks10_uop_free(m) };
    }
}
