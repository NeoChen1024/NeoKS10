//! The memory image of a DEC diagnostic for the co-simulation of the core
//! (tb/ks10/tb_ks10.cpp, `--diag`; docs/pl-core.md, step R2c). It writes
//! the words of the blocks of the .SAV file of the program, and the
//! iterations of its line of SMCPU.CMD, as `tests/diag.rs` runs it alone
//! (`ks10_machine::diag`, `How::Alone`):
//!
//! ```text
//! diag <name> <iterations> <start>
//! word <address> <value>
//! ```
//!
//! Values are octal. The program passes when its pass count (location
//! 30047, PASCNT) reaches the iterations.
//!
//! With `--subsm LH`, the image is that of a program under the diagnostic
//! subroutines SUBSM, as `tests/diag.rs` runs it on a DEC microcode
//! (`How::Subsm`): first the words of SUBSM.SAV, then those of the
//! program, and the line
//!
//! ```text
//! subsm <left half switches> <right half switches>
//! ```
//!
//! with the right half of its line of SMCPU.CMD. Such a program passes
//! when it prints "END PASS n." on the CTY with no error message, n the
//! iterations.
//!
//! With `--its`, the image is that of the program as `tests/diag.rs` runs
//! it on the ITS microcode (`ks10_machine::diag::how`): alone, under SUBSM
//! with the left half switches of its decision, or DSKCG (`How::Dskcg`)
//! with the word `DSKCG_FIXTURE` after the words of the programs and the
//! line
//!
//! ```text
//! end_pc <PC>
//! ```
//!
//! with `DSKCG_END_PC`: the run ends at the first instruction boundary
//! with that PC.
//!
//! `--rh RH --iterations N` give the right half switches and the
//! iterations (octal, as in SMCPU.CMD) of a program that is not in
//! SMCPU.CMD, for example DSKDA.
//!
//! Usage: diag_image DIR NAME [--subsm LH | --its] [--rh RH --iterations N]
//! (DIR is KS10_DIAG_DIR, NAME for example DSKAA)

use std::path::PathBuf;

use ks10_machine::diag::{DSKCG_END_PC, DSKCG_FIXTURE, How, how, run_file};
use ks10_machine::sav;

fn usage() -> ! {
    eprintln!("usage: diag_image DIR NAME [--subsm LH | --its] [--rh RH --iterations N]");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, name, rest @ ..] = args.as_slice() else {
        usage();
    };
    let (mut lh, mut its, mut rh, mut iterations) = (None, false, None, None);
    let mut k = 0;
    while k < rest.len() {
        match (rest[k].as_str(), rest.get(k + 1)) {
            ("--subsm", Some(v)) => lh = Some(v.clone()),
            ("--rh", Some(v)) => rh = Some(v.clone()),
            ("--iterations", Some(v)) => {
                iterations = Some(u64::from_str_radix(v, 8).unwrap_or_else(|_| usage()).max(1))
            }
            ("--its", _) => {
                its = true;
                k += 1;
                continue;
            }
            _ => usage(),
        }
        k += 2;
    }
    if (lh.is_some() && its) || rh.is_some() != iterations.is_some() {
        usage();
    }
    let dir = PathBuf::from(dir);
    let (rh, iterations) = match (rh, iterations) {
        (Some(r), Some(i)) => (r, i),
        _ => match run_file(&dir).into_iter().find(|(n, _, _)| n == name) {
            Some((_, r, i)) => (r, i),
            None => {
                eprintln!("diag_image: {name} is not in SMCPU.CMD");
                std::process::exit(2);
            }
        },
    };
    let mut end_pc = None;
    let mut fixture = None;
    if its {
        match how(name, "") {
            Some(How::Alone) => {}
            Some(How::Subsm(l)) => lh = Some(l.to_string()),
            Some(How::Dskcg) => {
                lh = Some(ks10_machine::diag::DSKCG_LH.to_string());
                fixture = Some(DSKCG_FIXTURE);
                end_pc = Some(DSKCG_END_PC);
            }
            Some(How::Skip(why)) => {
                eprintln!("diag_image: {name} does not run on the ITS microcode: {why}");
                std::process::exit(2);
            }
            None => {
                eprintln!("diag_image: {name} has no decision for the ITS microcode");
                std::process::exit(2);
            }
        }
    }
    let mut files = vec![name.to_lowercase()];
    if lh.is_some() {
        files.insert(0, "subsm".to_string());
    }
    println!(
        "# {name}: the blocks of the .SAV files {} (examples/diag_image.rs).",
        files.join(", ")
    );
    println!("diag {name} {iterations:o} 30000");
    if let Some(lh) = &lh {
        println!("subsm {lh} {rh}");
    }
    if let Some(pc) = end_pc {
        println!("end_pc {pc:o}");
    }
    for f in &files {
        let path = dir.join(format!("diagnostics..{f}.sav"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| {
            eprintln!("diag_image: {}: {e}", path.display());
            std::process::exit(2);
        });
        let s = sav::parse(&sav::words(&bytes)).unwrap_or_else(|e| {
            eprintln!("diag_image: {}: {e:?}", path.display());
            std::process::exit(2);
        });
        for (addr, ws) in &s.blocks {
            for (k, w) in ws.iter().enumerate() {
                println!("word {:o} {:o}", addr.get() as usize + k, w.get());
            }
        }
    }
    if let Some((a, w)) = fixture {
        println!("word {a:o} {w:o}");
    }
}
