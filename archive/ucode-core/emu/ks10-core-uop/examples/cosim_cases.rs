//! The single-instruction cases of `tests/instructions.rs` for the
//! co-simulation of the first core (tb/ks10, docs/pl-core.md, step R1).
//! The list is the one of `ks10_core_uop::cases`; this program writes it
//! as text on standard output, with the values in octal:
//!
//! ```text
//! haltlp <address of the tag HALTLP>
//! haltlp_word <the word of the ITS microcode at HALTLP, 27 hexadecimal digits>
//! pc <the 2901 register A/PC>
//! code <the address of the instruction>
//! e <the address of the two operand words>
//! fill <a fill of the tests>
//! case <instruction> <AC 0> ... <AC 17> <word at E> <word at E+1> <flags> <name>
//! prog <start> <flags> <halt> <name>
//! word <address> <value>
//! check <address> ...
//! ```
//!
//! A `prog` line starts a program case (`cases::programs`); the `word` and
//! `check` lines after it belong to it. A `reset_case` line has the form of
//! a `case` line: the case runs after the master reset of decision 37 of
//! docs/pl-core.md and the run to the halt loop.
//!
//! The flags have the form of the left half of a PC word
//! (`record::flag_half`), the form of `ks10_uop_set_flags`.
//!
//! Without an argument, the cases are `all_cases` and `cosim_only_cases`,
//! the doorbell case of `scope_cases` (a `reset_case` line), and the
//! programs of `programs` and `device_programs` (step R2e2: only the
//! co-simulation runs the device programs before step R2e3).
//! With `--not-run`, they are `not_run_cases`: each of them must end as
//! NOT RUN, and the testbench must fail.

use ks10_core_uop::cases::{
    self, CODE, E, FILLS, all_cases, cosim_only_cases, device_programs, not_run_cases, programs,
    scope_cases,
};
use ks10_core_uop::{record, ucode};
use pdp10::Half;

fn main() {
    let not_run = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--not-run") => true,
        Some(a) => {
            eprintln!("cosim_cases: unknown argument {a}; usage: cosim_cases [--not-run]");
            std::process::exit(2);
        }
    };
    let cases = if not_run {
        not_run_cases()
    } else {
        let mut v = all_cases();
        v.extend(cosim_only_cases());
        v
    };
    let haltlp = cases::label("HALTLP");
    let pc = cases::symbol("A", "PC");
    println!("# The cases of emu/ks10-core-uop/src/cases.rs (examples/cosim_cases.rs).");
    println!("haltlp {haltlp:o}");
    // The form of rtl/gen/ks10_cram.mem: `tb_ks10 --load-cram` compares
    // the loaded word at HALTLP with it.
    let word = ucode::CRAM
        .iter()
        .find(|(a, _)| *a == haltlp)
        .map(|(_, w)| *w)
        .expect("a word at HALTLP");
    println!("haltlp_word {word:027x}");
    println!("pc {pc:o}");
    println!("code {CODE:o}");
    println!("e {E:o}");
    for fill in FILLS {
        println!("fill {:o}", fill.get());
    }
    let line = |key: &str, c: &cases::Case| {
        let flags = record::flag_half(record::flags_of_half(Half::wrap(u64::from(c.flags)))).get();
        let mut line = format!("{key} {:o}", c.inst);
        for a in c.ac {
            line += &format!(" {a:o}");
        }
        line += &format!(" {:o} {:o} {flags:o} {}", c.mem[0], c.mem[1], c.name);
        println!("{line}");
    };
    for c in &cases {
        line("case", c);
    }
    if not_run {
        return;
    }
    for c in &scope_cases() {
        line("reset_case", c);
    }
    for p in programs().into_iter().chain(device_programs()) {
        let flags = record::flag_half(record::flags_of_half(Half::wrap(u64::from(p.flags)))).get();
        println!("prog {:o} {flags:o} {:o} {}", p.start, p.halt, p.name);
        for (a, w) in p.words {
            println!("word {a:o} {w:o}");
        }
        let check: Vec<String> = p.check.iter().map(|a| format!("{a:o}")).collect();
        println!("check {}", check.join(" "));
    }
}
