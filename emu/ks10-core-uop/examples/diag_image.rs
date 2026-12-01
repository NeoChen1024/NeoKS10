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
//! subroutines SUBSM, as `tests/diag.rs` runs it (`How::Subsm`): first the
//! words of SUBSM.SAV, then those of the program, and the line
//!
//! ```text
//! subsm <left half switches> <right half switches>
//! ```
//!
//! with the right half of its line of SMCPU.CMD. Such a program passes
//! when it prints "END PASS n." on the CTY with no error message.
//!
//! Usage: diag_image DIR NAME [--subsm LH] (DIR is KS10_DIAG_DIR, NAME for
//! example DSKAA)

use std::path::PathBuf;

use ks10_machine::diag::run_file;
use ks10_machine::sav;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, name, lh) = match args.as_slice() {
        [dir, name] => (dir, name, None),
        [dir, name, flag, lh] if flag == "--subsm" => (dir, name, Some(lh)),
        _ => {
            eprintln!("usage: diag_image DIR NAME [--subsm LH]");
            std::process::exit(2);
        }
    };
    let dir = PathBuf::from(dir);
    let Some((_, rh, iterations)) = run_file(&dir).into_iter().find(|(n, _, _)| n == name) else {
        eprintln!("diag_image: {name} is not in SMCPU.CMD");
        std::process::exit(2);
    };
    let mut files = vec![name.to_lowercase()];
    if lh.is_some() {
        files.insert(0, "subsm".to_string());
    }
    println!(
        "# {name}: the blocks of the .SAV files {} (examples/diag_image.rs).",
        files.join(", ")
    );
    println!("diag {name} {iterations:o} 30000");
    if let Some(lh) = lh {
        println!("subsm {lh} {rh}");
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
}
