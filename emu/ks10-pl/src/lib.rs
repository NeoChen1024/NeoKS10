//! The driver of the first core in the PL (block `ks10` of
//! spec/regmap.toml, version 4), and the check of the core against the
//! microcode-level model (docs/pl-core.md, step R1c). The same code runs
//! on the board (`plio::board::RegWindow`), on the Verilator model of the
//! system `ks10_sys` (`plio::sim::PipeRegs`), and on a model of the block
//! in the unit tests ([`fake::FakeKs10`]).
//!
//! - [`regs`]: the forms of the values of the block.
//! - [`core`]: the driver: run control, ports, the read of the state.
//! - [`lockstep`]: the comparison of the core with the model.
//! - [`session`]: the cases in sequence from one power on.
//! - [`fake`]: the model of the block for tests and `ks10-pl dry-run`.

pub mod core;
pub mod fake;
pub mod lockstep;
pub mod regs;
pub mod session;
