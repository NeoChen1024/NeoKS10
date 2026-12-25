//! The DZ11 asynchronous multiplexer, 8 lines (spec/devices.toml: `dz11`;
//! the instance `dz0`).
//!
//! Sources: **[its]** dz11.10 and ts3tty.402 (DZINIT, DZSCAN, the DZ
//! interrupt routines); **[manual]** DZ11 user's guide and technical
//! manual (references/):
//!
//! - Receive: characters go into a silo of 64 entries. RBUF gives the
//!   oldest, with Data Valid; RDONE says the silo is not empty. With
//!   Silo Alarm Enable, the receiver interrupts after 16 characters (SA)
//!   instead of each one.
//! - Transmit: with Master Scan Enable, the scanner finds the next line
//!   whose bit is set in the low byte of TCR and whose transmitter is
//!   free. Then TRDY is set and TLINE names the line. A write of the low
//!   byte of TDR sends a character on that line.
//! - Interrupts: receive (vector) with RIE and RDONE (or SA); transmit
//!   (vector + 4) with TIE and TRDY.
//!
//! The host side of each line is a queue in each direction; the host
//! layer connects them to terminals. A line without a host has no carrier.

use std::collections::VecDeque;

use crate::devregs::{Instance, dz11 as d};
use crate::unibus::Event;

/// The time to send one character, in ns of device time. **[estimate]**:
/// 9600 baud, about 1 ms for 10 bits. The value is the estimate of the
/// time base in instructions, 1000 instructions at 1000 ns each
/// (docs/time.md, "Units of the constants").
pub const CHAR_TIME: u64 = 1_000_000;

const SILO: usize = 64;
const ALARM: usize = 16;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Line {
    /// Characters from the host, not yet in the silo.
    pub input: VecDeque<u8>,
    /// Characters the line sent to the host.
    pub output: Vec<u8>,
    /// A host is connected (carrier detect).
    pub carrier: bool,
    /// The line parameters as written (LPR without the line number).
    pub lpr: u16,
    /// The transmitter sends a character until this device time (ns).
    pub busy_until: u64,
    /// The host holds the output of the line (a flow control of the host
    /// layer, not of the DZ11): the scanner passes over the line, as if
    /// its transmitter were busy.
    pub hold: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Dz11 {
    pub inst: Instance,
    pub csr: u16,
    pub tcr: u16,
    pub silo: VecDeque<u16>,
    pub lines: [Line; 8],
    /// The interrupt requests: receive and transmit.
    pub rx_irq: bool,
    pub tx_irq: bool,
    /// The next line for the transmit scanner.
    scan: usize,
    /// An event for the scanner is pending.
    pub tick_pending: bool,
    /// The device time (ns) of the last receive poll.
    last_poll: u64,
    /// The receive interrupt condition at the last update.
    rx_cond: bool,
    /// The period of the receive poll, in ns of device time:
    /// [`CHAR_TIME`]. A test can set another period
    /// ([`Dz11::set_poll_period`]). It is a setting of the test, not state
    /// of a checkpoint (spec/state.toml): a restored checkpoint has
    /// [`CHAR_TIME`].
    #[serde(skip, default = "char_time")]
    poll_period: u64,
}

/// The default of [`Dz11::poll_period`].
fn char_time() -> u64 {
    CHAR_TIME
}

impl Dz11 {
    pub fn new(inst: Instance) -> Self {
        Dz11 {
            inst,
            csr: 0,
            tcr: 0,
            silo: VecDeque::new(),
            lines: Default::default(),
            rx_irq: false,
            tx_irq: false,
            scan: 0,
            tick_pending: false,
            last_poll: 0,
            rx_cond: false,
            poll_period: CHAR_TIME,
        }
    }

    pub fn offset(&self, a: u32, ub: u32) -> Option<u32> {
        let b = self.inst.base;
        (a == self.inst.adapter && (b..b + 0o10).contains(&ub)).then(|| (ub - b) & !1)
    }

    /// The Clear bit and Unibus init.
    pub fn reset(&mut self) {
        self.csr = 0;
        self.tcr = 0;
        self.silo.clear();
        self.rx_irq = false;
        self.tx_irq = false;
        self.rx_cond = false;
        self.scan = 0;
        for l in &mut self.lines {
            l.lpr = 0;
            l.busy_until = 0;
        }
    }

    fn msr(&self) -> u16 {
        let mut cd = 0;
        for (k, l) in self.lines.iter().enumerate() {
            if l.carrier {
                cd |= 1 << k;
            }
        }
        cd << 8
    }

    fn rdone(&self) -> bool {
        self.csr & d::csr::MSE as u16 != 0 && !self.silo.is_empty()
    }

    /// Update RDONE, SA and the receive request. The request starts when
    /// its condition becomes true and ends when it is false.
    fn update_rx(&mut self) {
        let mut c = self.csr & !((d::csr::RDONE | d::csr::SA) as u16);
        let done = self.rdone();
        let alarm = self.silo.len() >= ALARM;
        if done {
            c |= d::csr::RDONE as u16;
        }
        let sae = c & d::csr::SAE as u16 != 0;
        if alarm && sae {
            c |= d::csr::SA as u16;
        }
        self.csr = c;
        let want = c & d::csr::RIE as u16 != 0 && if sae { alarm } else { done };
        if want && !self.rx_cond {
            self.rx_irq = true;
        }
        if !want {
            self.rx_irq = false;
        }
        self.rx_cond = want;
    }

    /// The transmit scanner: find the next enabled, free line.
    fn update_tx(&mut self, now: u64, events: &mut Vec<(u64, Event)>) {
        if self.csr & d::csr::TRDY as u16 != 0 {
            return;
        }
        if self.csr & d::csr::MSE as u16 == 0 {
            return;
        }
        // No line enabled: the scan finds no line and no wake time. ITS
        // runs with MSE and no line enabled; this test keeps the scan out
        // of each instruction.
        if self.tcr & 0o377 == 0 {
            return;
        }
        let mut wake = None;
        for k in 0..8 {
            let n = (self.scan + k) % 8;
            let l = &self.lines[n];
            if self.tcr & (1 << n) == 0 || l.hold {
                continue;
            }
            if l.busy_until <= now {
                self.csr =
                    (self.csr & !(d::csr::TLINE as u16)) | ((n as u16) << 8) | d::csr::TRDY as u16;
                self.scan = (n + 1) % 8;
                if self.csr & d::csr::TIE as u16 != 0 {
                    self.tx_irq = true;
                }
                return;
            }
            wake = Some(wake.map_or(l.busy_until, |w: u64| w.min(l.busy_until)));
        }
        if let Some(t) = wake
            && !self.tick_pending
        {
            self.tick_pending = true;
            events.push((t, Event::Dz));
        }
    }

    /// Set the period of the receive poll to `ns` ns of device time, for a
    /// test: with a long period, a missing device stop of the
    /// co-simulation is not hidden by the poll (archive/ucode-core/docs/pl-core.md, decision
    /// 54). The default is [`CHAR_TIME`].
    pub fn set_poll_period(&mut self, ns: u64) {
        self.poll_period = ns;
    }

    /// Move host input into the silo, one character for each line and
    /// poll period (a line cannot receive faster than its speed).
    pub fn poll(&mut self, now: u64, events: &mut Vec<(u64, Event)>) {
        if now >= self.last_poll.wrapping_add(self.poll_period) {
            self.last_poll = now;
            for (k, l) in self.lines.iter_mut().enumerate() {
                if l.lpr & d::rbuf::LPR_RXON as u16 == 0 {
                    continue;
                }
                if let Some(c) = l.input.pop_front() {
                    if self.silo.len() < SILO {
                        self.silo
                            .push_back(d::rbuf::VALID as u16 | ((k as u16) << 8) | u16::from(c));
                    } else if let Some(last) = self.silo.back_mut() {
                        *last |= d::rbuf::OVR as u16;
                    }
                }
            }
        }
        self.update_rx();
        self.update_tx(now, events);
    }

    /// The first device time (ns) at which [`Dz11::poll`] can change
    /// the state, if the processor does no I/O: the next receive poll,
    /// or the end of a busy transmitter that the scanner waits for.
    pub fn deadline(&self) -> u64 {
        let poll = self.last_poll.wrapping_add(self.poll_period);
        poll.min(self.transmit_deadline())
    }

    /// As [`Dz11::deadline`], without the receive polls that find no input: they
    /// change only the time of the last poll. The caller must use
    /// [`Dz11::skip_polls`].
    pub fn input_deadline(&self) -> u64 {
        if self.has_input() {
            self.deadline()
        } else {
            self.transmit_deadline()
        }
    }

    /// True if the next receive poll takes a character.
    fn has_input(&self) -> bool {
        self.lines
            .iter()
            .any(|l| l.lpr & d::rbuf::LPR_RXON as u16 != 0 && !l.input.is_empty())
    }

    /// Count the receive polls before `now` that found no input
    /// ([`Dz11::input_deadline`]). A caller does this before a poll, before an I/O
    /// write or the host changes the input, and before it keeps the state.
    pub fn skip_polls(&mut self, now: u64) {
        // A poll at `now` itself is not past: it can still get input.
        let polls = now.saturating_sub(self.last_poll).saturating_sub(1) / self.poll_period;
        if polls != 0 && !self.has_input() {
            self.last_poll += polls * self.poll_period;
        }
    }

    fn transmit_deadline(&self) -> u64 {
        let mut t = u64::MAX;
        if self.csr & d::csr::TRDY as u16 == 0 && self.csr & d::csr::MSE as u16 != 0 {
            for (n, l) in self.lines.iter().enumerate() {
                if self.tcr & (1 << n) != 0 && !l.hold {
                    t = t.min(l.busy_until);
                }
            }
        }
        t
    }

    /// Move the device times with `shift` ([`crate::unibus::Io::shift_time`]).
    pub fn shift_time(&mut self, shift: impl Fn(u64) -> u64) {
        self.last_poll = shift(self.last_poll);
        for l in &mut self.lines {
            l.busy_until = shift(l.busy_until);
        }
    }

    pub fn read(&mut self, off: u32) -> u16 {
        match off {
            d::CSR => self.csr,
            d::RBUF => {
                let v = self.silo.pop_front().unwrap_or(0);
                self.update_rx();
                v
            }
            d::TCR => self.tcr,
            _ => self.msr(),
        }
    }

    pub fn write(
        &mut self,
        off: u32,
        value: u16,
        mask: u16,
        now: u64,
        events: &mut Vec<(u64, Event)>,
    ) {
        match off {
            d::CSR => {
                let v = (self.csr & !mask) | (value & mask);
                if v & d::csr::CLR as u16 != 0 {
                    self.reset();
                    return;
                }
                let rw =
                    (d::csr::MAINT | d::csr::MSE | d::csr::RIE | d::csr::SAE | d::csr::TIE) as u16;
                let old = self.csr;
                self.csr = (self.csr & !rw) | (v & rw);
                if self.csr & d::csr::TIE as u16 == 0 {
                    self.tx_irq = false;
                } else if old & d::csr::TIE as u16 == 0 && self.csr & d::csr::TRDY as u16 != 0 {
                    self.tx_irq = true;
                }
                self.update_rx();
                self.update_tx(now, events);
            }
            d::RBUF => {
                // LPR: the parameters of one line.
                let v = value & mask;
                let n = (v & d::rbuf::LPR_LINE as u16) as usize;
                self.lines[n].lpr = v & !(d::rbuf::LPR_LINE as u16);
            }
            d::TCR => {
                self.tcr = (self.tcr & !mask) | (value & mask);
                // A line that is turned off while it holds TRDY releases
                // the scanner (DZ11 user's guide, "Transmitter Control
                // Register": the scanner looks only at enabled lines).
                let n = (self.csr & d::csr::TLINE as u16) >> 8;
                if self.csr & d::csr::TRDY as u16 != 0 && self.tcr & (1 << n) == 0 {
                    self.csr &= !(d::csr::TRDY as u16);
                    self.tx_irq = false;
                }
                self.update_tx(now, events);
            }
            _ => {
                // TDR: a character for the line that TLINE names.
                if mask & 0o377 != 0 && self.csr & d::csr::TRDY as u16 != 0 {
                    let n = ((self.csr & d::csr::TLINE as u16) >> 8) as usize;
                    let l = &mut self.lines[n];
                    l.output.push((value & 0o377) as u8);
                    l.busy_until = now.wrapping_add(CHAR_TIME);
                    self.csr &= !(d::csr::TRDY as u16);
                    self.tx_irq = false;
                    self.update_tx(now, events);
                }
            }
        }
    }

    /// The scanner event: a transmitter is free again.
    pub fn tick(&mut self, now: u64, events: &mut Vec<(u64, Event)>) {
        self.tick_pending = false;
        self.update_tx(now, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devregs;

    // ts3tty.402, DZINIT: enable the board with TIE, RIE, SAE and MSE, set
    // all DTR bits. A line enabled in TCR then gets TRDY with its number
    // in TLINE; a TDR write sends a character.
    #[test]
    fn transmit_scan() {
        let mut z = Dz11::new(devregs::DZ0);
        let mut ev = Vec::new();
        let on = (d::csr::TIE | d::csr::RIE | d::csr::SAE | d::csr::MSE) as u16;
        z.write(d::CSR, on, 0o177777, 0, &mut ev);
        z.write(d::TCR, (0o377 << 8) | (1 << 3), 0o177777, 0, &mut ev);
        let c = z.read(d::CSR);
        assert_ne!(c & d::csr::TRDY as u16, 0);
        assert_eq!((c & d::csr::TLINE as u16) >> 8, 3);
        assert!(z.tx_irq);
        z.write(d::MSR, u16::from(b'A'), 0o377, 0, &mut ev);
        assert_eq!(z.lines[3].output, b"A");
        assert_eq!(z.read(d::CSR) & d::csr::TRDY as u16, 0);
        // The line is busy for one character time.
        assert_eq!(ev, vec![(CHAR_TIME, Event::Dz)]);
        z.tick(CHAR_TIME, &mut ev);
        assert_ne!(z.read(d::CSR) & d::csr::TRDY as u16, 0);
        // Turning the line off releases TRDY (ts3tty.402: the transmit
        // interrupt routine clears the TCR bit of a line with no more
        // output).
        z.write(d::TCR, 0o377 << 8, 0o177777, CHAR_TIME, &mut ev);
        assert_eq!(z.read(d::CSR) & d::csr::TRDY as u16, 0);
        assert!(!z.tx_irq);
    }

    // A held line gets no TRDY; after the release, the next update gives
    // it.
    #[test]
    fn hold_output() {
        let mut z = Dz11::new(devregs::DZ0);
        let mut ev = Vec::new();
        z.lines[3].hold = true;
        let on = (d::csr::TIE | d::csr::MSE) as u16;
        z.write(d::CSR, on, 0o177777, 0, &mut ev);
        z.write(d::TCR, 1 << 3, 0o177777, 0, &mut ev);
        assert_eq!(z.read(d::CSR) & d::csr::TRDY as u16, 0);
        assert_eq!(z.deadline(), CHAR_TIME);
        z.lines[3].hold = false;
        z.poll(10, &mut ev);
        let c = z.read(d::CSR);
        assert_ne!(c & d::csr::TRDY as u16, 0);
        assert_eq!((c & d::csr::TLINE as u16) >> 8, 3);
    }

    // dz11.10: RDR has Data Valid (100000), the line in bits 8-10 and the
    // character.
    #[test]
    fn receive() {
        let mut z = Dz11::new(devregs::DZ0);
        let mut ev = Vec::new();
        z.write(
            d::CSR,
            (d::csr::MSE | d::csr::RIE) as u16,
            0o177777,
            0,
            &mut ev,
        );
        z.write(d::RBUF, 5 | d::rbuf::LPR_RXON as u16, 0o177777, 0, &mut ev);
        z.lines[5].input.push_back(b'x');
        z.poll(CHAR_TIME, &mut ev);
        assert!(z.rx_irq);
        assert_ne!(z.read(d::CSR) & d::csr::RDONE as u16, 0);
        assert_eq!(z.read(d::RBUF), 0o100000 | (5 << 8) | u16::from(b'x'));
        assert_eq!(z.read(d::RBUF) & d::rbuf::VALID as u16, 0);
        assert!(!z.rx_irq);
    }

    // The device times wrap as `time_ns` of the time base wraps
    // (archive/ucode-core/docs/pl-core.md, decision 53): the receive poll, its deadline and
    // the busy time of a transmitter near 2^64 ns give no panic. After
    // the wrap, the poll comes at once and starts again from its time.
    #[test]
    fn the_device_times_wrap() {
        let near = u64::MAX - 1;
        let mut z = Dz11::new(devregs::DZ0);
        let mut ev = Vec::new();
        z.poll(near, &mut ev);
        assert_eq!(z.last_poll, near);
        assert_eq!(z.deadline(), near.wrapping_add(CHAR_TIME));
        z.poll(near, &mut ev);
        assert_eq!(z.last_poll, near);
        let on = (d::csr::TIE | d::csr::MSE) as u16;
        z.write(d::CSR, on, 0o177777, near, &mut ev);
        z.write(d::TCR, 1, 0o177777, near, &mut ev);
        z.write(d::MSR, u16::from(b'A'), 0o377, near, &mut ev);
        assert_eq!(z.lines[0].busy_until, near.wrapping_add(CHAR_TIME));
    }

    // A machine that does not stop for polls without input has the state of one that
    // does each poll, at each time, for any input and any change of RXON.
    #[test]
    fn polls_without_input_can_come_later() {
        let mut seed = 1u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let copy = |z: &Dz11| -> Dz11 {
            serde_json::from_str(&serde_json::to_string(z).unwrap()).unwrap()
        };
        // The second start is not a multiple of the step, as after a checkpoint of
        // the microcode-level model.
        for start in [0, 1_234_567] {
            let mut a = Dz11::new(devregs::DZ0);
            a.last_poll = start;
            a.csr = d::csr::MSE as u16;
            let mut b = copy(&a);
            let (mut ea, mut eb) = (Vec::new(), Vec::new());
            let (mut taken, mut stops) = (0, 0);
            for step in 1..200_000 {
                let now = start.next_multiple_of(1000) + step * 1000;
                a.poll(now, &mut ea);
                if b.input_deadline() <= now {
                    b.skip_polls(now);
                    b.poll(now, &mut eb);
                    stops += 1;
                }
                let n = below(3) as usize;
                // More often at the time of a poll.
                let near = (now + 1000 - a.last_poll) % CHAR_TIME < 3000;
                match below(if near { 8 } else { 4000 }) {
                    0 => {
                        b.skip_polls(now + 1000);
                        a.lines[n].input.push_back(b'x');
                        b.lines[n].input.push_back(b'x');
                    }
                    1 => {
                        let on = below(2) as u16 * d::rbuf::LPR_RXON as u16;
                        let v = n as u16 | on;
                        b.skip_polls(now + 1000);
                        a.write(d::RBUF, v, 0o177777, now + 1000, &mut ea);
                        b.write(d::RBUF, v, 0o177777, now + 1000, &mut eb);
                    }
                    2 => {
                        b.skip_polls(now + 1000);
                        // A poll comes at a step, so its time can be up to one step later.
                        let state = |z: &Dz11| {
                            let mut z = copy(z);
                            z.last_poll = z.last_poll.next_multiple_of(1000);
                            serde_json::to_string(&z).unwrap()
                        };
                        assert_eq!(state(&a), state(&b), "at {now}");
                        while a.read(d::RBUF) & d::rbuf::VALID as u16 != 0 {
                            b.read(d::RBUF);
                            taken += 1;
                        }
                        b.read(d::RBUF);
                    }
                    _ => {}
                }
            }
            assert!(taken > 10, "{taken} characters");
            assert!(stops < 190, "{stops} stops in 200 polls");
        }
    }

    // The period of the receive poll is a setting of a test: the next
    // poll comes after it, and a checkpoint does not keep it (a restored
    // DZ11 polls each CHAR_TIME).
    #[test]
    fn the_poll_period_is_a_test_setting() {
        let mut z = Dz11::new(devregs::DZ0);
        let mut ev = Vec::new();
        assert_eq!(z.deadline(), CHAR_TIME);
        z.set_poll_period(50_000_000);
        assert_eq!(z.deadline(), 50_000_000);
        z.poll(CHAR_TIME, &mut ev);
        assert_eq!(z.last_poll, 0, "no poll before the period");
        z.poll(50_000_000, &mut ev);
        assert_eq!(z.last_poll, 50_000_000);
        let back: Dz11 = serde_json::from_str(&serde_json::to_string(&z).unwrap()).unwrap();
        assert_eq!(back.poll_period, CHAR_TIME);
        assert_eq!(back.deadline(), 50_000_000 + CHAR_TIME);
    }
}
