//! The ITS I/O instructions **[microcode]** (inout.50, "ITS IO
//! INSTRUCTIONS", .IF/ITSIO): IORDI, IORDQ, IORD, IOWR, IOWRI, IOWRQ (710
//! to 715) and their byte forms IORDBI to IOWRBQ (720 to 725).
//!
//! - The address: 3,,E for the "I" forms (Unibus adapter 3), 1,,E for the
//!   "Q" forms (adapter 1), C(E) for IORD and IOWR (IORDI, IOWRI: "Unibus
//!   I", "Unibus Q").
//! - Word forms move a word between AC and the I/O register. Byte forms
//!   move 8 bits: an odd address is the left byte of the 16-bit word
//!   (IORD2, IORD3, IOWR2, IOWR3).
//! - I/O must be legal (A/IOT).
//!
//! The addresses go to the I/O bus (`unibus`). An address without a
//! device is a page failure with bits "no IO register" and "IO cycle"
//! (itspag.98, HARD: "I/O failures come here").

use pdp10::{Half, W36};

use crate::machine::{Fault, Inst, Machine, Next};
use crate::pager::pfw;
use ks10_machine::debug::IoCycle;
use ks10_machine::unibus::Reply;

type R = Result<Next, Fault>;

/// A reference to a nonexistent I/O register.
fn no_register(m: &Machine, a: u32, byte: bool) -> Fault {
    let mut w = pfw::NO_IO | pfw::IO_CYCLE | u64::from(a);
    if byte {
        w |= pfw::IO_BYTE;
    }
    if m.flags.is_user() {
        w |= pfw::USER;
    }
    Fault::PageFail(W36::wrap(w))
}

/// Read an I/O register.
pub fn io_read(m: &mut Machine, a: u32, byte: bool) -> Result<u64, Fault> {
    m.wake();
    let now = m.now_ns();
    match m.io.read_cycle(&m.mem, a, byte, now) {
        Reply::Value(v) => Ok(v),
        Reply::NoDevice => Err(no_register(m, a, byte)),
    }
}

/// Write an I/O register. A byte write changes the byte that the address
/// selects: the high byte for an odd address.
pub fn io_write(m: &mut Machine, a: u32, value: u64, byte: bool) -> Result<(), Fault> {
    m.wake();
    m.settle();
    let now = m.now_ns();
    let Machine { io, mem, .. } = m;
    if io.write_cycle(mem, now, a, value, byte) {
        m.device_reads();
        Ok(())
    } else {
        Err(no_register(m, a, byte))
    }
}

/// The bus cycle of an I/O instruction. Returns the new C(AC) of a read, or
/// the word of a write.
pub fn cycle(m: &mut Machine, c: IoCycle) -> Result<W36, Fault> {
    m.debug.io = Some(c);
    let IoCycle { address, byte, .. } = c;
    let v = c.word.get();
    let high = byte && address & 1 != 0;
    if c.write {
        io_write(m, address, if high { v << 8 } else { v }, byte)?;
        return Ok(c.word);
    }
    let v = io_read(m, address, byte)?;
    Ok(W36::wrap(match (byte, high) {
        (false, _) => v,
        (true, true) => v >> 8 & 0o377,
        (true, false) => v & 0o377,
    }))
}

pub fn execute(m: &mut Machine, i: Inst, e: Half) -> R {
    if !m.flags.io_legal() {
        return Err(Fault::Uuo);
    }
    // 710 to 715: words; 720 to 725: bytes. 710, 711, 712, 720, 721, 722
    // read.
    let byte = i.op & 0o20 != 0;
    let read = matches!(i.op & 0o7, 0..=2);
    let a = match i.op & 0o7 {
        0 | 4 => 3 << 18 | e.get() as u32,
        1 | 5 => 1 << 18 | e.get() as u32,
        // The 22-bit I/O address in C(E): adapter in bits 14 to 17.
        _ => (m.read(e)?.get() & 0o17777777) as u32,
    };
    let word = m.ac[i.ac];
    let c = IoCycle {
        address: a,
        write: !read,
        byte,
        word,
    };
    m.ac[i.ac] = cycle(m, c)?;
    m.debug.io_answer = Some(m.ac[i.ac]);
    Ok(Next::Step)
}
