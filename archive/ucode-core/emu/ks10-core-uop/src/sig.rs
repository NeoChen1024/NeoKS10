//! The signature of the microcycles (docs/pl-core.md, decision 23): a
//! CRC-32C over a packed record of each microcycle, from power on. The
//! table `signature` of spec/capi.toml defines the fields and their order
//! ([`crate::sig_layout`]); `rtl/gen/ks10_sig_pkg.sv` is the same function
//! for the logic.

pub use crate::sig_layout::{SIG_BITS, SIG_FIELDS, SIG_POLY};
use crate::ucycle::UCycle;

/// The bytes of the packed record.
pub const SIG_BYTES: usize = SIG_BITS as usize / 8;

/// The reflected CRC with [`SIG_POLY`] over `bytes`, from the register
/// value `s`, least significant bit of each byte first, without an
/// inversion.
pub fn crc32c_update(mut s: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        s ^= u32::from(b);
        for _ in 0..8 {
            s = if s & 1 != 0 {
                (s >> 1) ^ SIG_POLY
            } else {
                s >> 1
            };
        }
    }
    s
}

/// The packed record of `u`: field k of [`SIG_FIELDS`] after the fields
/// before it, the first at bit 0; byte k holds bits 8k to 8k + 7.
pub fn pack(u: &UCycle) -> [u8; SIG_BYTES] {
    let mut out = [0u8; SIG_BYTES];
    let mut at = 0usize;
    for &(name, width, _) in SIG_FIELDS {
        let v = u.raw(name).unwrap_or(0);
        for b in 0..width as usize {
            if v >> b & 1 != 0 {
                out[(at + b) / 8] |= 1 << ((at + b) % 8);
            }
        }
        at += width as usize;
    }
    out
}

/// The signature after the microcycle `u`, from the signature `s` before it.
pub fn next(s: u32, u: &UCycle) -> u32 {
    crc32c_update(s, &pack(u))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::FILLS;
    use crate::machine::Machine;
    use crate::ucycle::Stepper;

    /// CRC-32C with the inversions of iSCSI.
    fn crc32c(bytes: &[u8]) -> u32 {
        !crc32c_update(!0, bytes)
    }

    // The examples of RFC 3720 (iSCSI), Appendix B.4 **[manual]**: the CRC
    // of 32 bytes of 0, of 32 bytes of FF, of the bytes 00 to 1F, and of
    // the bytes 1F to 00. The RFC gives each CRC as 4 bytes in the order of
    // the transmission, the least significant byte first (aa 36 91 8a for
    // the zeros). The check value of the CRC catalogue for the 9 bytes
    // "123456789" is E3069283.
    #[test]
    fn crc32c_vectors() {
        let zeros = [0u8; 32];
        let ones = [0xFFu8; 32];
        let up: Vec<u8> = (0..32).collect();
        let down: Vec<u8> = (0..32).rev().collect();
        assert_eq!(crc32c(&zeros), 0x8A91_36AA);
        assert_eq!(crc32c(&ones), 0x62A8_AB43);
        assert_eq!(crc32c(&up), 0x46DD_794E);
        assert_eq!(crc32c(&down), 0x113F_DB5C);
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
    }

    // Each field of the table resolves to a field of the record. Over the
    // power-up of each fill, a field that the signature takes whole has no
    // bit above its width. The fields fill at most SIG_BITS bits.
    #[test]
    fn fields_resolve_and_fit() {
        let total: u32 = SIG_FIELDS.iter().map(|f| f.1).sum();
        assert!(total <= SIG_BITS);
        assert_eq!(SIG_BITS % 8, 0);
        for fill in FILLS {
            let mut s = Stepper::new(Machine::its(fill));
            for _ in 0..700 {
                let u = s.step().expect("power-up");
                for &(name, width, part) in SIG_FIELDS {
                    let v = u.raw(name).unwrap_or_else(|| panic!("no field {name}"));
                    if !part {
                        assert!(width == 64 || v >> width == 0, "{name} {v:o}");
                    }
                }
            }
        }
    }

    // The packing puts each field at its place: upc at bit 0, sp after its
    // 12 bits, q after sp, and the last field e603 takes bits 0 to 4. Its
    // bits 9 to 12, which are always 1, do not enter the signature.
    #[test]
    fn pack_places() {
        let u = UCycle {
            upc: 0o7777,
            sp: 0o5,
            e603: 0b1_1110_0001_0101,
            ..UCycle::default()
        };
        let p = pack(&u);
        assert_eq!((p[0], p[1]), (0xFF, 0x5F));
        let at: u32 = SIG_FIELDS[..SIG_FIELDS.len() - 1].iter().map(|f| f.1).sum();
        assert_eq!(SIG_FIELDS.last().map(|f| f.0), Some("e603"));
        let mut want = [0u8; SIG_BYTES];
        want[0] = 0xFF;
        want[1] = 0x5F;
        for b in [0, 2, 4] {
            let at = at + b;
            want[at as usize / 8] |= 1 << (at % 8);
        }
        assert_eq!(p, want);
        // A step changes the signature.
        assert_ne!(next(0, &u), 0);
    }
}
