//! The boot commands load the control RAM, as the 8080 does: `BT` from
//! the file of pointer word 2 of the front-end file system of a disk,
//! `MT` from the first file of a tape (docs/microcode-model.md, "DEC
//! microcode"; cmds.m80, BTCMD, MTCMD, MEM2CRAM). `LB` and `MB` keep the
//! control RAM.
//!
//! The disk and the tape are made by the test. Each microcode is the ITS
//! microcode with a mark at an address that the ITS microcode does not
//! use, so the test sees where the control RAM came from and the microcode
//! still runs. Each pre-boot is two instructions that put a number into
//! AC 1. A test with the DEC microcode V117 needs `KS10_DIAG_DIR`.

mod common;

use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;

use common::{FILLS, machine};
use ks10_core_uop::cram::{self, CRAM_WORDS, Microword};
use ks10_core_uop::machine::Machine;
use ks10_machine::boot::{self, BootError, PreBoot, Processor};
use ks10_machine::devregs::rp06;
use pdp10::W36;

/// SIXBIT /HOM/ (cmds.m80, HOMEWD).
const HOM: u64 = 0o505755_000000;

/// A disk pointer: the cylinder in bits 0 to 11, the track and the sector
/// in bits 20 to 35 as the drive register DA takes them (cmds.m80,
/// BLKRDR).
fn pointer(cyl: u64, track: u64, sector: u64) -> W36 {
    W36::wrap((cyl << 24) | (track << 8) | sector)
}

/// The first unused address of the ITS microcode.
fn unused() -> usize {
    (0..CRAM_WORDS)
        .find(|a| {
            ks10_core_uop::ucode::CRAM
                .iter()
                .all(|w| usize::from(w.0) != *a)
        })
        .unwrap()
}

/// The ITS microcode with `mark` at an unused address, as a RAM file.
fn marked(mark: u128) -> (Vec<Microword>, Vec<W36>) {
    let mut c = machine(FILLS[0]).cram().to_vec();
    c[unused()] = Microword::from_bits(mark & cram::ram_mask());
    let words = cram::ram_file_of(&c);
    (c, words)
}

/// A pre-boot page: MOVEI 1,n at 1000 and JRST 1001 at 1001.
fn preboot(n: u64) -> Vec<W36> {
    let mut p = vec![W36::ZERO; 0o1000];
    p[0] = W36::wrap((0o201040 << 18) | n);
    p[1] = W36::wrap((0o254000 << 18) | 0o1001);
    p
}

fn tmp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// An RP06 image with a front-end file system: the home block in block
/// 1, the page of pointers at cylinder 0 track 1, the microcode at
/// cylinder 1, the monitor pre-boot at cylinder 2 and the diagnostic
/// pre-boot at cylinder 3. Words are 8 bytes, little-endian.
fn disk(name: &str, ram_file: &[W36]) -> (PathBuf, std::fs::File) {
    let path = tmp(name);
    let mut f = std::fs::File::create(&path).unwrap();
    f.set_len(ks10_machine::rh11::IMAGE_BYTES).unwrap();
    let mut put = |cyl: u32, track: u32, sector: u32, words: &[W36]| {
        let s = (cyl * rp06::TRACKS + track) * rp06::SECTORS + sector;
        let at = u64::from(s) * u64::from(rp06::WORDS_PER_SECTOR) * 8;
        f.seek(SeekFrom::Start(at)).unwrap();
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.get().to_le_bytes()).collect();
        f.write_all(&bytes).unwrap();
    };
    let mut home = vec![W36::ZERO; 0o200];
    home[0] = W36::wrap(HOM);
    home[0o103] = pointer(0, 1, 0);
    put(0, 0, 1, &home);
    let mut ptrs = vec![W36::ZERO; 0o1000];
    ptrs[2] = pointer(1, 0, 0);
    ptrs[4] = pointer(2, 0, 0);
    ptrs[6] = pointer(3, 0, 0);
    put(0, 1, 0, &ptrs);
    put(1, 0, 0, ram_file);
    put(2, 0, 0, &preboot(0o111));
    put(3, 0, 0, &preboot(0o222));
    drop(f);
    let f = std::fs::OpenOptions::new().read(true).open(&path).unwrap();
    (path, f)
}

/// A record of the SIMH tape image: the length before and after the
/// frames. Each word is five frames in the core dump format: bits 0 to
/// 31 in four bytes, bits 32 to 35 in the low half of the fifth.
fn record(words: &[W36]) -> Vec<u8> {
    let mut frames = Vec::new();
    for w in words {
        let v = w.get();
        frames.extend_from_slice(&[
            (v >> 28) as u8,
            (v >> 20) as u8,
            (v >> 12) as u8,
            (v >> 4) as u8,
        ]);
        frames.push((v & 0o17) as u8);
    }
    let n = (frames.len() as u32).to_le_bytes();
    let mut b = n.to_vec();
    b.extend_from_slice(&frames);
    if frames.len() % 2 == 1 {
        b.push(0);
    }
    b.extend_from_slice(&n);
    b
}

/// A tape: the RAM file in records of 512 words, a tape mark, the
/// pre-boot in one record, two tape marks.
fn tape(name: &str, ram_file: &[W36]) -> (PathBuf, std::fs::File) {
    let path = tmp(name);
    let mut b = Vec::new();
    for page in ram_file.chunks(0o1000) {
        b.extend(record(page));
    }
    b.extend_from_slice(&[0; 4]);
    b.extend(record(&preboot(0o333)));
    b.extend_from_slice(&[0; 8]);
    std::fs::write(&path, b).unwrap();
    let f = std::fs::File::open(&path).unwrap();
    (path, f)
}

/// Run the model until AC 1 is not 0, at most 100 instructions.
fn ac1(m: &mut Machine) -> u64 {
    let start = m.instructions;
    while m.ac(1) == W36::ZERO && m.instructions - start < 100 {
        m.step().expect("a step");
    }
    m.ac(1).get()
}

#[test]
fn bt_loads_the_microcode_of_the_disk_and_lb_keeps_the_control_ram() {
    let (want, words) = marked(0o1234);
    let (path, f) = disk("boot-bt.dsk", &words);
    let mut m = machine(FILLS[0]);
    m.io.disk.attach(0, f, true);
    boot::boot_disk(&mut m, 0).expect("BT");
    assert_eq!(m.cram(), &want[..]);
    assert!(m.its_microcode());
    assert_eq!(ac1(&mut m), 0o111);

    // LB with the diagnostic pre-boot (`LB 1`): the control RAM stays.
    let mut m = machine(FILLS[0]);
    let before = m.cram().to_vec();
    m.io.disk
        .attach(0, std::fs::File::open(&path).unwrap(), true);
    boot::boot_disk_with(&mut m, 0, false, PreBoot::Diagnostic).expect("LB 1");
    assert_eq!(m.cram(), &before[..]);
    assert_eq!(ac1(&mut m), 0o222);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_microcode_file_of_zero_words_is_not_loaded() {
    let (path, f) = disk("boot-zero.dsk", &vec![W36::ZERO; boot::RAM_FILE_WORDS]);
    let mut m = machine(FILLS[0]);
    let before = m.cram().to_vec();
    m.io.disk.attach(0, f, true);
    assert_eq!(boot::boot_disk(&mut m, 0), Err(BootError::NoMicrocode));
    assert_eq!(m.cram(), &before[..]);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn mt_loads_the_microcode_of_the_tape_and_mb_keeps_the_control_ram() {
    let (want, words) = marked(0o4321);
    let (path, f) = tape("boot-mt.tape", &words);
    let mut m = machine(FILLS[0]);
    m.io.tape.attach(1, f, true);
    boot::boot_tape(&mut m, 1).expect("MT");
    assert_eq!(m.cram(), &want[..]);
    assert_eq!(ac1(&mut m), 0o333);

    let mut m = machine(FILLS[0]);
    let before = m.cram().to_vec();
    m.io.tape
        .attach(1, std::fs::File::open(&path).unwrap(), true);
    boot::boot_tape_with(&mut m, 1, false).expect("MB");
    assert_eq!(m.cram(), &before[..]);
    assert_eq!(ac1(&mut m), 0o333);
    let _ = std::fs::remove_file(&path);
}

/// The DEC microcode V117 from a disk and from a tape: the control RAM
/// has it, and the pre-boot runs on it.
#[test]
fn bt_and_mt_load_the_dec_microcode() {
    let Some(d) = ks10_machine::diag::dir() else {
        println!("SKIPPED: DEC microcode: KS10_DIAG_DIR is not set");
        return;
    };
    let bytes = std::fs::read(d.join("diagnostics..ks10.ram")).expect("KS10.RAM");
    let words = ks10_machine::sav::words(&bytes);
    let want = cram::cram_from_ram_file(&words).expect("KS10.RAM");

    let (path, f) = disk("boot-dec.dsk", &words);
    let mut m = machine(FILLS[0]);
    m.io.disk.attach(0, f, true);
    boot::boot_disk(&mut m, 0).expect("BT");
    assert_eq!(m.cram(), &want[..]);
    assert!(!m.its_microcode());
    assert_eq!(ac1(&mut m), 0o111);
    let _ = std::fs::remove_file(&path);

    let (path, f) = tape("boot-dec.tape", &words);
    let mut m = machine(FILLS[0]);
    m.io.tape.attach(0, f, true);
    boot::boot_tape(&mut m, 0).expect("MT");
    assert_eq!(m.cram(), &want[..]);
    assert_eq!(ac1(&mut m), 0o333);
    let _ = std::fs::remove_file(&path);
}

/// The software processor has no control RAM: `BT` and `MT` do not read
/// the microcode, so an empty microcode file is no error there.
#[test]
fn the_software_processor_skips_the_microcode() {
    let (path, f) = disk("boot-soft.dsk", &vec![W36::ZERO; boot::RAM_FILE_WORDS]);
    let mut m = ks10_core_soft::Machine::new();
    assert!(!m.has_control_ram());
    m.io.disk.attach(0, f, true);
    boot::boot_disk(&mut m, 0).expect("BT on the software processor");
    let _ = std::fs::remove_file(&path);
}
