//! The boot commands of the 8080 console, as a model of what they do
//! **[its]** (src/kshack/cmds.m80: BTCMD, LBINT, FILEINIT, CHKHOM, BLKRDR,
//! MBCMD, MBINT, PASSSRC; dr.m80: DSKSEQ, MTASEQ, QTXFR, MTARST;
//! hcore.m80: the defaults DEN.SLV and MTBASE).
//!
//! `BT` (disk boot):
//!
//! 1. Master reset (BTINT, MRCMD).
//! 2. Read the home block, disk block 1 (else block 10), to 1000, and
//!    check `SIXBIT /HOM/` in its word 0 (CHKHOM, HOMEWD).
//! 3. Word 103 of the home block points to the page of file pointers; read
//!    it to 1000 (GOODPK, BLKRDR).
//! 4. Word 2 points to the microcode (MICROP, DMEM2CRAM). If the processor
//!    has a control RAM ([`Processor::has_control_ram`]), `BT` loads it
//!    from there ([`read_microcode`]); the software processor has none.
//!    Word 4 points to the monitor pre-boot, word 6 to the diagnostic
//!    pre-boot (`BT n`, BTCHOICE); read its first page to 1000 (LBINT with
//!    RM100 = 4 or 6). `LB` reads only the pre-boot.
//! 5. Words 36 to 40: the RH11 base address with the adapter number, the
//!    unit, the density and slave (PASSSRC). Start at 1000.
//!
//! A pointer has the cylinder in bits 0 to 11 and the track and sector in
//! bits 20 to 35, as the drive registers DC and DA take them (BLKRDR).
//!
//! Each page read is the channel command list DSKSEQ, done on the
//! emulated RH11: map Unibus page 1 to memory page 1 (valid, 36-bit
//! transfers), select the unit, controller clear, drive clear, read-in
//! preset, the address, word count -2000 (512 words), Unibus address
//! 4000, read.

use crate::memory::Memory;
use pdp10::W36;

use crate::devregs::{self, rh11 as r, tm03 as t, uba};
use crate::unibus::{Io, Reply};

/// What the boot commands need from a processor. The 8080 does a master
/// reset, moves pages through the I/O bus into memory, and starts the
/// processor at an address **[its]** (cmds.m80: MRCMD, BTINT, LBINT).
pub trait Processor {
    /// The memory, the I/O bus and the time of the bus, at once.
    fn bus(&mut self) -> (&mut Memory, &mut Io, u64);
    /// The master reset (MRCMD): the processor and the devices.
    fn master_reset(&mut self);
    /// The program starts at `addr` when the processor runs.
    fn start_at(&mut self, addr: u32);
    /// The processor has a control RAM that the console loads (MEM2CRAM).
    fn has_control_ram(&self) -> bool {
        false
    }
    /// Load the control RAM from a RAM file of [`RAM_FILE_WORDS`] words,
    /// as MEM2CRAM does. Only called if [`Processor::has_control_ram`].
    fn load_control_ram(&mut self, _ram_file: &[W36]) {}
}

/// The pre-boot program that `BT` and `LB` load: the pointer word of the
/// page of file pointers **[its]** (cmds.m80, BTCHOICE: 4 without an
/// argument, 6 with one; the page of pointers, "+4 POINTER TO MONITOR
/// PRE-BOOT", "+6 POINTER TO DIAG PRE-BOOT").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreBoot {
    #[default]
    Monitor,
    Diagnostic,
}

impl PreBoot {
    fn pointer(self) -> u32 {
        match self {
            PreBoot::Monitor => 0o1004,
            PreBoot::Diagnostic => 0o1006,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootError {
    /// The drive does not exist or has no image.
    NoDrive,
    /// The drive or the controller reported an error.
    Disk { cs1: u16, ds: u16, er1: u16 },
    /// No home block in block 1 or block 10.
    NoHomeBlock,
    /// A file pointer is 0.
    NoFile(u32),
    /// The tape formatter or the transport is not there.
    NoTape,
    /// The tape formatter reported an error.
    Tape { cs1: u16, fs: u16, er: u16 },
    /// The microcode file has only zero words. The 8080 would load it; the
    /// console stops instead and keeps the control RAM
    /// (docs/console-interface.md).
    NoMicrocode,
}

impl std::fmt::Display for BootError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BootError::NoDrive => write!(f, "the drive does not exist or has no image"),
            BootError::Disk { cs1, ds, er1 } => {
                write!(f, "disk error: CS1 {cs1:06o}, DS {ds:06o}, ER1 {er1:06o}")
            }
            BootError::NoHomeBlock => write!(f, "no home block in block 1 or block 10"),
            BootError::NoFile(loc) => write!(f, "the file pointer at {loc:o} is 0"),
            BootError::NoTape => write!(f, "the tape formatter or the transport is not there"),
            BootError::Tape { cs1, fs, er } => {
                write!(f, "tape error: CS1 {cs1:06o}, FS {fs:06o}, ER {er:06o}")
            }
            BootError::NoMicrocode => write!(
                f,
                "the microcode file has only zero words; the control RAM is not changed (boot with --keep-microcode)"
            ),
        }
    }
}

/// SIXBIT /HOM/ (cmds.m80, HOMEWD).
const HOM: u64 = 0o505755_000000;

/// Write a disk RH11 register through the I/O bus, as the 8080 does.
fn wr(m: &mut impl Processor, off: u32, v: u16) {
    let d = devregs::DISK;
    let a = (d.adapter << 18) | (d.base + off);
    let (mem, io, now) = m.bus();
    io.write(mem, now, a, u64::from(v), 0o177777);
}

fn rd(m: &mut impl Processor, off: u32) -> u16 {
    let d = devregs::DISK;
    let a = (d.adapter << 18) | (d.base + off);
    let (mem, io, now) = m.bus();
    match io.read(mem, a, now) {
        Reply::Value(v) => v as u16,
        Reply::NoDevice => 0,
    }
}

/// Finish all device work (the 8080 waits for ready).
fn wait(m: &mut impl Processor) {
    let (mem, io, _) = m.bus();
    io.run_events(mem, u64::MAX);
}

/// Read one page (512 words) from cylinder `cyl`, track and sector `da`
/// of drive `unit` to memory 1000 to 1777 (DSKSEQ).
fn read_page(m: &mut impl Processor, unit: u16, cyl: u16, da: u16) -> Result<(), BootError> {
    let d = devregs::DISK;
    let page1 = (d.adapter << 18) | (uba::PAGE + 1);
    {
        let (mem, io, now) = m.bus();
        io.write(
            mem,
            now,
            page1,
            uba::page::W_VAL | uba::page::W_FST | 1,
            0o177777,
        );
    }
    wr(m, r::CS2, unit);
    if rd(m, r::DS) & r::ds::DPR as u16 == 0 {
        return Err(BootError::NoDrive);
    }
    wait(m);
    wr(m, r::CS2, r::cs2::CLR as u16);
    wr(m, r::CS2, unit);
    wr(m, r::CS1, r::cs1_cmd::DCLR as u16);
    wr(m, r::CS1, r::cs1_cmd::PRESET as u16);
    wait(m);
    if rd(m, r::DS) & r::ds::VV as u16 == 0 {
        return Err(BootError::NoDrive);
    }
    wr(m, r::DA, da);
    wr(m, r::DC, cyl);
    wr(m, r::WC, 0o176000);
    wr(m, r::BA, 0o4000);
    wr(m, r::CS1, r::cs1_cmd::READ as u16);
    wait(m);
    let (cs1, ds, er1) = (rd(m, r::CS1), rd(m, r::DS), rd(m, r::ER1));
    if ds & r::ds::ERR as u16 != 0 || cs1 & (r::cs1::TRE | r::cs1::MCPE) as u16 != 0 {
        return Err(BootError::Disk { cs1, ds, er1 });
    }
    Ok(())
}

/// Read the page that the pointer word at `loc` gives.
fn read_pointer(m: &mut impl Processor, unit: u16, loc: u32) -> Result<(), BootError> {
    let p = m.bus().0.word(loc as usize).get();
    if p == 0 {
        return Err(BootError::NoFile(loc));
    }
    let cyl = ((p >> 24) & 0o7777) as u16;
    let da = (p & 0o177777) as u16;
    read_page(m, unit, cyl, da)
}

/// The words of the RAM file: three for each of the 4000 control RAM
/// words **[its]** (cmds.m80, DMEM2CR: it stops at CRAM address 4000 and
/// takes three memory words for each CRAM word).
pub const RAM_FILE_WORDS: usize = 3 * 0o4000;

/// Read the next page from the address where the drive stopped, to memory
/// 1000 to 1777 (dr.m80, QXFR: word count, Unibus address and read; no
/// drive address).
fn read_next_page(m: &mut impl Processor) -> Result<(), BootError> {
    wr(m, r::WC, 0o176000);
    wr(m, r::BA, 0o4000);
    wr(m, r::CS1, r::cs1_cmd::READ as u16);
    wait(m);
    let (cs1, ds, er1) = (rd(m, r::CS1), rd(m, r::DS), rd(m, r::ER1));
    if ds & r::ds::ERR as u16 != 0 || cs1 & (r::cs1::TRE | r::cs1::MCPE) as u16 != 0 {
        return Err(BootError::Disk { cs1, ds, er1 });
    }
    Ok(())
}

/// Read the RAM file of the microcode from disk unit `unit`, as the 8080
/// does before `BT` starts the microcode **[its]** (cmds.m80: MICROP and
/// FILEINIT read the home block, the page of file pointers, and the page
/// that pointer word 2 gives; DMEM2CR and NEXTCR read the next pages with
/// QXFR). The pages go through memory 1000 to 1777, as on the KS10.
pub fn read_microcode(m: &mut impl Processor, unit: u16) -> Result<Vec<W36>, BootError> {
    m.master_reset();
    read_page(m, unit, 0, 1)?;
    if m.bus().0.word(0o1000).get() != HOM {
        read_page(m, unit, 0, 0o10)?;
        if m.bus().0.word(0o1000).get() != HOM {
            return Err(BootError::NoHomeBlock);
        }
    }
    read_pointer(m, unit, 0o1103)?;
    read_pointer(m, unit, 0o1002)?;
    let mut words = Vec::with_capacity(RAM_FILE_WORDS);
    loop {
        let page = m.bus().0;
        words.extend((0o1000..0o2000).map(|a| page.word(a)));
        if words.len() >= RAM_FILE_WORDS {
            words.truncate(RAM_FILE_WORDS);
            return Ok(words);
        }
        read_next_page(m)?;
    }
}

/// Load the control RAM from a RAM file, unless the file has only zero
/// words.
fn load_microcode(m: &mut impl Processor, words: &[W36]) -> Result<(), BootError> {
    if words.iter().all(|w| *w == W36::ZERO) {
        return Err(BootError::NoMicrocode);
    }
    m.load_control_ram(words);
    Ok(())
}

/// The `BT` command for disk unit `unit`: the microcode, then the monitor
/// pre-boot.
pub fn boot_disk(m: &mut impl Processor, unit: u16) -> Result<(), BootError> {
    boot_disk_with(m, unit, true, PreBoot::Monitor)
}

/// `BT` (`microcode`) or `LB` (not `microcode`) for disk unit `unit`, with
/// the pre-boot `pre`. The 8080 loads the microcode, then reads the
/// pre-boot, then starts the microcode (BTCMD: MICROP, DMEM2CRAM, LB.GO;
/// LBINT: FILEINIT, BT.GO).
pub fn boot_disk_with(
    m: &mut impl Processor,
    unit: u16,
    microcode: bool,
    pre: PreBoot,
) -> Result<(), BootError> {
    if microcode && m.has_control_ram() {
        let words = read_microcode(m, unit)?;
        load_microcode(m, &words)?;
    }
    m.master_reset();
    boot_disk_load(m, unit, pre)?;
    m.start_at(0o1000);
    Ok(())
}

/// The disk part of `BT` and `LB` for disk unit `unit`, after the master
/// reset and before the start (LBINT: FILEINIT, then BT.GO): the home
/// block, the page of file pointers, and the first page of the pre-boot
/// `pre` at 1000; then the words 36 to 40 (PASSSRC). The co-simulation
/// runs the master reset and the start on both sides (archive/ucode-core/docs/pl-core.md,
/// "Verification", "The device side").
pub fn boot_disk_load(m: &mut impl Processor, unit: u16, pre: PreBoot) -> Result<(), BootError> {
    read_page(m, unit, 0, 1)?;
    if m.bus().0.word(0o1000).get() != HOM {
        read_page(m, unit, 0, 0o10)?;
        if m.bus().0.word(0o1000).get() != HOM {
            return Err(BootError::NoHomeBlock);
        }
    }
    read_pointer(m, unit, 0o1103)?;
    read_pointer(m, unit, pre.pointer())?;
    let d = devregs::DISK;
    m.bus()
        .0
        .set(0o36, W36::wrap(u64::from((d.adapter << 18) | d.base)));
    m.bus().0.set(0o37, W36::wrap(u64::from(unit)));
    m.bus().0.set(0o40, W36::ZERO);
    Ok(())
}

/// Write a tape RH11 register through the I/O bus.
fn twr(m: &mut impl Processor, off: u32, v: u16) {
    let d = devregs::TAPE;
    let a = (d.adapter << 18) | (d.base + off);
    let (mem, io, now) = m.bus();
    io.write(mem, now, a, u64::from(v), 0o177777);
}

fn trd(m: &mut impl Processor, off: u32) -> u16 {
    let d = devregs::TAPE;
    let a = (d.adapter << 18) | (d.base + off);
    let (mem, io, now) = m.bus();
    match io.read(mem, a, now) {
        Reply::Value(v) => v as u16,
        Reply::NoDevice => 0,
    }
}

/// The density and slave word DEN.SLV: 1600 BPI, core dump format
/// (hcore.m80: 2,0), and the transport.
fn den_slv(slave: u16) -> u16 {
    ((t::tc_den::D1600 << t::tc::DEN_LSB) as u16) | (slave & 7)
}

/// One tape command of QTXFR: Unibus address 4000, word count -2000
/// (one page of 512 words), frame count 0, the function, then wait for
/// the formatter. The result has the error registers.
fn tape_op(m: &mut impl Processor, f: u64) -> (u16, u16, u16) {
    twr(m, t::BA, 0o4000);
    twr(m, t::WC, 0o176000);
    twr(m, t::FC, 0);
    twr(m, t::CS1, f as u16);
    wait(m);
    (trd(m, t::CS1), trd(m, t::FS), trd(m, t::ER))
}

/// MTASEQ up to the rewind: map Unibus page 1 to memory page 1, clear the
/// controller, select formatter 0 and the transport, check that it is
/// there, rewind.
fn tape_setup(m: &mut impl Processor, slave: u16) -> Result<(), BootError> {
    let d = devregs::TAPE;
    {
        let (mem, io, now) = m.bus();
        let page1 = (d.adapter << 18) | (uba::PAGE + 1);
        io.write(mem, now, page1, uba::page::W_VAL | 1, 0o177777);
    }
    twr(m, t::CS2, t::cs2::CLR as u16);
    twr(m, t::CS2, 0);
    twr(m, t::TC, den_slv(slave));
    if trd(m, t::FS) & t::fs::DPR as u16 == 0 || trd(m, t::FS) & t::fs::MOL as u16 == 0 {
        return Err(BootError::NoTape);
    }
    wait(m);
    twr(m, t::FC, 0);
    twr(m, t::CS1, t::cs1_cmd::REWIND as u16);
    wait(m);
    Ok(())
}

/// MTARST: controller clear, formatter 0, address and frame count.
fn tape_reset(m: &mut impl Processor) {
    twr(m, t::CS2, t::cs2::CLR as u16);
    twr(m, t::CS2, 0);
    twr(m, t::BA, 0o4000);
    twr(m, t::FC, 0);
}

/// Read the RAM file of the microcode from the first file of the tape on
/// transport `slave`, as `MT` does **[its]** (cmds.m80, MTCMD: MTXFR with
/// READ.TAPE rewinds and reads the first record to 1000; MEM2CRAM with
/// MT.BIT reads each next page with QTXFR, TAPDEV). Each read takes one
/// record of at most 512 words. A frame count error is not fatal
/// (NONFATAL): the 8080 resets the formatter (MTRESET) and goes on.
pub fn read_microcode_tape(m: &mut impl Processor, slave: u16) -> Result<Vec<W36>, BootError> {
    m.master_reset();
    tape_setup(m, slave)?;
    let mut words = Vec::with_capacity(RAM_FILE_WORDS);
    loop {
        let (cs1, fs, er) = tape_op(m, t::cs1_cmd::READF);
        if er & !(t::er::FCE as u16) != 0 || cs1 & t::cs1::MCPE as u16 != 0 {
            return Err(BootError::Tape { cs1, fs, er });
        }
        if er != 0 {
            tape_reset(m);
            twr(m, t::TC, den_slv(slave));
        }
        let page = m.bus().0;
        words.extend((0o1000..0o2000).map(|a| page.word(a)));
        if words.len() >= RAM_FILE_WORDS {
            words.truncate(RAM_FILE_WORDS);
            return Ok(words);
        }
    }
}

/// The `MT` command for transport `slave`: the microcode from the first
/// file, then `MB`.
pub fn boot_tape(m: &mut impl Processor, slave: u16) -> Result<(), BootError> {
    boot_tape_with(m, slave, true)
}

/// `MT` (`microcode`) or `MB` (not `microcode`). If the processor has no
/// control RAM, both are `MB`. `MB` (MBINT): rewind, skip the first file
/// (the microcode; the frame count error at its tape mark is expected),
/// read the first record of the second file (the pre-boot) to 1000 to
/// 1777, pass the controller, the formatter and DEN.SLV in words 36 to 40
/// (PASSSRC), and start at 1000.
pub fn boot_tape_with(
    m: &mut impl Processor,
    slave: u16,
    microcode: bool,
) -> Result<(), BootError> {
    if microcode && m.has_control_ram() {
        let words = read_microcode_tape(m, slave)?;
        load_microcode(m, &words)?;
    }
    m.master_reset();
    tape_setup(m, slave)?;
    let (cs1, fs, er) = tape_op(m, t::cs1_cmd::SPACEF);
    if er & !(t::er::FCE as u16) != 0 || cs1 & t::cs1::MCPE as u16 != 0 {
        return Err(BootError::Tape { cs1, fs, er });
    }
    if er != 0 {
        tape_reset(m);
        twr(m, t::TC, den_slv(slave));
    }
    let (cs1, fs, er) = tape_op(m, t::cs1_cmd::READF);
    if er != 0 || fs & t::fs::ERR as u16 != 0 || cs1 & (t::cs1::TRE | t::cs1::MCPE) as u16 != 0 {
        return Err(BootError::Tape { cs1, fs, er });
    }
    let d = devregs::TAPE;
    m.bus()
        .0
        .set(0o36, W36::wrap(u64::from((d.adapter << 18) | d.base)));
    m.bus().0.set(0o37, W36::ZERO);
    m.bus().0.set(0o40, W36::wrap(u64::from(den_slv(slave))));
    m.start_at(0o1000);
    Ok(())
}
