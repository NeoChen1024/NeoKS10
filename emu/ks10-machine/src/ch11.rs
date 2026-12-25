//! The CH11 Chaosnet interface (spec/devices.toml: `ch11`; the instance
//! `chaos`).
//!
//! Source: **[its]** ch11.defs1, the comments of each register:
//!
//! - Transmit: the first word written to WBF resets the transmitter and
//!   clears TDN; the words of the message follow, the last is the
//!   destination. A read of XMT starts the transmission and gives the own
//!   host number. TDN is set when the transmitter is done.
//! - Receive: RDN says a message is in the buffer; RBF gives its words,
//!   then destination, source and check word; RBC is one less than the
//!   number of bits. RCL clears the receiver for the next message.
//! - Interrupts: receive done with REN, transmit done with TEN.
//!
//! With loop back (LUP) a message comes back to the receiver. Without it,
//! the message goes to `output`, and the host layer takes it. A message of
//! the host layer comes with [`Ch11::arrive`]. The cable of this model keeps a
//! message while the receiver is full: `wire`.

use std::collections::VecDeque;

use crate::devregs::{Instance, ch11 as c};
use crate::unibus::Event;

/// The time of one transmission, in ns of device time. **[estimate]**: a
/// message of 512 bytes at 4 Mbit/s takes about 1 ms. The value is the
/// estimate of the time base in instructions, 1000 instructions at 1000
/// ns each (docs/time.md, "Units of the constants").
pub const XMT_TIME: u64 = 1_000_000;

/// The words of the hardware buffers: 512 bytes of data and 3 more.
const BUFFER: usize = 256 + 3;

/// The messages that `wire` and `output` keep.
const QUEUE: usize = 64;

/// The check word of a message: the Internet checksum of its words, as CHUDP
/// has it. The CH11 has a CRC (ch11.defs1: %CAERR); docs/unknowns.md.
pub fn check_word(words: &[u16]) -> u16 {
    let mut sum: u32 = words.iter().map(|&w| u32::from(w)).sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Ch11 {
    pub inst: Instance,
    /// The host number (ITS config.202: MYCHAD).
    pub address: u16,
    /// The bits LUP, SPY, REN, TEN of CSR.
    pub csr: u16,
    pub tdn: bool,
    pub rdn: bool,
    pub xmt: Vec<u16>,
    /// The first WBF write after a transmission starts a new message.
    xmt_new: bool,
    pub rcv: VecDeque<u16>,
    pub rcv_bits: u16,
    pub lost: u16,
    pub busy: bool,
    pub rx_irq: bool,
    pub tx_irq: bool,
    /// The check word of the message in the receiver is wrong.
    #[serde(default)]
    pub err: bool,
    /// The messages that wait for the receiver.
    #[serde(default)]
    wire: VecDeque<Vec<u16>>,
    /// The messages that the interface sent, for the host layer. If it does not
    /// take them, the oldest are lost.
    #[serde(skip)]
    pub output: VecDeque<Vec<u16>>,
}

impl Ch11 {
    pub fn new(inst: Instance, address: u16) -> Self {
        Ch11 {
            inst,
            address,
            csr: 0,
            tdn: true,
            rdn: false,
            xmt: Vec::new(),
            xmt_new: true,
            rcv: VecDeque::new(),
            rcv_bits: 0o7777,
            lost: 0,
            busy: false,
            rx_irq: false,
            tx_irq: false,
            err: false,
            wire: VecDeque::new(),
            output: VecDeque::new(),
        }
    }

    pub fn offset(&self, a: u32, ub: u32) -> Option<u32> {
        let b = self.inst.base;
        (a == self.inst.adapter && (b..b + 0o20).contains(&ub)).then(|| (ub - b) & !1)
    }

    /// I/O reset (RST) and Unibus init.
    pub fn reset(&mut self) {
        self.csr = 0;
        self.tdn = true;
        self.rdn = false;
        self.xmt.clear();
        self.xmt_new = true;
        self.rcv.clear();
        self.rcv_bits = 0o7777;
        self.lost = 0;
        self.busy = false;
        self.rx_irq = false;
        self.tx_irq = false;
        self.err = false;
        self.wire.clear();
    }

    fn csr(&self) -> u16 {
        let mut v = self.csr;
        if self.busy {
            v |= c::csr::BSY as u16;
        }
        if self.tdn {
            v |= c::csr::TDN as u16;
        }
        if self.rdn {
            v |= c::csr::RDN as u16;
        }
        if self.err {
            v |= c::csr::ERR as u16;
        }
        v | ((self.lost.min(0o17)) << c::csr::LOS_LSB)
    }

    fn update_irq(&mut self) {
        self.rx_irq = self.rdn && self.csr & c::csr::REN as u16 != 0;
        self.tx_irq = self.tdn && self.csr & c::csr::TEN as u16 != 0;
    }

    /// A message with its 3 last words (destination, source, check word)
    /// comes from the cable. The interface takes it if it is for its address or
    /// for all, or if SPY is set. A message that it cannot hold is lost.
    pub fn arrive(&mut self, msg: Vec<u16>) {
        let Some(&dest) = msg.len().checked_sub(3).and_then(|k| msg.get(k)) else {
            return;
        };
        let mine = dest == self.address || dest == 0 || self.csr & c::csr::SPY as u16 != 0;
        if !mine || msg.len() > BUFFER {
            return;
        }
        if self.wire.len() < QUEUE {
            self.wire.push_back(msg);
        } else {
            self.lost = self.lost.saturating_add(1);
        }
        self.receive();
        self.update_irq();
    }

    /// If the receiver is empty, it takes the next message.
    fn receive(&mut self) {
        if self.rdn {
            return;
        }
        if let Some(msg) = self.wire.pop_front() {
            self.err = check_word(&msg) != 0;
            self.rcv_bits = (msg.len() as u16 * 16).wrapping_sub(1) & 0o7777;
            self.rcv = msg.into();
            self.rdn = true;
        }
    }

    pub fn read(&mut self, off: u32, now: u64, events: &mut Vec<(u64, Event)>) -> u16 {
        match off {
            c::CSR => self.csr(),
            c::MYN => self.address,
            c::RBF => {
                let v = self.rcv.pop_front().unwrap_or(0);
                if self.rcv.is_empty() {
                    self.rcv_bits = 0o7777;
                }
                v
            }
            c::RBC => self.rcv_bits,
            c::XMT => {
                if !self.busy && !self.xmt.is_empty() {
                    self.busy = true;
                    self.tdn = false;
                    self.tx_irq = false;
                    events.push((now.wrapping_add(XMT_TIME), Event::Chaos));
                }
                self.address
            }
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, value: u16, mask: u16) {
        match off {
            c::CSR => {
                let v = value & mask;
                if v & c::csr::RST as u16 != 0 {
                    self.reset();
                    return;
                }
                let rw = (c::csr::LUP | c::csr::SPY | c::csr::REN | c::csr::TEN) as u16;
                self.csr = (self.csr & !(rw & mask)) | (v & rw);
                if v & c::csr::RCL as u16 != 0 {
                    self.rdn = false;
                    self.rcv.clear();
                    self.rcv_bits = 0o7777;
                    self.lost = 0;
                    self.err = false;
                    self.receive();
                }
                if v & c::csr::TCL as u16 != 0 {
                    self.xmt.clear();
                    self.xmt_new = true;
                    self.busy = false;
                    self.tdn = true;
                }
                self.update_irq();
            }
            c::MYN => {
                // WBF
                if self.xmt_new {
                    self.xmt.clear();
                    self.xmt_new = false;
                    self.tdn = false;
                    self.tx_irq = false;
                }
                if self.xmt.len() < BUFFER {
                    self.xmt.push(value & mask);
                }
            }
            _ => {}
        }
    }

    /// The transmission ends.
    pub fn done(&mut self) {
        self.busy = false;
        self.tdn = true;
        self.xmt_new = true;
        let mut msg = std::mem::take(&mut self.xmt);
        // TCL during the transmission takes the message away.
        if !msg.is_empty() {
            msg.push(self.address);
            msg.push(check_word(&msg));
            if self.csr & c::csr::LUP as u16 != 0 {
                self.arrive(msg);
            } else {
                if self.output.len() == QUEUE {
                    self.output.pop_front();
                }
                self.output.push_back(msg);
            }
        }
        self.update_irq();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devregs;

    // ch11.defs1: words to WBF, the destination last, then a read of XMT;
    // with loop back the message comes back with source and check word.
    #[test]
    fn loop_back() {
        let mut ch = Ch11::new(devregs::CHAOS, 0o177002);
        let mut ev = Vec::new();
        ch.write(c::CSR, (c::csr::LUP | c::csr::REN) as u16, 0o177777);
        for w in [0o1, 0o2, 0o177002] {
            ch.write(c::MYN, w, 0o177777);
        }
        assert_eq!(ch.read(c::XMT, 0, &mut ev), 0o177002);
        assert_eq!(ch.read(c::CSR, 0, &mut ev) & c::csr::TDN as u16, 0);
        ch.done();
        assert!(ch.rx_irq);
        assert_eq!(ch.read(c::RBC, 0, &mut ev), 5 * 16 - 1);
        let words: Vec<u16> = (0..5).map(|_| ch.read(c::RBF, 0, &mut ev)).collect();
        // 1 + 2 + 177002 + 177002 = 376007: 176007 and the carry 1.
        assert_eq!(words, [0o1, 0o2, 0o177002, 0o177002, !0o176010]);
        assert_eq!(ch.read(c::RBC, 0, &mut ev), 0o7777);
        assert_eq!(ch.read(c::CSR, 0, &mut ev) & c::csr::ERR as u16, 0);
    }

    fn message(data: u16, dest: u16) -> Vec<u16> {
        let mut m = vec![data, dest, 0o177003];
        m.push(check_word(&m));
        m
    }

    // ch11.defs1: "RECIEVE MSGS FOR ANY DESTINATION" (SPY), "BROADCAST" (the
    // destination 0), RDN, RCL, the lost count, "CRC ERROR".
    #[test]
    fn the_receiver() {
        let mut ch = Ch11::new(devregs::CHAOS, 0o177002);
        let mut ev = Vec::new();
        let csr = |ch: &mut Ch11| ch.read(c::CSR, 0, &mut Vec::new());
        let (rdn, err) = (c::csr::RDN as u16, c::csr::ERR as u16);
        ch.write(c::CSR, c::csr::REN as u16, 0o177777);
        ch.arrive(message(1, 0o177004));
        ch.arrive(vec![1, 2]);
        assert_eq!(csr(&mut ch) & rdn, 0, "a message for another host");
        ch.arrive(message(2, 0));
        ch.arrive(message(3, 0o177002));
        let mut bad = message(4, 0o177002);
        bad[0] = 5;
        ch.arrive(bad);
        let mut seen = Vec::new();
        while csr(&mut ch) & rdn != 0 {
            assert!(ch.rx_irq);
            seen.push((ch.read(c::RBF, 0, &mut ev), csr(&mut ch) & err != 0));
            ch.write(c::CSR, (c::csr::REN | c::csr::RCL) as u16, 0o177777);
        }
        assert_eq!(seen, [(2, false), (3, false), (5, true)]);
        assert!(!ch.rx_irq);
        ch.write(c::CSR, c::csr::SPY as u16, 0o177777);
        ch.arrive(message(6, 0o177004));
        assert_eq!(ch.read(c::RBF, 0, &mut ev), 6);
        // One message is in the receiver; 3 do not have a place.
        for k in 0..QUEUE as u16 + 3 {
            ch.arrive(message(k, 0o177002));
        }
        assert_eq!(csr(&mut ch) >> c::csr::LOS_LSB & 0o17, 3);
        ch.write(c::CSR, c::csr::RCL as u16, 0o177777);
        assert_eq!(csr(&mut ch) >> c::csr::LOS_LSB & 0o17, 0);
        assert_eq!(ch.read(c::RBF, 0, &mut ev), 0);
    }

    // Without LUP, the host layer gets the message with its 3 last words.
    #[test]
    fn the_output() {
        let mut ch = Ch11::new(devregs::CHAOS, 0o177002);
        let mut ev = Vec::new();
        for w in [7, 0o177003] {
            ch.write(c::MYN, w, 0o177777);
        }
        ch.read(c::XMT, 0, &mut ev);
        ch.done();
        let m = ch.output.pop_front().unwrap();
        assert_eq!(m[..3], [7, 0o177003, 0o177002]);
        assert_eq!((m.len(), check_word(&m)), (4, 0));
        assert!(!ch.rdn && ch.tdn);
        // TCL takes the message away.
        ch.write(c::MYN, 7, 0o177777);
        ch.read(c::XMT, 0, &mut ev);
        ch.write(c::CSR, c::csr::TCL as u16, 0o177777);
        ch.done();
        assert!(ch.output.is_empty());
    }

    // The device times wrap as `time_ns` of the time base wraps
    // (archive/ucode-core/docs/pl-core.md, decision 53): a transmission that starts near
    // 2^64 ns gives no panic.
    #[test]
    fn the_device_times_wrap() {
        let near = u64::MAX - 1;
        let mut ch = Ch11::new(devregs::CHAOS, 0o177002);
        let mut ev = Vec::new();
        ch.write(c::MYN, 0o177002, 0o177777);
        ch.read(c::XMT, near, &mut ev);
        assert_eq!(ev, vec![(near.wrapping_add(XMT_TIME), Event::Chaos)]);
    }
}
