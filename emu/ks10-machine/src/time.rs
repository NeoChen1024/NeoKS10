//! The time base of the machine: `time_ns` and the MSEC counter with its
//! 1 ms tick (docs/time.md, "Two counters, one event"; archive/ucode-core/docs/pl-core.md,
//! decision 36). The microcode-level model, the machine and the
//! co-simulation use this one implementation.
//!
//! Each event adds a fixed increment to two counters:
//!
//! - `time_ns`: 64 bits of nanoseconds and a remainder. Each event adds
//!   Q + R/D ns, with Q of 20 bits, 1 ≤ D ≤ 65 535 and R < D.
//! - The MSEC counter: 12 bits and a remainder. Each event adds A + B/M
//!   counts of 4.1 MHz, with M = 10 000 × D and A + B/M = 41 × (Q × D +
//!   R) / (10 000 × D): one count of 4.1 MHz is 10 000 / 41 ns.
//!
//! A carry out of the 12 bits of the MSEC counter is the 1 ms tick
//! **[manual]** (M8621-0-DPMC rev D, E181, E189, E180: the counter of
//! 4.1 MHz in 12 bits) **[its]** (`ksdefs.194`, `RDTIM`: the time base
//! increments at exactly 4.1 MHz). A tick thus comes each 4096 counts,
//! 999 024 ns. One event gives at most one tick: Q + R/D ≤ 999 024 ns.

use serde::{Deserialize, Serialize};

/// The counts of 4.1 MHz in one tick: the 12 bits of the MSEC counter.
pub const MSEC_COUNTS: u64 = 1 << 12;

/// The largest increment of one event, in ns: 4096 counts of 4.1 MHz, so
/// that one event gives at most one tick (docs/time.md).
pub const MAX_EVENT_NS: u64 = 999_024;

/// The largest denominator D of the increment of `time_ns` (16 bits).
pub const MAX_DENOMINATOR: u64 = 65_535;

/// The default time of one microcycle in device time, in ns (docs/time.md,
/// "Device time and the wall clock").
pub const DEFAULT_UCYCLE_NS: u64 = 40;

/// The increment of one event: Q + R/D ns of `time_ns`, and A + B/M
/// counts of the MSEC counter, computed from Q, R and D.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "IncrementSetting", into = "IncrementSetting")]
pub struct Increment {
    q: u64,
    r: u64,
    d: u64,
    a: u64,
    b: u64,
    m: u64,
}

/// The setting of an [`Increment`]: Q + R/D ns. A and B follow from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementSetting {
    pub q: u64,
    pub r: u64,
    pub d: u64,
}

impl TryFrom<IncrementSetting> for Increment {
    type Error = String;
    fn try_from(s: IncrementSetting) -> Result<Increment, String> {
        Increment::new(s.q, s.r, s.d)
    }
}

impl From<Increment> for IncrementSetting {
    fn from(i: Increment) -> IncrementSetting {
        IncrementSetting {
            q: i.q,
            r: i.r,
            d: i.d,
        }
    }
}

impl Default for Increment {
    fn default() -> Increment {
        Increment::ns(DEFAULT_UCYCLE_NS).expect("the default increment is in range")
    }
}

impl Increment {
    /// Q + R/D ns. An error if D is not 1 to 65 535, if R is not below D,
    /// or if the value is not 1/65 535 ns to 999 024 ns.
    pub fn new(q: u64, r: u64, d: u64) -> Result<Increment, String> {
        if !(1..=MAX_DENOMINATOR).contains(&d) {
            return Err(format!("denominator {d}: 1 to {MAX_DENOMINATOR}"));
        }
        if r >= d {
            return Err(format!("{q} + {r}/{d} ns: the numerator is not below {d}"));
        }
        // The value as a fraction of D: at least 1/D ≥ 1/65 535 ns, at most
        // 999 024 ns. This also gives Q at most 20 bits.
        let num = u128::from(q) * u128::from(d) + u128::from(r);
        if num == 0 || num > u128::from(MAX_EVENT_NS) * u128::from(d) {
            return Err(format!(
                "{q} + {r}/{d} ns: 1/{MAX_DENOMINATOR} to {MAX_EVENT_NS} ns"
            ));
        }
        // A + B/M = 41 (Q D + R) / (10 000 D), M = 10 000 D.
        let m = 10_000 * u128::from(d);
        let counts = 41 * num;
        let (a, b) = (counts / m, counts % m);
        // The identity, exactly: A M + B = 41 (Q D + R), B < M, and one
        // event gives at most one tick (A + 1 ≤ 4096).
        if a * m + b != counts || b >= m || a + 1 > u128::from(MSEC_COUNTS) {
            return Err(format!("{q} + {r}/{d} ns: no MSEC increment"));
        }
        Ok(Increment {
            q,
            r,
            d,
            a: a as u64,
            b: b as u64,
            m: m as u64,
        })
    }

    /// A whole number of ns.
    pub fn ns(ns: u64) -> Result<Increment, String> {
        Increment::new(ns, 0, 1)
    }

    /// Q, R and D: the increment of `time_ns` is Q + R/D ns.
    pub fn ns_parts(&self) -> (u64, u64, u64) {
        (self.q, self.r, self.d)
    }

    /// A, B and M: the increment of the MSEC counter is A + B/M counts.
    pub fn msec_parts(&self) -> (u64, u64, u64) {
        (self.a, self.b, self.m)
    }

    /// The increment of `time_ns` in units of 1/D ns: Q D + R.
    fn ns_units(&self) -> u128 {
        u128::from(self.q) * u128::from(self.d) + u128::from(self.r)
    }

    /// The increment of the MSEC counter in units of 1/M counts: A M + B.
    fn msec_units(&self) -> u128 {
        u128::from(self.a) * u128::from(self.m) + u128::from(self.b)
    }

    /// The whole events in `ns` nanoseconds: the largest n with
    /// n (Q + R/D) ≤ `ns`.
    pub fn events_in(&self, ns: u64) -> u64 {
        let n = u128::from(ns) * u128::from(self.d) / self.ns_units();
        u64::try_from(n).unwrap_or(u64::MAX)
    }

    /// The time of `n` events in whole nanoseconds, rounded down.
    pub fn ns_of(&self, n: u64) -> u64 {
        let ns = u128::from(n) * self.ns_units() / u128::from(self.d);
        u64::try_from(ns).unwrap_or(u64::MAX)
    }

    /// A setting as text: a whole number of nanoseconds (`40`), or a
    /// fraction N/D of nanoseconds (`10/3`). The fraction is reduced; its
    /// denominator must then be at most 65 535.
    pub fn parse(s: &str) -> Result<Increment, String> {
        let bad = || {
            format!(
                "\"{s}\": a whole number of ns or a fraction N/D of ns, \
                 1/{MAX_DENOMINATOR} to {MAX_EVENT_NS} ns"
            )
        };
        let number = |t: &str| {
            if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            t.parse::<u64>().map_err(|_| bad())
        };
        let (n, d) = match s.trim().split_once('/') {
            Some((n, d)) => (number(n.trim())?, number(d.trim())?),
            None => (number(s.trim())?, 1),
        };
        if d == 0 {
            return Err(bad());
        }
        let (mut a, mut b) = (n, d);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let g = a.max(1);
        let (n, d) = (n / g, d / g);
        Increment::new(n / d, n % d, d).map_err(|e| format!("{}: {e}", bad()))
    }
}

/// The setting as [`Increment::parse`] reads it: `40` or `10/3`.
impl std::fmt::Display for Increment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.r == 0 {
            write!(f, "{}", self.q)
        } else {
            write!(f, "{}/{}", self.ns_units(), self.d)
        }
    }
}

/// The two counters and their increment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeBase {
    pub inc: Increment,
    /// `time_ns` and its remainder, in units of 1/D ns (below D).
    ns: u64,
    ns_rem: u64,
    /// The MSEC counter (12 bits) and its remainder, in units of 1/M
    /// counts (below M).
    msec: u64,
    msec_rem: u64,
}

impl TimeBase {
    /// The counters at 0 with the increment `inc`.
    pub fn new(inc: Increment) -> TimeBase {
        TimeBase {
            inc,
            ..TimeBase::default()
        }
    }

    /// `time_ns` in whole nanoseconds.
    pub fn ns(&self) -> u64 {
        self.ns
    }

    /// The remainder of `time_ns`, in units of 1/D ns.
    pub fn ns_rem(&self) -> u64 {
        self.ns_rem
    }

    /// The MSEC counter: 12 bits of 4.1 MHz.
    pub fn msec(&self) -> u64 {
        self.msec
    }

    /// The remainder of the MSEC counter, in units of 1/M counts.
    pub fn msec_rem(&self) -> u64 {
        self.msec_rem
    }

    /// Set the counters. An error if a remainder is not below its
    /// denominator, or if the MSEC counter has more than 12 bits.
    pub fn set(&mut self, ns: u64, ns_rem: u64, msec: u64, msec_rem: u64) -> Result<(), String> {
        if ns_rem >= self.inc.d {
            return Err(format!("time remainder {ns_rem}: below {}", self.inc.d));
        }
        if msec >= MSEC_COUNTS {
            return Err(format!("MSEC counter {msec:o}: more than 12 bits"));
        }
        if msec_rem >= self.inc.m {
            return Err(format!("MSEC remainder {msec_rem}: below {}", self.inc.m));
        }
        (self.ns, self.ns_rem, self.msec, self.msec_rem) = (ns, ns_rem, msec, msec_rem);
        Ok(())
    }

    /// Set the increment. The remainders keep their fractions, rounded
    /// down to the new denominators.
    pub fn set_increment(&mut self, inc: Increment) {
        let scale = |rem: u64, from: u64, to: u64| {
            (u128::from(rem) * u128::from(to) / u128::from(from)) as u64
        };
        self.ns_rem = scale(self.ns_rem, self.inc.d, inc.d);
        self.msec_rem = scale(self.msec_rem, self.inc.m, inc.m);
        self.inc = inc;
    }

    /// One event. True if the MSEC counter carried: the 1 ms tick.
    pub fn event(&mut self) -> bool {
        let i = &self.inc;
        self.ns = self.ns.wrapping_add(i.q);
        self.ns_rem += i.r;
        if self.ns_rem >= i.d {
            self.ns_rem -= i.d;
            self.ns = self.ns.wrapping_add(1);
        }
        self.msec_rem += i.b;
        let mut c = self.msec + i.a;
        if self.msec_rem >= i.m {
            self.msec_rem -= i.m;
            c += 1;
        }
        self.msec = c & (MSEC_COUNTS - 1);
        c >= MSEC_COUNTS
    }

    /// `n` events at once: the state of `n` single events. Returns the
    /// number of ticks in them.
    pub fn events(&mut self, n: u64) -> u64 {
        let i = self.inc;
        let n128 = u128::from(n);
        let x = u128::from(self.ns_rem) + n128 * u128::from(i.r);
        let d = u128::from(i.d);
        let whole = n128 * u128::from(i.q) + x / d;
        self.ns = self.ns.wrapping_add(whole as u64);
        self.ns_rem = (x % d) as u64;
        let m = u128::from(i.m);
        let y = u128::from(self.msec_rem) + n128 * u128::from(i.b);
        let c = u128::from(self.msec) + n128 * u128::from(i.a) + y / m;
        self.msec_rem = (y % m) as u64;
        self.msec = (c % u128::from(MSEC_COUNTS)) as u64;
        u64::try_from(c / u128::from(MSEC_COUNTS)).unwrap_or(u64::MAX)
    }

    /// Undo one event: the counters of one event before. False, and no
    /// change, if `time_ns` is below one increment.
    pub fn back(&mut self) -> bool {
        let i = self.inc;
        let d = u128::from(i.d);
        let ns = u128::from(self.ns) * d + u128::from(self.ns_rem);
        let Some(ns) = ns.checked_sub(i.ns_units()) else {
            return false;
        };
        self.ns = (ns / d) as u64;
        self.ns_rem = (ns % d) as u64;
        let m = u128::from(i.m);
        let full = u128::from(MSEC_COUNTS) * m;
        let c = u128::from(self.msec) * m + u128::from(self.msec_rem) + full - i.msec_units();
        let c = c % full;
        self.msec = (c / m) as u64;
        self.msec_rem = (c % m) as u64;
        true
    }

    /// The number of events up to and with the next tick: the tick comes
    /// in event k of the next ones, k ≥ 1.
    pub fn events_to_tick(&self) -> u64 {
        let m = u128::from(self.inc.m);
        let now = u128::from(self.msec) * m + u128::from(self.msec_rem);
        let left = u128::from(MSEC_COUNTS) * m - now;
        u64::try_from(left.div_ceil(self.inc.msec_units())).unwrap_or(u64::MAX)
    }

    /// The number of events up to and with the next change of
    /// [`TimeBase::dbm_count`]: the MSEC counter reaches the next multiple
    /// of 4 counts in event k of the next ones, k ≥ 1. A tick is such a
    /// change, also if an event of almost 4096 counts gives the same value.
    pub fn events_to_dbm_change(&self) -> u64 {
        let m = u128::from(self.inc.m);
        let now = u128::from(self.msec) * m + u128::from(self.msec_rem);
        let next = (u128::from(self.msec / 4) + 1) * 4 * m;
        u64::try_from((next - now).div_ceil(self.inc.msec_units())).unwrap_or(u64::MAX)
    }

    /// The number of events after which `time_ns` is at least `t`: 0 if
    /// it is already.
    pub fn events_to(&self, t: u64) -> u64 {
        if self.ns >= t {
            return 0;
        }
        let d = u128::from(self.inc.d);
        let left = (u128::from(t) - u128::from(self.ns)) * d - u128::from(self.ns_rem);
        u64::try_from(left.div_ceil(self.inc.ns_units())).unwrap_or(u64::MAX)
    }

    /// The last event carried the MSEC counter: the counter is below one
    /// increment. At power on, before an event, it is also true.
    pub fn ticked_last(&self) -> bool {
        u128::from(self.msec) * u128::from(self.inc.m) + u128::from(self.msec_rem)
            < self.inc.msec_units()
    }

    /// The input of DBM input 2: bits 24–33 of the MSEC counter, its 12
    /// bits without the two low bits, in bits 2–11 (DEC 24–33) of the
    /// right half **[manual]** (M8621-0-DPM2 rev B, E165, E188).
    pub fn dbm_count(&self) -> u64 {
        self.msec & 0o7774
    }
}

/// The wall clock of the model: the events of the host time. The time base
/// takes as many events as fit in the host time since the start: the
/// counters keep their increment, and follow the host within one event
/// (docs/time.md, "Device time and the wall clock"). Not repeatable.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostClock {
    /// The host time of the start, and the events given since.
    start: Option<std::time::Instant>,
    given: u64,
}

impl HostClock {
    /// The events that the host time `elapsed_ns` since the start gives
    /// with the increment `inc`, less those given before.
    pub fn due(&mut self, inc: &Increment, elapsed_ns: u64) -> u64 {
        let total = inc.events_in(elapsed_ns);
        let n = total.saturating_sub(self.given);
        self.given = self.given.max(total);
        n
    }

    /// The events since the last call, from the host clock.
    pub fn poll(&mut self, inc: &Increment) -> u64 {
        let start = *self.start.get_or_insert_with(std::time::Instant::now);
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.due(inc, elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inc(q: u64, r: u64, d: u64) -> Increment {
        Increment::new(q, r, d).unwrap()
    }

    // docs/time.md, "Two counters, one event": the table of examples. The
    // MSEC increment is A + B/M with M = 10 000 D; the table gives it in
    // lowest terms or with M.
    #[test]
    fn the_examples_of_time_md() {
        // ucycle_ns 40: 1640/10 000.
        assert_eq!(inc(40, 0, 1).msec_parts(), (0, 1640, 10_000));
        // 250: 1 + 250/10 000.
        assert_eq!(inc(250, 0, 1).msec_parts(), (1, 250, 10_000));
        // 10/3 = 3 + 1/3 ns: 410/30 000.
        assert_eq!(inc(3, 1, 3).msec_parts(), (0, 410, 30_000));
        // The wall clock of 100 MHz: 10 ns, 410/10 000.
        assert_eq!(inc(10, 0, 1).msec_parts(), (0, 410, 10_000));
        // 150 MHz: 6 + 2/3 ns, 820/30 000.
        assert_eq!(inc(6, 2, 3).msec_parts(), (0, 820, 30_000));
    }

    #[test]
    fn the_limits_are_errors() {
        assert!(Increment::new(0, 0, 1).is_err());
        assert!(Increment::new(0, 1, 0).is_err());
        assert!(Increment::new(1, 0, 65_536).is_err());
        assert!(Increment::new(1, 3, 3).is_err());
        assert!(Increment::new(999_024, 1, 2).is_err());
        assert!(Increment::new(999_025, 0, 1).is_err());
        assert!(Increment::new(u64::MAX, 0, 1).is_err());
        assert!(Increment::new(u64::MAX, 65_534, 65_535).is_err());
        // The ends of the range.
        assert_eq!(inc(0, 1, 65_535).ns_parts(), (0, 1, 65_535));
        let top = inc(999_024, 0, 1);
        assert_eq!(top.msec_parts().0, 4095);
        // Each event of 999 024 ns is 4095.9984 counts: at most one tick,
        // and the counters are those of the exact sum.
        let mut t = TimeBase::new(top);
        let ticks: u64 = (0..10_000).map(|_| u64::from(t.event())).sum();
        assert_eq!(
            (t.ns(), t.ns_rem(), t.msec(), t.msec_rem(), ticks),
            exact(&top, 10_000)
        );
    }

    // A + B/M = 41 (Q D + R) / (10 000 D), checked with integers for
    // many settings.
    #[test]
    fn the_msec_increment_is_the_same_time() {
        let mut seed = 0x1234_5678_9abc_def0_u64;
        for _ in 0..100_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let d = seed % 65_535 + 1;
            let q = (seed >> 16) % (MAX_EVENT_NS + 1);
            let r = (seed >> 40) % d;
            let Ok(i) = Increment::new(q, r, d) else {
                assert!(q == 0 && r == 0 || q == MAX_EVENT_NS && r > 0);
                continue;
            };
            let (a, b, m) = i.msec_parts();
            assert_eq!(m, 10_000 * d);
            assert!(b < m && a < MSEC_COUNTS);
            assert_eq!(
                u128::from(a) * u128::from(m) + u128::from(b),
                41 * (u128::from(q) * u128::from(d) + u128::from(r))
            );
        }
    }

    /// The exact counters after `n` events, computed here with rationals:
    /// time n (Q + R/D) ns, and n (Q D + R) 41 / (10 000 D) counts.
    fn exact(i: &Increment, n: u64) -> (u64, u64, u64, u64, u64) {
        let (q, r, d) = i.ns_parts();
        let units = u128::from(n) * (u128::from(q) * u128::from(d) + u128::from(r));
        let ns = units / u128::from(d);
        let ns_rem = units % u128::from(d);
        let m = 10_000 * u128::from(d);
        let counts = 41 * units;
        let whole = counts / m;
        (
            ns as u64,
            ns_rem as u64,
            (whole % 4096) as u64,
            (counts % m) as u64,
            (whole / 4096) as u64,
        )
    }

    // No drift: after many single events, the counters are those of the
    // exact rational sum.
    #[test]
    fn no_drift_over_many_events() {
        for i in [
            inc(40, 0, 1),
            inc(3, 1, 3),
            inc(6, 2, 3),
            inc(0, 1, 65_535),
            inc(7, 12_345, 65_521),
        ] {
            let mut t = TimeBase::new(i);
            let mut ticks = 0;
            let n = 3_000_000;
            for _ in 0..n {
                ticks += u64::from(t.event());
            }
            assert_eq!(
                (t.ns(), t.ns_rem(), t.msec(), t.msec_rem(), ticks),
                exact(&i, n),
                "{i:?}"
            );
        }
    }

    // At 40 ns a tick comes each 4096 counts: 40 960 000 / 41 ns (999.024
    // µs), 24 975.6 events. Tick k comes in the first event at or after k
    // 40 960 000 / 41 ns.
    #[test]
    fn a_tick_each_999024_ns_at_40_ns() {
        let mut t = TimeBase::new(inc(40, 0, 1));
        let mut k = 0u64;
        for n in 1..=10_000_000u64 {
            if t.event() {
                k += 1;
                // The tick is in the first event at or after k 999 024 ns.
                let at = k * 40_960_000;
                assert!(t.ns() * 41 >= at && (t.ns() - 40) * 41 < at, "{n}");
                assert!(t.ticked_last());
            } else {
                assert!(!t.ticked_last());
            }
        }
        assert_eq!(k, 10_000_000 * 40 * 41 / 40_960_000);
    }

    // RDTIME is the ticks times 2^12 and the counter: it never goes back,
    // and the tick and the count are in phase.
    #[test]
    fn rdtime_never_goes_back() {
        for i in [
            inc(40, 0, 1),
            inc(250, 0, 1),
            inc(6, 2, 3),
            inc(999_024, 0, 1),
        ] {
            let mut t = TimeBase::new(i);
            let (mut ticks, mut last) = (0u64, 0u64);
            for _ in 0..200_000 {
                ticks += u64::from(t.event());
                let rdtime = (ticks << 12) + t.dbm_count();
                assert!(rdtime >= last, "{i:?}");
                last = rdtime;
            }
        }
    }

    // n events at once give the state of n single events, for random
    // increments, start states and n.
    #[test]
    fn n_events_are_n_single_events() {
        let mut seed = 0x0f0f_1234_5555_aaaa_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..300 {
            let d = next() % 65_535 + 1;
            let q = next() % 2000;
            let r = next() % d;
            let Ok(i) = Increment::new(q, r, d) else {
                continue;
            };
            let mut a = TimeBase::new(i);
            a.events(next() % 1_000_000);
            let mut b = a;
            let n = next() % 30_000;
            let ticks = a.events(n);
            let single: u64 = (0..n).map(|_| u64::from(b.event())).sum();
            assert_eq!((a, ticks), (b, single), "{i:?} {n}");
        }
    }

    // One event back gives the counters before the event, also across a
    // tick.
    #[test]
    fn one_event_back() {
        for i in [
            inc(40, 0, 1),
            inc(6, 2, 3),
            inc(999_024, 0, 1),
            inc(0, 1, 65_535),
        ] {
            let mut t = TimeBase::new(i);
            assert!(!t.back());
            for _ in 0..30_000 {
                let before = t;
                let tick = t.event();
                let mut b = t;
                assert!(b.back());
                assert_eq!(b, before, "{i:?}");
                assert_eq!(tick, t.ticked_last());
            }
        }
    }

    #[test]
    fn the_events_to_a_tick_and_to_a_time() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..300 {
            let d = next() % 65_535 + 1;
            let q = next() % 3000;
            let r = next() % d;
            let Ok(i) = Increment::new(q, r, d) else {
                continue;
            };
            let mut t = TimeBase::new(i);
            t.events(next() % 10_000_000);
            let ett = t.events_to_tick();
            let target = t.ns() + next() % 50_000;
            let etd = t.events_to(target);
            let mut s = t;
            for k in 1..=ett {
                let tick = s.event();
                assert_eq!(tick, k == ett, "{i:?} {k} {ett}");
            }
            let etc = t.events_to_dbm_change();
            assert!(etc <= ett, "{i:?} {etc} {ett}");
            let mut s = t;
            for k in 1..=etc {
                // An event of almost 4096 counts can carry and come back
                // to the same 4 counts: then the change is the tick.
                let tick = s.event();
                let changed = s.dbm_count() != t.dbm_count() || tick;
                assert_eq!(changed, k == etc, "{i:?} {k} {etc}");
            }
            let mut s = t;
            assert_eq!(etd == 0, s.ns() >= target);
            for k in 1..=etd {
                s.event();
                assert_eq!(s.ns() >= target, k == etd, "{i:?} {k} {etd}");
            }
        }
    }

    // The wall clock: the events that fit in the host time, within one
    // event of it, and none twice.
    #[test]
    fn the_host_time_gives_whole_events() {
        let i = inc(6, 2, 3);
        let mut h = HostClock::default();
        assert_eq!(h.due(&i, 19), 2);
        assert_eq!(h.due(&i, 20), 1);
        assert_eq!(h.due(&i, 20), 0);
        assert_eq!(h.due(&i, 10), 0);
        assert_eq!(h.due(&i, 1_000_000), 150_000 - 3);
        let mut t = TimeBase::new(inc(1, 0, 1));
        t.events(HostClock::default().due(&t.inc, 1_000_000_000));
        assert_eq!((t.ns(), t.msec()), (1_000_000_000, 4_100_000 % 4096));
    }

    #[test]
    fn a_new_increment_keeps_the_fraction() {
        let mut t = TimeBase::new(inc(3, 1, 3));
        t.event();
        assert_eq!((t.ns(), t.ns_rem()), (3, 1));
        t.set_increment(inc(40, 0, 1));
        assert_eq!((t.ns(), t.ns_rem()), (3, 0));
        t.set_increment(inc(1, 0, 6));
        assert!(t.set(5, 6, 0, 0).is_err());
        assert!(t.set(5, 5, 4096, 0).is_err());
        assert!(t.set(5, 5, 4095, 60_000).is_err());
        t.set(5, 5, 4095, 59_999).unwrap();
    }

    // The setting of `ucycle_ns` as text (docs/time.md, "Device time and
    // the wall clock"): a whole number or a reduced fraction of ns, and
    // back.
    #[test]
    fn a_setting_is_read_and_written_as_text() {
        let p = |s: &str| Increment::parse(s).map(|i| i.ns_parts());
        assert_eq!(p("40"), Ok((40, 0, 1)));
        assert_eq!(p("250"), Ok((250, 0, 1)));
        assert_eq!(p("10/3"), Ok((3, 1, 3)));
        assert_eq!(p(" 20/6 "), Ok((3, 1, 3)));
        assert_eq!(p("80/2"), Ok((40, 0, 1)));
        assert_eq!(p("1/65535"), Ok((0, 1, 65_535)));
        assert_eq!(p("2/131070"), Ok((0, 1, 65_535)));
        assert_eq!(p("999024"), Ok((999_024, 0, 1)));
        for bad in [
            "",
            "0",
            "0/5",
            "10/0",
            "1/65536",
            "999025",
            "-1",
            "1.5",
            "3+1/3",
            "x",
            "/3",
            "3/",
            "99999999999999999999",
        ] {
            assert!(Increment::parse(bad).is_err(), "{bad:?}");
        }
        for s in ["40", "250", "10/3", "1/65535", "999024"] {
            assert_eq!(Increment::parse(s).unwrap().to_string(), s);
        }
        // The time of n events, rounded down.
        assert_eq!(inc(3, 1, 3).ns_of(3), 10);
        assert_eq!(inc(3, 1, 3).ns_of(4), 13);
        assert_eq!(inc(40, 0, 1).ns_of(250_000), 10_000_000);
    }
}
