//! The DEC diagnostic magtape DSXLA, made from the files of the
//! diagnostic tape in the order of its directory SMTAPE.MTA, boots with
//! MT and runs the diagnostic magtape monitor SMMAG.

mod common;

use std::path::{Path, PathBuf};

use common::{FILLS, machine};
use ks10_machine::boot;
use pdp10::W36;

/// SIXBIT text of a word, without trailing spaces.
fn sixbit(w: u64) -> String {
    (0..6)
        .map(|k| char::from(((w >> (30 - 6 * k)) & 0o77) as u8 + 0o40))
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// The files of SMTAPE.MTA in order: name and extension, lower case.
fn directory(d: &Path) -> Vec<(String, String)> {
    let bytes = std::fs::read(d.join("diagnostics..smtape.mta")).expect("SMTAPE.MTA");
    let w: Vec<u64> = ks10_machine::sav::words(&bytes)
        .iter()
        .map(|x| x.get())
        .collect();
    let mut files = Vec::new();
    for rec in w.chunks(512) {
        let mut j = 1;
        while j + 2 < rec.len() && (rec[j] >> 30) & 0o77 != 0 {
            files.push((
                sixbit(rec[j]).to_lowercase(),
                sixbit(rec[j + 1] >> 18 << 18).to_lowercase(),
            ));
            j += 3;
        }
    }
    files
}

/// The words of a file that t10backup wrote: 36-bit files as 5 bytes of
/// 7 bits for each word, text files as 7-bit bytes, five to a word.
fn file_words(path: &Path, ext: &str) -> Vec<W36> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    if matches!(ext, "sav" | "exe" | "ram" | "rsq" | "mta" | "rdi") {
        return ks10_machine::sav::words(&bytes);
    }
    bytes
        .chunks(5)
        .map(|c| {
            let mut w = 0u64;
            for k in 0..5 {
                w = w << 7 | u64::from(c.get(k).copied().unwrap_or(0) & 0o177);
            }
            W36::wrap(w << 1)
        })
        .collect()
}

/// A record of the SIMH image, core dump format.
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

/// The tape: each file of the directory in records of 512 words, then a
/// tape mark; two tape marks at the end.
fn make_tape(d: &Path, out: &Path) -> usize {
    let files = directory(d);
    let mut b = Vec::new();
    for (name, ext) in &files {
        let w = file_words(&d.join(format!("diagnostics..{name}.{ext}")), ext);
        for r in w.chunks(512) {
            b.extend(record(r));
        }
        b.extend_from_slice(&[0; 4]);
    }
    b.extend_from_slice(&[0; 4]);
    std::fs::write(out, b).unwrap();
    files.len()
}

/// The tape boots with MT: the microcode SMTAPE.RAM (V117) goes into the
/// control RAM, the read-in bootstrap SMTAPE.RDI loads SMBC2, and SMBC2
/// loads SMMAG. At "SMMAG CMD -", the file name SMCPU.CMD makes SMMAG
/// run that command list from the tape, with the switch "halt on error"
/// (SMMAG.TXT of the KLAD sources, 3.3). SMMAG prints the name of each
/// program when it loads it, and an error halts the run. All programs
/// of the list run up to DSKEB; DSKEB fails its first cache test,
/// "CACHE HITS WHEN MISSES EXPECTED", for the reason of tests/diag.rs:
/// the time base of the model counts instructions.
#[test]
fn smmag_runs_smcpu_from_the_tape() {
    let Some(d) = ks10_machine::diag::dir() else {
        println!("SKIPPED: DSXLA: KS10_DIAG_DIR is not set");
        return;
    };
    let tape = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dsxla.tape");
    let n = make_tape(&d, &tape);
    let mut m = machine(FILLS[0]);
    m.io.tape
        .attach(0, std::fs::File::open(&tape).unwrap(), true);
    boot::boot_tape(&mut m, 0).expect("MT");
    let ram = ks10_machine::sav::words(&std::fs::read(d.join("diagnostics..ks10.ram")).unwrap());
    let v117 = ks10_core_uop::cram::cram_from_ram_file(&ram).unwrap();
    assert_eq!(m.cram(), &v117[..], "the microcode of the tape is KS10.RAM");
    let mut script = ks10_machine::console::Script::default();
    script.answer("SMMAG CMD -", "SMCPU.CMD\r");
    // The run ends at the halt, at LIMIT instructions, or after
    // STALL_CYCLES microcycles without an instruction (as in tests/diag.rs).
    const LIMIT: u64 = 100_000_000;
    const STALL_CYCLES: u64 = 10_000_000;
    let mut last = (u64::MAX, m.cycles);
    while m.instructions < LIMIT && !(m.csl.halt_loop && !m.csl.cont) {
        if m.instructions != last.0 {
            last = (m.instructions, m.cycles);
            script.tick(m.now(), &mut m.cty);
        }
        if m.cycles - last.1 >= STALL_CYCLES {
            break;
        }
        let limit = script.due(&m.cty).unwrap_or(u64::MAX).min(LIMIT);
        m.step_idle(limit).expect("a step");
    }
    let out: String = m
        .cty
        .output
        .iter()
        .map(|&c| char::from(c & 0o177))
        .collect();
    let out = out.replace('\r', "");
    println!(
        "{n} files on the tape; {} instructions\n{out}",
        m.instructions
    );
    assert!(
        m.cycles - last.1 < STALL_CYCLES,
        "no instruction for {STALL_CYCLES} microcycles, at {:04o}",
        m.upc
    );
    assert!(out.contains("SMMAG [DSQDE]"), "no SMMAG");
    // The programs of SMCPU.CMD in order, each as SMMAG loads it.
    let mut at = 0;
    for (name, _, _) in ks10_machine::diag::run_file(&d) {
        let key = format!("{name}. ");
        let k = out[at..]
            .find(&key)
            .unwrap_or_else(|| panic!("SMMAG did not load {name}"));
        at += k + key.len();
        if name == "DSKEB" {
            break;
        }
    }
    let eb = out.find("DSKEB. ").unwrap();
    assert!(!out[..eb].contains("ERROR"), "an error before DSKEB");
    let rest = &out[eb..];
    assert!(
        rest.contains("PHYSICAL EXEC CACHE CHECK"),
        "the error of DSKEB"
    );
    assert!(rest.contains("CACHE HITS WHEN MISSES EXPECTED"));
    assert!(rest.contains("? ERROR HALT"), "the halt on error");
}
