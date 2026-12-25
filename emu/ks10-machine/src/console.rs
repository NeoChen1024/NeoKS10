//! The 8080 console as the KS10 sees it: the communication words in low
//! memory and the two APR flags between the KS10 and the 8080.
//!
//! This is a model of the protocol, not of the 8080. The behaviour comes
//! from the ITS version of the 8080 program **[its]** (`hcore.m80`,
//! "KS10 TO 8080 CHARACTER SERVICE", CHRRDY, and "8080 TO KS10 CHARACTER
//! SERVICE", TENCHR):
//!
//! - The KS10 sets the APR flag "KS interrupting the 8080". At its
//!   interrupt, the 8080 examines word 35 (KLINIK output) first. If its
//!   control byte (bits 20 to 27) is not 0, the 8080 handles only that
//!   word. Without a KLINIK line the console is in mode 0 (`subrtn.m80`,
//!   SETM0), and the character is discarded (NULKL).
//! - Else, if the control byte of word 33 (`8CTYOT`) is 1, the 8080 prints
//!   bits 28 to 35 on the CTY. Else it does nothing (NOACTN).
//! - After a character, the 8080 writes 0 into the word and sets the APR
//!   flag "8080 interrupting the KS" (TTOCOM, POKE10).
//! - For a CTY input character, the 8080 writes the character with
//!   control byte 1 (400 + character) into word 32 (`8CTYIN`) and
//!   interrupts the KS (TENCHR).

use crate::memory::Memory;
use std::collections::VecDeque;

use pdp10::{Half, W36};

pub const CTYIN: u32 = 0o32;
pub const CTYOT: u32 = 0o33;
pub const KLKOT: u32 = 0o35;

/// The time from the doorbell of the KS10 to the end of the 8080 service,
/// in ns of device time. **[estimate]**: 1 character at 9600 baud (10
/// bits, about 1 ms); the value of the time base in instructions, 1000
/// instructions at 1000 ns each (docs/time.md, "Units of the constants").
/// The CTY line speed is not known (docs/unknowns.md).
pub const OUTPUT_DELAY: u64 = 1_000_000;

/// The minimum time between two input characters, in ns; the same
/// estimate.
pub const INPUT_GAP: u64 = 1_000_000;

/// The time between two looks at `CTYIN` while the KS10 has not taken the last
/// character, in ns. So the time of the next look does not depend on the
/// memory: a core in the PL writes the memory without the PS.
pub const INPUT_LOOK: u64 = 100_000;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Console {
    /// Characters from the host that the 8080 has not yet given to the
    /// KS10.
    pub input: VecDeque<u8>,
    /// Characters that the 8080 printed on the CTY.
    pub output: Vec<u8>,
    /// The device time (ns) at which the 8080 serves the last doorbell.
    service_at: Option<u64>,
    /// The earliest device time (ns) for the next input character.
    next_input_at: u64,
    /// The instruction count of the last character of `output`.
    last_output_at: u64,
}

/// What the 8080 does to the KS10 in one service.
pub struct Effect {
    /// Write 0 into this word.
    pub clear: Option<u32>,
    /// Write this word into `CTYIN`.
    pub input: Option<W36>,
    /// Set the APR flag "8080 interrupting the KS".
    pub interrupt: bool,
}

/// The control byte of a communication word: bits 20 to 27.
fn control(w: W36) -> u64 {
    w.field(20, 27)
}

impl Console {
    /// The KS10 set the APR flag "KS interrupting the 8080" at the device
    /// time `now` (ns).
    pub fn doorbell(&mut self, now: u64) {
        if self.service_at.is_none() {
            self.service_at = Some(now.wrapping_add(OUTPUT_DELAY));
        }
    }

    /// The instruction count at which the CTY output is quiet: no service
    /// is due, and no character came for [`QUIET`] instructions. `None`
    /// while a service is due.
    pub fn quiet_at(&self) -> Option<u64> {
        self.quiet_for(QUIET)
    }

    /// As [`Console::quiet_at`], with `n` instructions without a
    /// character in place of [`QUIET`].
    pub fn quiet_for(&self, n: u64) -> Option<u64> {
        match self.service_at {
            Some(_) => None,
            None => Some(self.last_output_at.saturating_add(n)),
        }
    }

    /// The earliest instruction count at which the CTY output can be
    /// quiet: a bound for a caller that waits for [`Console::quiet_at`].
    pub fn quiet_bound(&self) -> u64 {
        self.quiet_bound_for(QUIET)
    }

    /// As [`Console::quiet_bound`], for [`Console::quiet_for`] `n`. A
    /// service that is due can only print later, so the bound holds.
    pub fn quiet_bound_for(&self, n: u64) -> u64 {
        self.last_output_at.saturating_add(n)
    }

    /// The first device time (ns) at which [`Console::poll`] can do
    /// something, if the KS10 does not ring the doorbell.
    pub fn deadline(&self) -> u64 {
        let mut t = self.service_at.unwrap_or(u64::MAX);
        if !self.input.is_empty() {
            t = t.min(self.next_input_at);
        }
        t
    }

    /// The work of the 8080 at the device time `now` (ns) and the
    /// instruction count `count`, on the memory of the processor:
    /// [`Console::poll`] and its writes. True if the 8080 interrupts the
    /// KS (APR flag "8080 interrupting the KS").
    pub fn run(&mut self, now: u64, count: u64, mem: &mut Memory) -> bool {
        let word = |a| mem.get(a as usize).unwrap_or(W36::ZERO);
        let Some(e) = self.poll(now, count, word) else {
            return false;
        };
        if let Some(a) = e.clear {
            mem.device_write(a as usize, W36::ZERO);
        }
        if let Some(w) = e.input {
            mem.device_write(CTYIN as usize, w);
        }
        e.interrupt
    }

    /// The work of the 8080 at the device time `now` (ns) and the
    /// instruction count `count`. `word` reads a communication word.
    fn poll(&mut self, now: u64, count: u64, word: impl Fn(u32) -> W36) -> Option<Effect> {
        if self.service_at.is_some_and(|t| now >= t) {
            self.service_at = None;
            let n = self.output.len();
            let e = self.serve(&word);
            if self.output.len() != n {
                self.last_output_at = count;
            }
            return Some(e);
        }
        // A host policy, not a rule of the 8080 (TENCHR does not test
        // word 32): give the next character when the KS10 has taken the
        // last one, so that no character is lost.
        if !self.input.is_empty() && now >= self.next_input_at {
            if word(CTYIN) != W36::ZERO {
                self.next_input_at = now.wrapping_add(INPUT_LOOK);
                return None;
            }
            let c = self.input.pop_front()?;
            self.next_input_at = now.wrapping_add(INPUT_GAP);
            return Some(Effect {
                clear: None,
                input: Some(W36::from_halves(
                    Half::ZERO,
                    Half::wrap(0o400 | u64::from(c)),
                )),
                interrupt: true,
            });
        }
        None
    }

    /// Move the device times of the console from the time base `from` to
    /// the time base `to` (ns): a checkpoint of one processor loaded on
    /// another with another device time. The instruction counts stay.
    pub fn shift_time(&mut self, from: u64, to: u64) {
        let shift = |t: u64| {
            (i128::from(t) - i128::from(from) + i128::from(to)).clamp(0, i128::from(u64::MAX))
                as u64
        };
        self.service_at = self.service_at.map(shift);
        self.next_input_at = shift(self.next_input_at);
    }

    fn serve(&mut self, word: &impl Fn(u32) -> W36) -> Effect {
        let none = Effect {
            clear: None,
            input: None,
            interrupt: false,
        };
        if control(word(KLKOT)) != 0 {
            // Mode 0: NULKL, a null bit bucket.
            return Effect {
                clear: Some(KLKOT),
                interrupt: true,
                ..none
            };
        }
        let w = word(CTYOT);
        if control(w) != 1 {
            return none;
        }
        self.output.push(w.field(28, 35) as u8);
        Effect {
            clear: Some(CTYOT),
            interrupt: true,
            ..none
        }
    }
}

/// The CTY output is quiet after this many instructions without a
/// character and with no service due (docs/emulator.md, "Input without
/// loss"). An answer of a script comes only then: the DEC diagnostic
/// monitor takes and drops a character that comes while it prints (KLAD
/// sources, SUBSMM.MAC, `$TOUTB`, `$CYTYI`). **[measured]** 2026-11-28,
/// `make diag-soft`: with 53 the monitor loses the answer of DSKAI, with
/// 56 all programs pass. The value is a margin over that **[estimate]**:
/// ten times the output delay at 1000 ns for each instruction. It stays
/// in instructions (docs/time.md, "Records and checkpoints").
pub const QUIET: u64 = 10_000;

/// Host input for tests: answers that are typed when their prompts appear
/// in the CTY output, in order.
#[derive(Clone, Debug, Default)]
pub struct Script {
    answers: VecDeque<(Vec<u8>, Vec<u8>)>,
    /// Where the search for the next prompt starts.
    from: usize,
    /// The output length at the last search.
    seen: usize,
    /// The prompt of the next answer has come.
    prompted: bool,
}

impl Script {
    /// Type `text` after `prompt` appears.
    pub fn answer(&mut self, prompt: &str, text: &str) {
        self.answers
            .push_back((prompt.as_bytes().to_vec(), text.as_bytes().to_vec()));
    }

    /// If the prompt of the next answer has come: the earliest
    /// instruction count of the answer. The answer comes when the CTY
    /// output is quiet ([`Console::quiet_at`]).
    pub fn due(&self, con: &Console) -> Option<u64> {
        self.prompted.then(|| con.quiet_bound())
    }

    /// Call between instructions, at instruction count `now`.
    pub fn tick(&mut self, now: u64, con: &mut Console) {
        if !self.prompted && con.output.len() != self.seen {
            self.seen = con.output.len();
            if let Some((p, _)) = self.answers.front() {
                let out = &con.output[self.from..];
                if out.windows(p.len()).any(|w| w == p.as_slice()) {
                    self.prompted = true;
                    self.from = self.seen;
                }
            }
        }
        if self.prompted && con.quiet_at().is_some_and(|t| now >= t) {
            self.prompted = false;
            if let Some((_, t)) = self.answers.pop_front() {
                con.input.extend(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w33: u64, w35: u64) -> impl Fn(u32) -> W36 {
        move |a| match a {
            CTYOT => W36::wrap(w33),
            KLKOT => W36::wrap(w35),
            _ => W36::ZERO,
        }
    }

    /// The instruction count at the device time `t` of the software
    /// processor: 1000 ns for each instruction.
    fn count(t: u64) -> u64 {
        t / 1000
    }

    // hcore.m80, CTYONLY: code 1 in bits 20-27 prints bits 28-35, then
    // TTOCOM clears word 33 and POKE10 interrupts the KS.
    #[test]
    fn output_after_delay() {
        let mut c = Console::default();
        c.doorbell(10);
        let t = 10 + OUTPUT_DELAY;
        assert!(
            c.poll(t - 1, count(t - 1), words(0o400 | 0o101, 0))
                .is_none()
        );
        let e = c.poll(t, count(t), words(0o400 | 0o101, 0)).unwrap();
        assert_eq!(c.output, b"A");
        assert_eq!(e.clear, Some(CTYOT));
        assert!(e.interrupt);
    }

    // A control byte other than 1 does nothing (NOACTN); a KLINIK word
    // goes first and is discarded in mode 0.
    #[test]
    fn noaction_and_klinik() {
        let mut c = Console::default();
        c.doorbell(0);
        let e = c.poll(OUTPUT_DELAY, 0, words(0o1000 | 0o101, 0)).unwrap();
        assert!(!e.interrupt && e.clear.is_none());
        c.doorbell(0);
        let e = c
            .poll(OUTPUT_DELAY, 0, words(0o400 | 0o101, 0o400 | 0o102))
            .unwrap();
        assert_eq!(e.clear, Some(KLKOT));
        assert!(c.output.is_empty());
    }

    // docs/emulator.md, "Input without loss": an answer comes only when
    // no CTY service is due and no character came for QUIET instructions.
    #[test]
    fn an_answer_waits_for_quiet_output() {
        let mut c = Console::default();
        let mut s = Script::default();
        s.answer("A", "x");
        // The KS10 prints "AB": the prompt matches at "A", and "B" is
        // still to come.
        c.doorbell(0);
        let a = OUTPUT_DELAY;
        c.poll(a, count(a), words(0o400 | 0o101, 0));
        s.tick(count(a), &mut c);
        assert_eq!(s.due(&c), Some(count(a) + QUIET));
        c.doorbell(OUTPUT_DELAY + 10_000);
        assert!(s.due(&c).is_some_and(|t| t >= count(a) + QUIET));
        s.tick(count(2 * OUTPUT_DELAY), &mut c);
        let b = 2 * OUTPUT_DELAY + 10_000;
        c.poll(b, count(b), words(0o400 | 0o102, 0));
        assert_eq!(c.output, b"AB");
        // The quiet time starts again at "B".
        s.tick(count(b) + QUIET - 1, &mut c);
        assert!(c.input.is_empty());
        s.tick(count(b) + QUIET, &mut c);
        assert_eq!(c.input, b"x");
        assert_eq!(s.due(&c), None);
    }

    #[test]
    fn input_waits_for_empty_word() {
        let mut c = Console::default();
        c.input.extend(b"0\r");
        let e = c.poll(0, 0, words(0, 0)).unwrap();
        assert_eq!(e.input.unwrap().get(), 0o400 | 0o60);
        assert_eq!(c.deadline(), INPUT_GAP);
        assert!(c.poll(INPUT_GAP, 1, |_| W36::wrap(0o460)).is_none());
        // The word is empty now, but the 8080 looks again only later.
        let look = INPUT_GAP + INPUT_LOOK;
        assert_eq!(c.deadline(), look);
        assert!(c.poll(look - 1, 1, words(0, 0)).is_none());
        assert_eq!(
            c.poll(look, 1, words(0, 0)).unwrap().input.unwrap().get(),
            0o415
        );
    }

    // A checkpoint on another time base: the device times move, the
    // instruction count of the last output stays.
    #[test]
    fn the_device_times_move_to_another_time_base() {
        let mut c = Console::default();
        c.doorbell(5_000);
        c.input.extend(b"x");
        c.next_input_at = 7_000;
        c.last_output_at = 3;
        c.shift_time(5_000, 2_000);
        assert_eq!(
            (c.service_at, c.next_input_at, c.last_output_at),
            (Some(1_002_000), 4_000, 3)
        );
        c.shift_time(4_000, 0);
        assert_eq!(c.next_input_at, 0);
    }

    // The device times wrap as `time_ns` of the time base wraps
    // (archive/ucode-core/docs/pl-core.md, decision 53): a doorbell and an input character
    // near 2^64 ns give no panic.
    #[test]
    fn the_device_times_wrap() {
        let near = u64::MAX - 1;
        let mut c = Console::default();
        c.doorbell(near);
        assert_eq!(c.service_at, Some(near.wrapping_add(OUTPUT_DELAY)));
        let mut c = Console::default();
        c.input.extend(b"x");
        assert!(c.poll(near, 0, words(0, 0)).is_some());
        assert_eq!(c.next_input_at, near.wrapping_add(INPUT_GAP));
    }
}
