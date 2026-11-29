//! The single-instruction cases of `tests/instructions.rs` for the
//! co-simulation of the first core (tb/ks10, docs/pl-core.md, step R1).
//! The list is the one of `tests/common/cases.rs`; this program writes it
//! as text on standard output, with the values in octal:
//!
//! ```text
//! haltlp <address of the tag HALTLP>
//! pc <the 2901 register A/PC>
//! code <the address of the instruction>
//! e <the address of the two operand words>
//! fill <a fill of the tests>
//! case <instruction> <AC 0> ... <AC 17> <word at E> <word at E+1> <flags> <name>
//! ```
//!
//! The flags have the form of the left half of a PC word
//! (`record::flag_half`), the form of `ks10_uop_set_flags`.

#[path = "../tests/common/mod.rs"]
mod common;

use common::cases::{CODE, E, all_cases};
use ks10_core_uop::record;

fn main() {
    let haltlp = common::label("HALTLP");
    let pc = common::symbol("A", "PC");
    println!("# The cases of emu/ks10-core-uop/tests/common/cases.rs (examples/cosim_cases.rs).");
    println!("haltlp {haltlp:o}");
    println!("pc {pc:o}");
    println!("code {CODE:o}");
    println!("e {E:o}");
    for fill in common::FILLS {
        println!("fill {:o}", fill.get());
    }
    for c in all_cases() {
        let flags = record::flag_half(common::pc_flags(c.flags)).get();
        let mut line = format!("case {:o}", c.inst);
        for a in c.ac {
            line += &format!(" {a:o}");
        }
        line += &format!(" {:o} {:o} {flags:o} {}", c.mem[0], c.mem[1], c.name);
        println!("{line}");
    }
}
