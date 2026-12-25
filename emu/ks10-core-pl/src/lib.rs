//! The pipelined core in the PL as the processor of a machine (docs/core.md,
//! "Step P6").
//!
//! [`Machine`] has a `ks10-core-soft` machine with the devices, the 8080, the
//! timer and the instruction count. The core does the instructions between two
//! events in its place. The core is that of the board, or the Verilator model of
//! the same logic (`tb/core/tb_pl.cpp`): the code is the same.

pub mod machine;
pub mod place;
pub mod state;

pub use machine::{Error, Machine};
