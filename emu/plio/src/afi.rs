//! The width of the HP ports: the 32-bit mode of the AFI.
//!
//! Each HP port (`S_AXI_HP0` to `S_AXI_HP3`) has an AFI in the PS. Bit 0
//! (`32BitEn`) of `AFI_RDCHAN_CTRL` and of `AFI_WRCHAN_CTRL` selects 32-bit
//! data for the read channel and for the write channel; the two channels have
//! separate bits **[manual]** (UG585 v1.7, section 5.3.6, "32-bit Interface
//! Considerations", and Appendix B.4, axi_hp). The registers are at
//! `0xF8008000 + 0x1000 * n`, offsets 0x00 and 0x14 **[manual]** (same
//! appendix). The board does not set them: both read 0 for HP0 after boot
//! **[measured]** (board repository, `docs/pl-interface.md`, section "HP
//! ports").
//!
//! The registers are in the PS: a new bitstream does not change them. A
//! channel goes from 64-bit to 32-bit data, never back. On 2026-11-26, after a
//! run with 32-bit writes on HP0 and a write of 0 to `32BitEn`, the next run with
//! 64-bit writes on HP0 stopped after a few writes: one write command stayed in
//! the AFI (`AFI_WRDEBUG.OutWrCmds` 1), and the PS stopped until a reset. A change
//! of the bit without traffic had no effect **[measured]**
//! (docs/mem-path-experiment.md, M2c). Thus this module only reads the bits: a
//! design with 64-bit data needs `32BitEn` 0, and only a reset of the PS sets it
//! to 0 again.

use std::io;

use crate::mmio::{self, Mapping};

/// Physical address of the AFI registers of HP0.
pub const BASE: u64 = 0xF800_8000;
/// Distance between the register blocks of two ports, in bytes.
pub const STRIDE: usize = 0x1000;
/// Number of HP ports.
pub const PORTS: usize = 4;
/// Offset of `AFI_RDCHAN_CTRL` in the block of a port.
pub const RDCHAN_CTRL: usize = 0x00;
/// Offset of `AFI_WRCHAN_CTRL` in the block of a port.
pub const WRCHAN_CTRL: usize = 0x14;
/// `32BitEn`: 1 for 32-bit data, 0 for 64-bit data.
pub const EN_32BIT: u32 = 1 << 0;

/// A channel of an HP port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Read,
    Write,
}

/// Offset of the control register of `port` and `ch` from [`BASE`].
pub fn ctrl_offset(port: usize, ch: Channel) -> Option<usize> {
    if port >= PORTS {
        return None;
    }
    Some(
        port * STRIDE
            + match ch {
                Channel::Read => RDCHAN_CTRL,
                Channel::Write => WRCHAN_CTRL,
            },
    )
}

fn bad_port(port: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("HP{port}: there are {PORTS} HP ports"),
    )
}

/// The AFI registers of the four HP ports, mapped through `/dev/mem`.
pub struct Afi {
    map: Mapping,
}

impl Afi {
    pub fn open() -> io::Result<Self> {
        Ok(Afi {
            map: mmio::map_phys(BASE, PORTS * STRIDE)?,
        })
    }

    /// `32BitEn` of a channel.
    pub fn is_32bit(&self, port: usize, ch: Channel) -> io::Result<bool> {
        let off = ctrl_offset(port, ch).ok_or_else(|| bad_port(port))?;
        Ok(self.map.read32(off) & EN_32BIT != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets() {
        // The absolute addresses of UG585 v1.7, Appendix B.4: AFI_RDCHAN_CTRL
        // of axi_hp0 to axi_hp3 at 0xF8008000, 0xF8009000, 0xF800A000,
        // 0xF800B000; AFI_WRCHAN_CTRL at 0xF8008014 and so on.
        let abs = |p, ch| BASE + ctrl_offset(p, ch).unwrap() as u64;
        assert_eq!(abs(0, Channel::Read), 0xF800_8000);
        assert_eq!(abs(3, Channel::Read), 0xF800_B000);
        assert_eq!(abs(0, Channel::Write), 0xF800_8014);
        assert_eq!(abs(2, Channel::Write), 0xF800_A014);
        assert_eq!(ctrl_offset(4, Channel::Read), None);
        assert!(ctrl_offset(3, Channel::Write).unwrap() + 4 <= PORTS * STRIDE);
    }
}
