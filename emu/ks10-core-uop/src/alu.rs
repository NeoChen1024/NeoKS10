//! The arithmetic unit: ten Am2901 slices of 4 bits, the 2902 carry
//! lookahead and the shift mixers, computed for the whole word
//! (docs/data-path.md, "Arithmetic unit" and "Shifts").
//!
//! The unit has 40 bits, numbered −2 to 37. Index 0 of a [`W40`] (its most
//! significant bit) is bit −2. A 36-bit word sits in bits 0 to 35: the D
//! input gets two copies of bit 0 at the left and two 0 bits at the right
//! **[manual]** (M8620-0-DPE1 rev A1, E505 D0–D3; M8620-0-DPE2 rev A1,
//! E523 D0–D3).

use pdp10::{W36, Word};

/// A value of the 40-bit unit.
pub type W40 = Word<40>;

/// The left half: bits −2 to 17, the five slices of DPE1.
const LEFT: u64 = 0xF_FFFF_u64 << 20;
/// The right half: bits 18 to 37, the five slices of DPE2.
const RIGHT: u64 = 0xF_FFFF;
const ALL: u64 = LEFT | RIGHT;
/// The low bit of each slice of 4 bits.
const SLICE_LOW: u64 = 0x11_1111_1111;

/// The value of a 36-bit word at the D input.
pub fn d_input(w: W36) -> W40 {
    let v = w.get();
    let sign = if w.is_negative() { 0b11 << 38 } else { 0 };
    W40::wrap(sign | (v << 2))
}

/// The 36-bit word in bits 0 to 35 of a 40-bit value (DP 00 to DP 35).
pub fn word(v: W40) -> W36 {
    W36::wrap(v.get() >> 2)
}

/// The bit at index `i` (0 is bit −2, 39 is bit 37).
fn bit(v: u64, i: u32) -> bool {
    (v >> (39 - i)) & 1 != 0
}

fn with_bit(v: u64, i: u32, b: bool) -> u64 {
    let m = 1u64 << (39 - i);
    if b { v | m } else { v & !m }
}

/// Index of bit 01, the right end of the leftmost slice.
const I01: u32 = 3;
/// Index of bit 02, the left end of the second slice.
const I02: u32 = 4;
/// Index of bit 37.
const I37: u32 = 39;

/// The 2901 controls of one microinstruction.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// The 2901 function I5–I3, after the DIVIDE and MULTI PREC logic.
    pub func: u8,
    /// The source I2–I0 of the left half (the `AD` field, bits 15–17).
    pub src_left: u8,
    /// The source I2–I0 of the right half (`RSRC`).
    pub src_right: u8,
    /// The `DEST` field (before the inversion of its 2 bit).
    pub dest: u8,
    pub a: u8,
    pub b: u8,
    /// DPE5 CARRY IN.
    pub carry_in: bool,
    /// `SPEC/INHCRY18`: no carry from bit 18 into bit 17.
    pub inhibit_carry_18: bool,
    /// `CLKL`, `CLKR`: clock the left and the right half.
    pub clock_left: bool,
    pub clock_right: bool,
    /// The right three bits of `SPEC`.
    pub shstyle: u8,
    /// DPE5 MULTI SHIFT and DIVIDE SHIFT.
    pub multi_shift: bool,
    pub divide_shift: bool,
}

/// The outputs of one microinstruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outputs {
    /// The function output F.
    pub f: W40,
    /// The chip output Y, which is DP.
    pub y: W40,
    /// CARRY OUT: out of bit −2 (DPE2 E709).
    pub carry_out: bool,
    /// CARRY 02: out of bit 02 into bit 01 (DPE2 E710).
    pub carry_02: bool,
    /// The line DPE1 FL 02 between bit 01 and bit 02 of the main register.
    /// In a word that shifts left and does not shift F, the 2901 pin is an
    /// input that nothing drives (Am2901A, Figure 4): the line then takes F
    /// 02 (archive/ucode-core/docs/pl-core.md, decision 30).
    pub fl_02: bool,
    /// The line DPE1-2 QR 37 at the right end of Q. In a word that shifts
    /// right and does not shift F, nothing drives it: the line then takes
    /// Q 37 (decision 30).
    pub qr_37: bool,
}

impl Outputs {
    /// ADL SIGN: the F SIGN pin of the leftmost slice (DPE1 E505).
    pub fn adl_sign(&self) -> bool {
        bit(self.f.get(), 0)
    }
    /// ADR SIGN: the F SIGN pin of the slice of bits 18–21 (DPE2 E515).
    pub fn adr_sign(&self) -> bool {
        bit(self.f.get(), 20)
    }
    /// ADL=0 and ADR=0: the F=0 pins of each half (DPE1 E513, DPE2 E523).
    pub fn adl_zero(&self) -> bool {
        self.f.get() & LEFT == 0
    }
    pub fn adr_zero(&self) -> bool {
        self.f.get() & RIGHT == 0
    }
}

/// The results of a microinstruction before the clock, from the
/// registers and the controls ([`Alu::early`]).
#[derive(Clone, Copy, Debug)]
pub struct Early {
    /// DP before the clock: Y with D = 0 (archive/ucode-core/docs/pl-core.md, decision 30).
    pub y: W40,
    /// F and the carries with D = 0.
    zero: (u64, bool, bool),
}

/// The 16 registers and Q of the ten slices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alu {
    pub reg: [W40; 16],
    pub q: W40,
}

/// Does a 2901 source code use the D input?
pub fn uses_d(src: u8) -> bool {
    src >= 5
}

/// The carry chain of the ten slices: the carry out of the slice of bits
/// −2 to 01 and CARRY 02, the carry out of the slice of bits 02–05. G
/// and P of each slice are in the low bit of its 4 bits; the carry out
/// of a slice is G + P·(its carry in), from the slice of bits 34–37 to
/// the slice of bits −2 to 01, and INHCRY18 stops the carry out of the
/// slice of bits 18–21.
///
/// The model computes the chain with one addition: x + y with x = G + P
/// and y = G carries G + P·carry out of each bit, and the 3 bits between
/// two slices have x = 1 and y = 0, so that a carry passes them.
fn carry_chain(big_g: u64, big_p: u64, carry_in: bool, inhibit_18: bool) -> (bool, bool) {
    let mut gaps = ALL & !SLICE_LOW;
    if inhibit_18 {
        // The 3 bits above the slice of bits 18–21 (shift 16).
        gaps &= !(0b111 << 17);
    }
    let x = ((big_g | big_p) & SLICE_LOW) | gaps;
    let y = big_g & SLICE_LOW;
    let sum = x + y + u64::from(carry_in);
    // The carry into each bit; the carry out of the slice at shift 32
    // reaches bit 33, and the carry out of the last slice reaches bit 40.
    let carries = sum ^ x ^ y;
    (carries >> 40 & 1 != 0, carries >> 33 & 1 != 0)
}

impl Alu {
    pub fn new(fill: W40) -> Self {
        Alu {
            reg: [fill; 16],
            q: fill,
        }
    }

    /// The R and S operands of a source code (2901: AQ, AB, ZQ, ZB, ZA,
    /// DA, DQ, DZ).
    fn operands(&self, src: u8, a: u64, b: u64, d: u64) -> (u64, u64) {
        let q = self.q.get();
        match src & 7 {
            0 => (a, q),
            1 => (a, b),
            2 => (0, q),
            3 => (0, b),
            4 => (0, a),
            5 => (d, a),
            6 => (d, q),
            _ => (d, 0),
        }
    }

    /// The function output F and the carries, with D at the D input.
    ///
    /// The model computes the result of the ten slices for the whole
    /// word. Design decision 2026-11-28: the model follows the
    /// microcode, not the bit slices; a loop over the slices took two
    /// thirds of the time of a microcycle, and this form gives the same
    /// F and carries. The carries are those of the table "Logic functions
    /// for G, P, Cn+4, and OVR" **[manual]** (The Am2900 Family Data Book,
    /// 1978, Am2901A, Figure 8). The 2902 chips of DPE2 combine them: the
    /// carry out of a slice is G + P·(its carry in), the carry into bit 37
    /// is CARRY IN, and the carry from the slice of bits 18–21 into the
    /// slice of bits 14–17 goes through P2 of E711, which `SPEC/INHCRY18`
    /// turns off **[manual]** (M8620-0-DPE2 rev A1).
    fn function(&self, c: &Controls, d: W40) -> (u64, bool, bool) {
        let a = self.reg[usize::from(c.a & 15)].get();
        let b = self.reg[usize::from(c.b & 15)].get();
        let (rl, sl) = self.operands(c.src_left, a, b, d.get());
        let (rr, sr) = self.operands(c.src_right, a, b, d.get());
        let r = (rl & LEFT) | (rr & RIGHT);
        let s = (sl & LEFT) | (sr & RIGHT);
        let func = c.func & 7;
        // The R and S of the G and P definitions (Figure 8: substitute
        // the complement of R for S−R, R̄∧S and R⊻S, of S for R−S).
        let (gr, gs) = match func {
            1 | 5 | 6 => (!r & ALL, s),
            2 => (r, !s & ALL),
            _ => (r, s),
        };
        if func <= 2 {
            // ADD, SUBR, SUBS: the sum of the two operands of Figure 8
            // and CARRY IN. The carry out of a slice is the carry of the
            // sum there. The right half (bits 18–37) gives the carry into
            // the left half, unless SPEC/INHCRY18 stops it.
            let low = (gr & RIGHT) + (gs & RIGHT) + u64::from(c.carry_in);
            let into_left = u64::from(low >> 20 != 0 && !c.inhibit_carry_18);
            let (hr, hs) = (gr >> 20, gs >> 20);
            let high = hr + hs + into_left;
            let f = (high << 20 | (low & RIGHT)) & ALL;
            // CARRY 02: the carry out of bits 02–17, the low 16 bits of
            // the left half.
            let carry_02 = (hr & 0xFFFF) + (hs & 0xFFFF) + into_left > 0xFFFF;
            return (f, high >> 20 != 0, carry_02);
        }
        let f = match func {
            3 => r | s,
            4 => r & s,
            5 => !r & s,
            6 => r ^ s,
            _ => !(r ^ s),
        } & ALL;
        // G and P of each slice, in the low bit of its 4 bits.
        let (p, g) = (gr | gs, gr & gs);
        let all = |v: u64| v & (v >> 1) & (v >> 2) & (v >> 3) & SLICE_LOW;
        let any = |v: u64| (v | (v >> 1) | (v >> 2) | (v >> 3)) & SLICE_LOW;
        let (big_g, big_p) = match func {
            3 => (!all(p) & SLICE_LOW, SLICE_LOW),
            4 | 5 => (any(g), SLICE_LOW),
            // R⊽S (and R⊻S with R̄): the last term has P0, not G0.
            _ => {
                let x = ((g >> 3)
                    | ((p >> 3) & (g >> 2))
                    | ((p >> 3) & (p >> 2) & (g >> 1))
                    | ((p >> 3) & (p >> 2) & (p >> 1) & p))
                    & SLICE_LOW;
                (!x & SLICE_LOW, !any(g) & SLICE_LOW)
            }
        };
        let (carry, carry_02) = carry_chain(big_g, big_p, c.carry_in, c.inhibit_carry_18);
        (f, carry, carry_02)
    }

    /// The results before the clock that do not need the DBus
    /// ([`Early`]). Each user of DP before the clock takes Y with D = 0,
    /// also where Y depends on D: the hardware does not define the loop
    /// through D, DBM and the DBus (archive/ucode-core/docs/pl-core.md, decision 30).
    pub fn early(&self, c: &Controls) -> Early {
        let zero = self.function(c, W40::ZERO);
        Early {
            y: W40::wrap(self.select_y(c, zero.0)),
            zero,
        }
    }

    /// The output Y for a D input, before the registers change.
    pub fn y(&self, c: &Controls, d: W40) -> W40 {
        W40::wrap(self.select_y(c, self.function(c, d).0))
    }

    /// The 2901 output mixer: A for the destination code 0 (RAMA), else F.
    fn select_y(&self, c: &Controls, f: u64) -> u64 {
        if c.dest & 7 == 0 {
            self.reg[usize::from(c.a & 15)].get()
        } else {
            f
        }
    }

    /// Run one microinstruction: compute F and Y, and clock the registers.
    pub fn step(&mut self, c: &Controls, d: W40) -> Outputs {
        let r = self.function(c, d);
        self.clock(c, r)
    }

    /// [`Alu::step`] after [`Alu::early`] with the same registers and
    /// controls: if F does not depend on D, or D is 0, it takes F and the
    /// carries from `early`.
    pub fn step_after(&mut self, c: &Controls, d: W40, early: &Early) -> Outputs {
        let r = if d == W40::ZERO || (!uses_d(c.src_left) && !uses_d(c.src_right)) {
            debug_assert_eq!(early.zero, self.function(c, d));
            early.zero
        } else {
            self.function(c, d)
        };
        self.clock(c, r)
    }

    /// Clock the registers with F and the carries of the function.
    fn clock(&mut self, c: &Controls, (f, carry_out, carry_02): (u64, bool, bool)) -> Outputs {
        let q = self.q.get();
        let dest = c.dest & 7;
        let y = self.select_y(c, f);
        // DEST bit 2 (the 2 weight of the field) selects the direction of
        // the shift mixers: 0 left, 1 right (DPE5 E403, E384). The 2901
        // destination is the field with that bit inverted.
        let left = dest & 2 == 0;
        let shift_f = dest >= 4;
        let shift_q = dest == 4 || dest == 6;
        let style = c.shstyle & 7;
        let dp_sign = bit(y, 0);
        let (mut new_b, mut new_q) = (None, None);
        let (fl_02, qr_37);
        if left {
            // DPE1 E706, E705, E704 drive FR 01, FR 37, QR 37.
            let f02 = bit(f, I02);
            let q02 = bit(q, I02);
            let into_f01 = match style {
                0 | 5 | 6 => f02,
                _ => dp_sign,
            };
            let into_f37 = match style {
                0 => c.multi_shift,
                1 => false,
                2 => true,
                3 => f02,
                _ => q02,
            };
            let into_q37 = match style {
                0 | 1 | 4 | 5 => false,
                2 => true,
                3 => q02,
                6 => c.divide_shift,
                _ => f02,
            };
            qr_37 = into_q37;
            // The slice of bits 02–05 drives FL 02 (its RAM3 pin) only in
            // RAMQU and RAMU (Am2901A, Figure 4). In the other words the
            // line takes F 02, the value of the core of step R1
            // (archive/ucode-core/docs/pl-core.md, decision 30).
            fl_02 = f02;
            if shift_f {
                let mut v = (f << 1) & ALL;
                v = with_bit(v, I01, into_f01);
                v = with_bit(v, I37, into_f37);
                new_b = Some(v);
            }
            if shift_q {
                // DPE1 E702: Q 02 goes into Q 01.
                let mut v = (q << 1) & ALL;
                v = with_bit(v, I01, q02);
                v = with_bit(v, I37, into_q37);
                new_q = Some(v);
            }
        } else {
            // DPE1 E703, E707 drive FL 02, QL 02; E702 drives F SIGN, Q SIGN.
            let f01 = bit(f, I01);
            let f37 = bit(f, I37);
            let into_f02 = match style {
                0 | 4 => f01,
                1 | 5 => false,
                2 | 6 => true,
                3 => f37,
                _ => bit(q, I37),
            };
            let into_q02 = match style {
                0 => bit(q, I01),
                1 => false,
                2 => true,
                3 => bit(q, I37),
                _ => f37,
            };
            fl_02 = into_f02;
            // The rightmost slice drives QR 37 (its Q0 pin) in RAMQD and
            // RAMD (Am2901A, Figure 4): the field codes 6 and 7. In the
            // other words the line takes Q 37 as well, the value of the
            // core of step R1 (archive/ucode-core/docs/pl-core.md, decision 30).
            qr_37 = bit(q, I37);
            if shift_f {
                let mut v = f >> 1;
                v = with_bit(v, 0, bit(f, 0)); // ADL SIGN into F SIGN
                v = with_bit(v, I02, into_f02);
                new_b = Some(v);
            }
            if shift_q {
                let mut v = q >> 1;
                v = with_bit(v, 0, false);
                v = with_bit(v, I02, into_q02);
                new_q = Some(v);
            }
        }
        if !shift_f {
            new_b = match dest {
                0 | 1 => Some(f),
                _ => None,
            };
        }
        if dest == 2 {
            new_q = Some(f);
        }
        let mask = (if c.clock_left { LEFT } else { 0 }) | (if c.clock_right { RIGHT } else { 0 });
        if let Some(v) = new_b {
            let r = &mut self.reg[usize::from(c.b & 15)];
            *r = W40::wrap((r.get() & !mask) | (v & mask));
        }
        if let Some(v) = new_q {
            self.q = W40::wrap((q & !mask) | (v & mask));
        }
        Outputs {
            f: W40::wrap(f),
            y: W40::wrap(y),
            carry_out,
            carry_02,
            fl_02,
            qr_37,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctl(func: u8, src: u8, dest: u8) -> Controls {
        Controls {
            func,
            src_left: src,
            src_right: src,
            dest,
            a: 1,
            b: 2,
            clock_left: true,
            clock_right: true,
            ..Controls::default()
        }
    }

    // DP before the clock is Y with D = 0 (archive/ucode-core/docs/pl-core.md, decision 30),
    // also where Y depends on D. The sum D + A with A = 000003,,000000:
    // a D of all zeros gives A itself, a D of all ones A - 1.
    #[test]
    fn dp_before_the_clock_is_y_with_d_zero() {
        let mut alu = Alu::new(W40::ZERO);
        alu.reg[1] = d_input(W36::wrap(0o000003_000000));
        // ADD with the source DA, DEST 1 (F to B, Y is F).
        let c = ctl(0, 5, 1);
        assert_eq!(word(alu.early(&c).y), W36::wrap(0o000003_000000));
        assert_eq!(word(alu.y(&c, W40::ZERO)), W36::wrap(0o000003_000000));
        assert_eq!(
            word(alu.y(&c, d_input(W36::ONES))),
            W36::wrap(0o000002_777777)
        );
        // DEST 0 (A to Y): Y is A for each D.
        let c = ctl(0, 5, 0);
        assert_eq!(word(alu.early(&c).y), W36::wrap(0o000003_000000));
    }

    // The lines of E603 that the word does not drive (Am2901A, Figure 4)
    // take the values of the core of step R1 (archive/ucode-core/docs/pl-core.md, decision
    // 30; archive/ucode-core/rtl/ks10/ks10_alu.sv, `fl_02`, `qr_37`): FL 02 is F 02 in a word
    // that shifts left, QR 37 is Q 37 in a word that shifts right.
    #[test]
    fn undriven_shift_lines_take_f02_and_q37() {
        let mut u = Alu::new(W40::ZERO);
        // F 02: bit index 4 of the 40 bits; Q 37: bit index 39.
        u.reg[1] = W40::wrap(1 << (39 - 4));
        u.q = W40::wrap(1);
        // DEST 1 (left, no shift) with the source AB: F = A OR B.
        let o = u.clone().step(&ctl(3, 1, 1), W40::ZERO);
        assert!(o.fl_02);
        // DEST 3 (right, no shift).
        let o = u.clone().step(&ctl(3, 1, 3), W40::ZERO);
        assert!(o.qr_37);
        u.q = W40::ZERO;
        let o = u.clone().step(&ctl(3, 1, 3), W40::ZERO);
        assert!(!o.qr_37);
        u.reg[1] = W40::ZERO;
        let o = u.step(&ctl(3, 1, 1), W40::ZERO);
        assert!(!o.fl_02);
    }

    #[test]
    fn the_d_input_centres_a_word() {
        let v = d_input(W36::wrap(0o400000_000001));
        assert_eq!(v.get(), 0b11 << 38 | 0o400000_000001 << 2);
        assert_eq!(word(v), W36::wrap(0o400000_000001));
    }

    #[test]
    fn subtract_with_and_without_carry_in() {
        // AD/B-A-.25 (11): SUBR with R=A, S=B. Without carry in, the result
        // is 1 less in bit 37, a quarter of the word LSB.
        let mut u = Alu::new(W40::ZERO);
        u.reg[1] = d_input(W36::wrap(3));
        u.reg[2] = d_input(W36::wrap(10));
        let c = ctl(1, 1, 3);
        let o = u.step(&c, W40::ZERO);
        assert_eq!(o.f.get(), (7 << 2) - 1);
        assert!(o.carry_out);
        let o = u.step(
            &Controls {
                carry_in: true,
                ..c
            },
            W40::ZERO,
        );
        assert_eq!(word(o.f), W36::wrap(7));
    }

    #[test]
    fn half_clocks_and_the_bit_18_inhibit() {
        let mut u = Alu::new(W40::ZERO);
        u.reg[1] = d_input(W36::wrap(0o000000_777777));
        // B gets A + 1/4·4 (= A plus 1 at bit 35), right half only.
        let c = Controls {
            carry_in: true,
            inhibit_carry_18: true,
            ..ctl(0, 4, 1)
        };
        let o = u.step(&c, W40::ZERO);
        // The carry out of bit 37 is not the word carry: add 4 at bit 37.
        assert_eq!(word(o.f), W36::wrap(0o000000_777777));
        let c = Controls {
            func: 0,
            src_left: 5,
            src_right: 5,
            inhibit_carry_18: true,
            ..ctl(0, 5, 1)
        };
        let o = u.step(&c, d_input(W36::wrap(1)));
        assert_eq!(word(o.f), W36::wrap(0));
        assert!(o.adr_zero());
        let c = Controls {
            clock_left: false,
            ..ctl(0, 7, 1)
        };
        u.reg[2] = d_input(W36::wrap(0o123456_654321));
        u.step(&c, d_input(W36::wrap(0o777777_000000)));
        assert_eq!(word(u.reg[2]), W36::wrap(0o123456_000000));
    }

    #[test]
    fn the_carries_of_logic_functions_follow_the_data_sheet() {
        // OR: P = 1, G = NOT(P3P2P1P0). With R = 0 and S = 0 every slice
        // generates, so CARRY OUT is 1 whatever the carry in.
        let mut u = Alu::new(W40::ZERO);
        let o = u.step(&ctl(3, 1, 3), W40::ZERO);
        assert!(o.carry_out && o.carry_02);
        // AND: P = 1, G = OR of the bit generates. With all ones, G = 1.
        u.reg[1] = W40::ONES;
        u.reg[2] = W40::ONES;
        let o = u.step(&ctl(4, 1, 3), W40::ZERO);
        assert!(o.carry_out);
        // AND with no common bits and no carry in: no carry.
        u.reg[2] = W40::ZERO;
        let o = u.step(&ctl(4, 1, 3), W40::ZERO);
        assert!(!o.carry_out);
    }

    // Figure 8 of the Am2901A, worked by hand for single slices. The
    // value bit k is bit 37 − k of the unit: bits 02–17 are value bits
    // 20–35, and the slice of bits −2 to 01 is value bits 36–39.
    // The carry chain as the 2902 chips of DPE2 make it **[manual]**
    // (M8620-0-DPE2 rev A1): slice by slice, the carry out is G + P·(the
    // carry in), and INHCRY18 stops the carry out of the slice of bits
    // 18–21 (shift 16). The addition of `carry_chain` must give the same
    // carries for G and P of all ten slices.
    #[test]
    fn the_carry_chain_is_that_of_the_slices() {
        let chain = |g: u64, p: u64, cin: bool, inh: bool| {
            let (mut carry, mut carry_02) = (cin, false);
            for k in 0..10 {
                let out = g >> (4 * k) & 1 != 0 || (p >> (4 * k) & 1 != 0 && carry);
                if k == 8 {
                    carry_02 = out;
                }
                carry = out && !(k == 4 && inh);
            }
            (carry, carry_02)
        };
        // The 10 bits of G and of P, spread to the low bit of each slice.
        let spread = |v: u64| (0..10).fold(0, |a, k| a | (v >> k & 1) << (4 * k));
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..200_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let (g, p) = (spread(x & 0x3FF), spread(x >> 10 & 0x3FF));
            let (cin, inh) = (x >> 20 & 1 != 0, x >> 21 & 1 != 0);
            assert_eq!(
                carry_chain(g, p, cin, inh),
                chain(g, p, cin, inh),
                "{g:x} {p:x} {cin} {inh}"
            );
        }
    }

    #[test]
    fn the_carries_of_one_slice_follow_the_data_sheet() {
        let mut u = Alu::new(W40::ZERO);
        let run = |u: &mut Alu, func: u8, r: u64, s: u64, carry_in: bool, inhibit: bool| {
            u.reg[1] = W40::wrap(r);
            u.reg[2] = W40::wrap(s);
            let c = Controls {
                carry_in,
                inhibit_carry_18: inhibit,
                ..ctl(func, 1, 3)
            };
            let o = u.step(&c, W40::ZERO);
            (o.carry_02, o.carry_out)
        };
        // ADD: bits 02–17 all ones and nothing added: no carry into bit
        // 01. Plus 1 at bit 17: CARRY 02, but no CARRY OUT.
        assert_eq!(
            run(&mut u, 0, 0xFFFF << 20, 0, false, false),
            (false, false)
        );
        assert_eq!(
            run(&mut u, 0, 0xFFFF << 20, 1 << 20, false, false),
            (true, false)
        );
        // AND (P = 1, G = G3+G2+G1+G0): a common bit only in the slice of
        // bits 02–05 generates there: CARRY 02 and CARRY OUT.
        assert_eq!(run(&mut u, 4, 1 << 32, 1 << 32, false, false), (true, true));
        // A common bit at bit 37 generates in the slice of bits 34–37;
        // SPEC/INHCRY18 stops the carry at bit 18.
        assert_eq!(run(&mut u, 4, 1, 1, false, false), (true, true));
        assert_eq!(run(&mut u, 4, 1, 1, false, true), (false, false));
        assert_eq!(run(&mut u, 4, 0, 0, true, true), (false, false));
        // EXNOR with R all ones and S = 0: in each slice P3P2P1P0 = 1 and
        // G = 0, so G = NOT(... + P3P2P1P0) = 0 and P = 1: the carry in
        // passes through every slice.
        assert_eq!(run(&mut u, 7, ALL, 0, false, false), (false, false));
        assert_eq!(run(&mut u, 7, ALL, 0, true, false), (true, true));
    }

    #[test]
    fn arithmetic_carries_agree_with_the_sum() {
        let mut u = Alu::new(W40::ZERO);
        for (x, y) in [(0o777777_777777u64, 1u64), (0o377777_777777, 1), (5, 7)] {
            u.reg[1] = d_input(W36::wrap(x));
            u.reg[2] = d_input(W36::wrap(y));
            let o = u.step(&ctl(0, 1, 3), W40::ZERO);
            let sum = u.reg[1].get() + u.reg[2].get();
            assert_eq!(o.f.get(), sum & ALL);
            assert_eq!(o.carry_out, sum >> 40 != 0);
        }
    }
}
