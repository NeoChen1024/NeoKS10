//! The driver of the first core in the PL (block `ks10` of
//! spec/regmap.toml, version 7), and the check of the core against the
//! microcode-level model (docs/pl-core.md, steps R1c to R2f). The same code runs
//! on the board (`plio::board::RegWindow`), on the Verilator model of the
//! system `ks10_sys` (`plio::sim::PipeRegs`), and on a model of the block
//! in the unit tests ([`fake::FakeKs10`]).
//!
//! - [`regs`]: the forms of the values of the block.
//! - [`core`]: the driver: run control, ports, the read of the state.
//! - [`lockstep`]: the comparison of the core with the model.
//! - [`psbus`]: the devices of the PS, which answer the I/O cycles of the
//!   core with `ks10_machine::bus`.
//! - [`service`]: the stop service of the PS: the I/O stops and the device
//!   stops (decision 56).
//! - [`session`]: the cases in sequence from one power on.
//! - [`diag`]: the lockstep mode, DEC diagnostics in sequence from one
//!   power on (decision 56).
//! - [`fake`]: the model of the block for tests and `ks10-pl dry-run`.

pub mod core;
pub mod diag;
pub mod fake;
pub mod lockstep;
pub mod psbus;
pub mod regs;
pub mod service;
pub mod session;
