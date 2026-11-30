//! The KS10 machine around the processor (docs/machine.md). A processor
//! crate (`ks10-core-soft`, `ks10-core-uop`) owns the memory and an
//! [`unibus::Io`], and uses this crate for them.
//!
//! - [`unibus`]: the I/O bus, the adapters; [`rh11`]: the disk; [`tm03`]:
//!   the tape; [`dz11`]: the terminal multiplexer; [`ch11`]: the Chaosnet
//!   interface; [`imp`]: the IMP interface.
//! - [`devregs`]: the device registers, generated from spec/devices.toml.
//! - [`console`]: the 8080 console words.
//! - [`boot`]: the 8080 boot commands.
//! - [`bus`]: the answers to the I/O cycles of the processor, in
//!   microcycles.
//! - [`sav`]: the SAV loader for stand-alone programs; [`diag`]: the run
//!   file of the DEC diagnostics.
//! - [`time`]: the time base, `time_ns` and the MSEC counter. The device
//!   times of this crate are in ns of it.

pub mod boot;
pub mod bus;

/// A `[u64; 64]` as a sequence in the serialized form (serde has arrays
/// of up to 32 values).
mod array64 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(a: &[u64; 64], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(a.iter())
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<[u64; 64], D::Error> {
        let v = Vec::<u64>::deserialize(d)?;
        let n = v.len();
        v.try_into()
            .map_err(|_| serde::de::Error::custom(format!("{n} values, 64 expected")))
    }
}
pub mod ch11;
pub mod console;
pub mod debug;
#[rustfmt::skip]
pub mod devregs;
pub mod diag;
pub mod dz11;
pub mod ecc;
pub mod imp;
pub mod memory;
pub mod rh11;
pub mod sav;
#[rustfmt::skip]
pub mod state;
pub mod time;
pub mod tm03;
pub mod unibus;

/// Words of memory: 512 Ki (docs/machine.md, "Configuration", `TSYSM`).
pub const MEMORY_WORDS: usize = 512 * 1024;

/// The default rate of the software processor (`ks10-core-soft`,
/// `Timer::per_ms`): completed instructions in one millisecond of its time
/// base **[estimate]**: 1 µs for each instruction (docs/time.md, "The
/// software processor"). The microcode-level model counts device time in
/// microcycles instead ([`time`]).
pub const INSTRUCTIONS_PER_MS: u64 = 1000;

/// The MSEC counter of the software processor (DPMC E181, E189, E180) at
/// instruction `now`, for a tick at `last_tick` and `per_ms` instructions
/// in each millisecond: it counts 2^12 units in each millisecond of the
/// time base, and stays below 2^12 until the next tick. The
/// microcode-level model has the counter of [`time::TimeBase`].
pub fn msec_count(now: u64, last_tick: u64, per_ms: u64) -> u64 {
    let k = now.saturating_sub(last_tick).min(per_ms - 1);
    (k << 12) / per_ms
}
