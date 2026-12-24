//! Writes a control RAM of a file of the host (a MICRO listing, a MICRO
//! load file or a RAM file, `cram::cram_from_file`) in the form of
//! `rtl/gen/ks10_cram.mem` on standard output: one line of 27 hexadecimal
//! digits for each of the 2048 words. `tb_ks10 --load-cram` and
//! `tb_ks10 --long-words` read this form (docs/pl-core.md, decision 26).
//!
//! ```text
//! cargo run --example cram_mem -- FILE > cram.mem
//! ```

use std::io::Write;

use ks10_core_uop::cram;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: cram_mem FILE");
        std::process::exit(2);
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cram_mem: {path}: {e}");
            std::process::exit(1);
        }
    };
    let (words, form) = match cram::cram_from_file(&bytes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("cram_mem: {path}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("cram_mem: {path}: {form}, {} words", words.len());
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for w in &words {
        if writeln!(out, "{:027x}", w.bits()).is_err() {
            std::process::exit(1);
        }
    }
}
