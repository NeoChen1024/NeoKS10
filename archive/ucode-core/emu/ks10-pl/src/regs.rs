//! The forms of the values of block `ks10` (spec/regmap.toml, version 7):
//! words of 36 and 40 bits in two registers, microwords in four, and the
//! fields of STATUS. The offsets and fields come from `plio::regmap::ks10`.

use ks10_core_uop::alu::W40;
use pdp10::W36;
use plio::regmap::ks10 as rm;

/// A 36-bit word as the pair _LO, _HI (note "Words of 36 bits").
pub fn split36(w: W36) -> (u32, u32) {
    (w.get() as u32, (w.get() >> 32) as u32)
}

/// The word of a pair _LO, _HI; bits above bit 3 of _HI do not count.
pub fn join36(lo: u32, hi: u32) -> W36 {
    W36::wrap(u64::from(hi & 0xF) << 32 | u64::from(lo))
}

/// A 40-bit value of ALU_REGS as two words.
pub fn split40(v: W40) -> (u32, u32) {
    (v.get() as u32, (v.get() >> 32) as u32)
}

/// The 40-bit value of two words of ALU_REGS.
pub fn join40(lo: u32, hi: u32) -> W40 {
    W40::wrap(u64::from(hi & 0xFF) << 32 | u64::from(lo))
}

/// A 108-bit microword (bit 0 of MICRO in bit 107) as the four words of
/// CRAM.
pub fn split_cram(bits: u128) -> [u32; 4] {
    [
        bits as u32,
        (bits >> 32) as u32,
        (bits >> 64) as u32,
        (bits >> 96) as u32 & 0xFFF,
    ]
}

/// The microword of four words of CRAM.
pub fn join_cram(w: [u32; 4]) -> u128 {
    u128::from(w[0])
        | u128::from(w[1]) << 32
        | u128::from(w[2]) << 64
        | u128::from(w[3] & 0xFFF) << 96
}

/// The fields of STATUS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    pub halt_loop: bool,
    pub bad_write: bool,
    pub fresh: bool,
    /// An I/O cycle waits for the answer of the PS (IO_REPLY).
    pub io_wait: bool,
    /// A device stop waits for the answer of the PS (DEV_REPLY).
    pub dev_wait: bool,
    pub cause: u32,
}

impl Status {
    /// The fields of a value of STATUS.
    pub fn decode(v: u32) -> Self {
        use rm::status as s;
        Status {
            running: s::RUNNING.get(v) != 0,
            halt_loop: s::HALT_LOOP.get(v) != 0,
            bad_write: s::BAD_WRITE.get(v) != 0,
            fresh: s::FRESH.get(v) != 0,
            io_wait: s::IO_WAIT.get(v) != 0,
            dev_wait: s::DEV_WAIT.get(v) != 0,
            cause: s::CAUSE.get(v),
        }
    }

    /// The core waits for the PS: an I/O cycle or a device stop.
    pub fn waits(&self) -> bool {
        self.io_wait || self.dev_wait
    }
}

/// A cause of STATUS.CAUSE that is an I/O cycle: it waits for IO_REPLY.
pub fn io_cause(c: u32) -> bool {
    use rm::status::cause as c_;
    matches!(c, c_::IO_READ | c_::IO_WRITE | c_::WRU | c_::VECTOR)
}

/// A cause of STATUS.CAUSE that is a device stop: it waits for DEV_REPLY.
pub fn device_cause(c: u32) -> bool {
    use rm::status::cause as c_;
    matches!(c, c_::DOORBELL | c_::DEADLINE | c_::CTY)
}

/// The name of a value of STATUS.CAUSE.
pub fn cause_name(c: u32) -> &'static str {
    use rm::status::cause as c_;
    match c {
        c_::NONE => "NONE",
        c_::IO_READ => "IO_READ",
        c_::IO_WRITE => "IO_WRITE",
        c_::WRU => "WRU",
        c_::VECTOR => "VECTOR",
        c_::HALT => "HALT",
        c_::OPERATOR => "OPERATOR",
        c_::STEP => "STEP",
        c_::LIMIT => "LIMIT",
        c_::DEADLINE => "DEADLINE",
        c_::DOORBELL => "DOORBELL",
        c_::CTY => "CTY",
        _ => "another cause",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The values are read by hand from spec/regmap.toml (block ks10,
    // version 7) and from rtl/gen/ks10_cram.mem.
    #[test]
    fn register_map() {
        assert_eq!(rm::ID_VALUE, 0x4B53_3130);
        assert_eq!(rm::VERSION_VALUE, 7);
        assert_eq!(rm::TICK_MODE.offset, 0x01C);
        assert_eq!(rm::tick_mode::mode::DEVICE, 1);
        assert_eq!(rm::tick_mode::mode::WALL, 2);
        assert_eq!(rm::MSEC.offset, 0x104);
        assert_eq!(rm::MSEC_REM.offset, 0x108);
        assert_eq!(rm::TIME_REM.offset, 0x10C);
        assert_eq!(rm::TIME_LO.offset, 0x110);
        assert_eq!(rm::TIME_HI.offset, 0x114);
        assert_eq!(rm::INC_Q.offset, 0x118);
        assert_eq!(rm::INC_RD.offset, 0x11C);
        assert_eq!(rm::inc_rd::D.mask(), 0xFFFF_0000);
        assert_eq!(rm::INC_A.offset, 0x120);
        assert_eq!(rm::INC_B.offset, 0x124);
        assert_eq!(rm::INC_M.offset, 0x128);
        assert_eq!(rm::CTRL.offset, 0x010);
        assert_eq!(rm::ctrl::STEP.mask(), 1 << 2);
        assert_eq!(rm::ctrl::MASTER_RESET.mask(), 1 << 3);
        assert_eq!(rm::ctrl::TICK.mask(), 1 << 5);
        assert_eq!(rm::ctrl::HALT_NOW.mask(), 1 << 6);
        assert_eq!(rm::STATUS.offset, 0x040);
        assert_eq!(rm::status::cause::LIMIT, 16);
        assert_eq!(rm::status::cause::IO_READ, 1);
        assert_eq!(rm::status::cause::VECTOR, 4);
        assert_eq!(rm::status::cause::DEADLINE, 5);
        assert_eq!(rm::status::cause::DOORBELL, 6);
        assert_eq!(rm::status::cause::CTY, 7);
        assert_eq!(rm::status::IO_WAIT.mask(), 1 << 6);
        assert_eq!(rm::status::DEV_WAIT.mask(), 1 << 7);
        assert_eq!(rm::STOP_TIME_LO.offset, 0x044);
        assert_eq!(rm::STOP_TIME_HI.offset, 0x048);
        assert_eq!(rm::BUS_REQ.offset, 0x068);
        assert_eq!(rm::DEV_REPLY.offset, 0x06C);
        assert_eq!(rm::dev_reply::INT10.mask(), 1);
        assert_eq!(rm::DEADLINE_LO.offset, 0x080);
        assert_eq!(rm::DEADLINE_HI.offset, 0x084);
        assert_eq!(rm::DEADLINE_LO.reset, 0xFFFF_FFFF);
        assert_eq!(rm::CTY_WATCH.offset, 0x0B0);
        assert_eq!(rm::cty_watch::ENABLE.mask(), 1 << 31);
        assert_eq!(rm::cty_watch::ADDRESS.mask(), 0x3F_FFFF);
        assert_eq!(rm::IO_REQUEST.offset, 0x054);
        assert_eq!(rm::IO_DATA_HI.offset, 0x05C);
        assert_eq!(rm::IO_REPLY_LO.offset, 0x060);
        assert_eq!(rm::IO_REPLY_HI.offset, 0x064);
        assert_eq!(rm::io_reply_hi::LATCH.mask(), 1 << 4);
        assert_eq!(rm::io_request::WRITE.mask(), 1 << 26);
        assert_eq!(rm::S_BUS.offset, 0x350);
        assert_eq!(rm::S_UPC.offset, 0x300);
        assert_eq!(rm::S_LATCHES.offset, 0x34C);
        assert_eq!(rm::ALU_REGS.offset, 0x400);
        assert_eq!(rm::STACK.offset, 0x500);
        assert_eq!(rm::PAGE_TABLE.offset, 0x800);
        assert_eq!(rm::PAGE_TABLE.depth, 512);
        assert_eq!(rm::GUEST.offset, 0x80000);
        assert_eq!(rm::GUEST.depth, 131072);
        assert_eq!(rm::MEM_WORDS.reset, 65536);
    }

    // The reset values of the time base registers are the increments of
    // the model's default (docs/pl-core.md, decision 62), so that
    // spec/regmap.toml has no value by hand: TICK_MODE DEVICE, and Q, R,
    // D, A, B and M of `Increment::default()`.
    #[test]
    fn time_base_reset_values() {
        let inc = ks10_machine::time::Increment::default();
        let (q, r, d) = inc.ns_parts();
        let (a, b, m) = inc.msec_parts();
        assert_eq!(
            rm::tick_mode::MODE.get(rm::TICK_MODE.reset),
            rm::tick_mode::mode::DEVICE
        );
        assert_eq!(u64::from(rm::inc_q::Q.get(rm::INC_Q.reset)), q);
        assert_eq!(u64::from(rm::inc_rd::R.get(rm::INC_RD.reset)), r);
        assert_eq!(u64::from(rm::inc_rd::D.get(rm::INC_RD.reset)), d);
        assert_eq!(u64::from(rm::inc_a::A.get(rm::INC_A.reset)), a);
        assert_eq!(u64::from(rm::inc_b::B.get(rm::INC_B.reset)), b);
        assert_eq!(u64::from(rm::inc_m::M.get(rm::INC_M.reset)), m);
        for reg in [
            rm::MSEC,
            rm::MSEC_REM,
            rm::TIME_REM,
            rm::TIME_LO,
            rm::TIME_HI,
        ] {
            assert_eq!(reg.reset, 0);
        }
    }

    #[test]
    fn status_fields() {
        // RUNNING, FRESH, CAUSE HALT (11).
        let s = Status::decode(1 | 1 << 5 | 11 << 8);
        assert!(s.running && s.fresh && !s.halt_loop && !s.bad_write && !s.waits());
        assert!(Status::decode(1 << 6).io_wait && Status::decode(1 << 6).waits());
        assert!(Status::decode(1 << 7).dev_wait && Status::decode(1 << 7).waits());
        assert!(io_cause(2) && io_cause(3) && !io_cause(11) && !io_cause(5));
        assert!(device_cause(5) && device_cause(6) && device_cause(7) && !device_cause(4));
        assert_eq!(s.cause, 11);
        assert!(Status::decode(rm::STATUS.reset).fresh);
    }

    #[test]
    fn words() {
        let w = W36::wrap(0o777_123_456_701);
        let (lo, hi) = split36(w);
        assert_eq!((lo, hi), (0o777_123_456_701u64 as u32, 0xF));
        assert_eq!(join36(lo, hi | 0xF0), w);
        let v = W40::wrap(0xA5_1234_5678);
        assert_eq!(split40(v), (0x1234_5678, 0xA5));
        assert_eq!(join40(0x1234_5678, 0x1A5), v);
        // The first line of rtl/gen/ks10_cram.mem (word 0): 27 hex digits,
        // split by hand into groups of 8 from the right.
        let bits = u128::from_str_radix("0027f900a8fc8071c000001ffff", 16).unwrap();
        let s = split_cram(bits);
        assert_eq!(s, [0x0001_ffff, 0xc807_1c00, 0x7f90_0a8f, 0x002]);
        assert_eq!(join_cram(s), bits);
    }
}
