//! The ACC LH/DH IMP interface (spec/devices.toml: `lhdh`; the instance
//! `imp`), with a "simulated simple IMP" (`SSIMP`) behind it.
//!
//! Source: **[its]** lhdh.defs5: two Unibus devices, input and output, with
//! DMA; the reset bits of the two sides are wired together; RDY says that
//! the registers can change; the input side reports "IMP not ready" and
//! "host ready" (the relay that HRC closes).
//!
//! The simple IMP **[its]** (imp.369, `SSIMP`):
//!
//! - The device moves 18-bit halves of a word. Each word has 4 bytes in its
//!   left 32 bits.
//! - A message has a leader of 3 words. Type 0 with the link 233 is an IP
//!   datagram. Type 4 is a NOP. No other type is necessary: the IMP
//!   sends no RFNM.
//! - ITS sends 4 NOPs to start. The IMP answers each with a NOP that has the IP
//!   address and the length of the network part (`IMPIN`).
//!
//! Without an address, no IMP is connected: the input side has INR,
//! an input transfer does not end, and an output transfer ends at once
//! and drops its data.

use std::collections::VecDeque;

use pdp10::W36;

use crate::devregs::{Instance, lhdh as l};
use crate::memory::Memory;
use crate::unibus::{Event, Uba};

/// The time of a transfer, in ns of device time. **[estimate]**: the delay
/// of a disk transfer in this model.
pub const IMP_TIME: u64 = 100_000;

/// The bytes of a leader.
const LEADER: usize = 12;

/// The link number of IP datagrams (imp.369, `IMPRM`).
const IP_LINK: u8 = 0o233;

/// The longest message that the IMP takes. ITS sends 252 words and a leader
/// (imp.369, `%IMXLN`).
const MESSAGE: usize = 4096;

/// The messages that `wire` and `output` keep.
const QUEUE: usize = 64;

/// The IP address of ITS, with the length of the network part in bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Address {
    pub ip: [u8; 4],
    pub prefix: u8,
}

impl Address {
    /// The host 2 of the network: the other side of the IMP.
    pub fn gateway(self) -> [u8; 4] {
        let mask = u32::MAX.checked_shl(32 - u32::from(self.prefix));
        (u32::from_be_bytes(self.ip) & mask.unwrap_or(0) | 2).to_be_bytes()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Imp {
    pub inst: Instance,
    /// The program bits of the two CSRs (IE, A17, A16, and SE and HRC on
    /// the input side, BB and ELB on the output side).
    pub ics: u16,
    pub ocs: u16,
    pub iwc: u16,
    pub ica: u16,
    pub owc: u16,
    pub oca: u16,
    /// An input transfer waits for data.
    pub input_busy: bool,
    pub rx_irq: bool,
    pub tx_irq: bool,
    /// The address that the IMP gives to ITS, if an IMP is connected.
    #[serde(default)]
    pub address: Option<Address>,
    #[serde(default)]
    output_busy: bool,
    /// The bits EOM, NXM and ERR of the last transfer of each side.
    #[serde(default)]
    ics_end: u16,
    #[serde(default)]
    ocs_end: u16,
    /// The number of resets: an event of a transfer before a reset has no effect.
    #[serde(default)]
    serial: u32,
    /// The messages for ITS. The first can be a part that is left.
    #[serde(default)]
    wire: VecDeque<Vec<u8>>,
    /// The bytes of a message that has no end yet.
    #[serde(default)]
    message: Vec<u8>,
    /// The IP datagrams of ITS, for the host layer. If it does not take them,
    /// the oldest are lost.
    #[serde(skip)]
    pub output: VecDeque<Vec<u8>>,
}

impl Imp {
    pub fn new(inst: Instance) -> Self {
        Imp {
            inst,
            ics: 0,
            ocs: 0,
            iwc: 0,
            ica: 0,
            owc: 0,
            oca: 0,
            input_busy: false,
            rx_irq: false,
            tx_irq: false,
            address: None,
            output_busy: false,
            ics_end: 0,
            ocs_end: 0,
            serial: 0,
            wire: VecDeque::new(),
            message: Vec::new(),
            output: VecDeque::new(),
        }
    }

    pub fn offset(&self, a: u32, ub: u32) -> Option<u32> {
        let b = self.inst.base;
        (a == self.inst.adapter && (b..b + 0o20).contains(&ub)).then(|| (ub - b) & !1)
    }

    /// The IMP stays connected, and loses the messages for the host.
    pub fn reset(&mut self) {
        *self = Imp {
            address: self.address,
            serial: self.serial.wrapping_add(1),
            output: std::mem::take(&mut self.output),
            ..Imp::new(self.inst)
        };
    }

    pub fn read(&self, off: u32) -> u16 {
        match off {
            l::ICS => {
                let mut v = self.ics | self.ics_end;
                if self.address.is_none() {
                    v |= l::ics::INR as u16;
                }
                if !self.input_busy {
                    v |= l::ics::RDY as u16;
                }
                if self.ics & l::ics::HRC as u16 != 0 {
                    v |= l::ics::HR as u16;
                }
                v
            }
            l::IWC => self.iwc,
            l::ICA => self.ica,
            l::OCS => {
                let mut v = self.ocs | self.ocs_end;
                if !self.output_busy {
                    v |= (l::ocs::RDY | l::ocs::OBE) as u16;
                }
                if self.owc == 0 {
                    v |= l::ocs::WC0 as u16;
                }
                v
            }
            l::OWC => self.owc,
            l::OCA => self.oca,
            _ => 0,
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
        let v = value & mask;
        let due = now.wrapping_add(IMP_TIME);
        match off {
            l::ICS | l::OCS => {
                if v & l::ics::RST as u16 != 0 {
                    self.reset();
                    return;
                }
                if off == l::ICS {
                    let rw =
                        (l::ics::IE | l::ics::A17 | l::ics::A16 | l::ics::SE | l::ics::HRC) as u16;
                    self.ics = (self.ics & !(rw & mask)) | (v & rw);
                    self.rx_irq = false;
                    if v & l::ics::GO as u16 != 0 && !self.input_busy {
                        self.input_busy = true;
                        self.ics_end = 0;
                        if !self.wire.is_empty() {
                            events.push((due, Event::ImpInput(self.serial)));
                        }
                    }
                } else {
                    let rw =
                        (l::ocs::IE | l::ocs::A17 | l::ocs::A16 | l::ocs::BB | l::ocs::ELB) as u16;
                    self.ocs = (self.ocs & !(rw & mask)) | (v & rw);
                    self.tx_irq = false;
                    if v & l::ocs::GO as u16 != 0 && !self.output_busy {
                        self.ocs_end = 0;
                        if self.address.is_some() {
                            self.output_busy = true;
                            events.push((due, Event::ImpOutput(self.serial)));
                        } else {
                            // No IMP: the data go nowhere. The address
                            // register stays.
                            self.owc = 0;
                            self.tx_irq = self.ocs & l::ocs::IE as u16 != 0;
                        }
                    }
                }
            }
            l::IWC => self.iwc = v,
            l::ICA => self.ica = v,
            l::OWC => self.owc = v,
            l::OCA => self.oca = v,
            _ => {}
        }
    }

    /// The Unibus address of a side: the bits 17 and 16 are in its CSR.
    fn bus_address(csr: u16, ca: u16) -> u32 {
        u32::from(csr & (l::ics::A17 | l::ics::A16) as u16) << 12 | u32::from(ca)
    }

    /// The end of an output transfer: the words go to the IMP.
    pub fn finish_output(
        &mut self,
        serial: u32,
        uba: &Uba,
        mem: &mut Memory,
        now: u64,
        events: &mut Vec<(u64, Event)>,
    ) {
        if serial != self.serial || !self.output_busy {
            return;
        }
        self.output_busy = false;
        let mut a = Imp::bus_address(self.ocs, self.oca);
        while self.owc != 0 {
            let half = uba.map(a).and_then(|(w, right)| {
                let w = uba.dma_read(mem, w)?;
                Some(if right { w.rh() } else { w.lh() }.get())
            });
            let Some(half) = half else {
                self.ocs_end = (l::ocs::NXM | l::ocs::ERR) as u16;
                self.message.clear();
                break;
            };
            // The left half has 2 bytes and 2 bits, the right half 14 bits.
            if a & 2 == 0 {
                self.message.extend([(half >> 10) as u8, (half >> 2) as u8]);
                self.message.push((half << 6) as u8);
            } else {
                if let Some(b) = self.message.last_mut() {
                    *b |= (half >> 12) as u8;
                }
                self.message.push((half >> 4) as u8);
            }
            self.message.truncate(MESSAGE);
            a = (a + 2) & 0o777777;
            self.owc = self.owc.wrapping_add(1);
        }
        self.oca = a as u16;
        if self.ocs & l::ocs::ELB as u16 != 0 {
            let m = std::mem::take(&mut self.message);
            self.take(&m, now, events);
        }
        self.tx_irq = self.ocs & l::ocs::IE as u16 != 0;
    }

    /// A message of ITS to the IMP.
    fn take(&mut self, m: &[u8], now: u64, events: &mut Vec<(u64, Event)>) {
        let Some((leader, data)) = m.split_at_checked(LEADER) else {
            return;
        };
        match (leader[3], leader[8]) {
            (0, IP_LINK) => {
                if self.output.len() == QUEUE {
                    self.output.pop_front();
                }
                self.output.push_back(data.to_vec());
            }
            (4, _) => {
                if let Some(Address { ip, prefix }) = self.address {
                    let nop = [0o17, ip[0], 0, 4, prefix, ip[1], ip[2], ip[3], 0, 0, 0, 0];
                    self.give(nop.to_vec(), now.wrapping_add(IMP_TIME), events);
                }
            }
            _ => {}
        }
    }

    /// An IP datagram for ITS. If ITS has not closed the relay, or if too many
    /// wait, the datagram is lost.
    pub fn arrive(&mut self, datagram: &[u8], events: &mut Vec<(u64, Event)>) {
        let Some(address) = self.address else { return };
        if self.ics & l::ics::HRC as u16 == 0 || self.wire.len() >= QUEUE {
            return;
        }
        let g = address.gateway();
        let bits = (datagram.len() * 8) as u16;
        let mut m = vec![0o17, g[0], 0, 0, 0, g[1], g[2], g[3], IP_LINK, 0];
        m.extend(bits.to_be_bytes());
        m.extend(datagram);
        // At the next look at the events.
        self.give(m, 0, events);
    }

    fn give(&mut self, m: Vec<u8>, due: u64, events: &mut Vec<(u64, Event)>) {
        // If a message waits, the event of the transfer is there already.
        if self.input_busy && self.wire.is_empty() {
            events.push((due, Event::ImpInput(self.serial)));
        }
        self.wire.push_back(m);
    }

    /// The end of an input transfer: at the end of the message, or of the
    /// buffer.
    pub fn finish_input(&mut self, serial: u32, uba: &Uba, mem: &mut Memory) {
        if serial != self.serial || !self.input_busy {
            return;
        }
        let Some(mut m) = self.wire.pop_front() else {
            return;
        };
        self.input_busy = false;
        let store = self.ics & l::ics::SE as u16 != 0;
        let mut a = Imp::bus_address(self.ics, self.ica);
        let mut done = 0;
        'words: while done < m.len() && self.iwc != 0 {
            let byte = |k: usize| u64::from(m.get(done + k).copied().unwrap_or(0));
            let w = W36::wrap(byte(0) << 28 | byte(1) << 20 | byte(2) << 12 | byte(3) << 4);
            for half in [w.lh(), w.rh()] {
                let write = |(w, right)| uba.dma_write_half(mem, w, right, half);
                if store && uba.map(a).and_then(write).is_none() {
                    self.ics_end = (l::ics::NXM | l::ics::ERR) as u16;
                    break 'words;
                }
                a = (a + 2) & 0o777777;
                self.iwc = self.iwc.wrapping_add(1);
                if self.iwc == 0 {
                    break;
                }
            }
            done += 4;
        }
        self.ica = a as u16;
        if done >= m.len() {
            self.ics_end |= l::ics::EOM as u16;
        } else if self.ics_end == 0 {
            m.drain(..done);
            self.wire.push_front(m);
        }
        self.rx_irq = self.ics & l::ics::IE as u16 != 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devregs;
    use crate::unibus::{Io, Reply};

    const BASE: u32 = 0o3_000000 + devregs::IMP.base;
    const IN: u64 = 0o1000;
    const OUT: u64 = 0o1400;

    struct Bench {
        io: Io,
        mem: Memory,
        now: u64,
    }

    impl Bench {
        fn new() -> Bench {
            let mut b = Bench {
                io: Io::default(),
                mem: Memory::new(0o2000),
                now: 0,
            };
            b.io.imp.address = Some(Address {
                ip: [192, 168, 1, 100],
                prefix: 24,
            });
            // IMPINI: the DEC page 1 at the page 1 of the adapter, valid.
            b.write(0o3_763001, 1 << 14 | 1);
            b
        }
        fn write(&mut self, a: u32, v: u64) {
            assert!(self.io.write(&mut self.mem, self.now, a, v, 0o177777));
        }
        fn read(&mut self, a: u32) -> u64 {
            match self.io.read(&self.mem, a, self.now) {
                Reply::Value(v) => v,
                _ => panic!(),
            }
        }
        /// The registers of a side at `at`: word count and address of the word
        /// `a` of the page, then the CSR.
        fn start(&mut self, at: u32, halves: u64, a: u64, csr: u64) {
            self.write(BASE + at + 6, halves.wrapping_neg() & 0o177777);
            self.write(BASE + at + 4, 1 << 11 | (a & 0o777) << 2);
            self.write(BASE + at, csr);
        }
        fn send(&mut self, words: &[u64], csr: u64) {
            for (k, &w) in words.iter().enumerate() {
                self.mem.set(OUT as usize + k, W36::wrap(w));
            }
            let n = 2 * words.len() as u64;
            self.start(l::OCS, n, OUT, csr | l::ocs::IE | l::ocs::GO);
        }
        fn listen(&mut self, words: u64) {
            let on = l::ics::IE | l::ics::HRC | l::ics::SE | l::ics::GO;
            self.start(l::ICS, 2 * words, IN, on);
        }
        fn run(&mut self) {
            self.now += IMP_TIME;
            self.io.run_events(&mut self.mem, self.now);
        }
        fn input(&mut self, n: usize) -> Vec<u64> {
            (0..n)
                .map(|k| self.mem.get(IN as usize + k).unwrap().get())
                .collect()
        }
    }

    fn word(b: [u8; 4]) -> u64 {
        u64::from(u32::from_be_bytes(b)) << 4
    }

    // imp.369: IMONOP sends 17_10.,,4_4 and two zeros. IMPIN reads the
    // address from the bytes 241000,,IMPILB+0 and 043000,,IMPILB+1, and the length
    // of the network part from 341000,,IMPILB+1.
    #[test]
    fn nop_gives_the_address() {
        let mut b = Bench::new();
        b.listen(0o100);
        assert_eq!(b.read(BASE + l::ICS) & l::ics::INR, 0);
        b.send(&[0o017_000_000_100 | 0o17 << 28, 0, 0], l::ocs::ELB);
        assert_eq!(b.read(BASE + l::OCS) & l::ocs::RDY, 0);
        b.run();
        assert!(b.io.imp.tx_irq);
        let ocs = b.read(BASE + l::OCS);
        assert_eq!(ocs & l::ocs::RDY, l::ocs::RDY);
        assert_eq!(ocs & (l::ocs::ERR | l::ocs::NXM), 0);
        assert_eq!(b.read(BASE + l::OWC), 0);
        assert!(!b.io.imp.rx_irq);
        b.run();
        assert!(b.io.imp.rx_irq);
        let ics = b.read(BASE + l::ICS);
        assert_eq!(
            ics & (l::ics::EOM | l::ics::RDY | l::ics::HR),
            l::ics::EOM | l::ics::RDY | l::ics::HR
        );
        // IMPIBK: the words that are left are IWC / 2.
        assert_eq!(
            b.read(BASE + l::IWC),
            (2u64.wrapping_mul(3u64.wrapping_sub(0o100))) & 0o177777
        );
        let nop = [
            word([0o17, 192, 0, 4]),
            word([24, 168, 1, 100]),
            word([0; 4]),
        ];
        assert_eq!(b.input(3), nop);
    }

    // imp.369: IMOLDR has 17_10.,,0, the address and 233_10.,,0; the datagram
    // follows. IMPRM takes a message of type 0 with the link 233.
    #[test]
    fn datagrams() {
        let mut b = Bench::new();
        let data = [word([0x45, 0, 0, 5]), word([0xfe, 0xdc, 0xba, 0x98])];
        let leader = [
            word([0o17, 0, 0, 0]),
            word([0, 1, 2, 3]),
            word([0o233, 0, 0, 0]),
        ];
        b.send(&[leader, [data[0], data[1], 0]].concat()[..5], l::ocs::ELB);
        b.run();
        let sent = b.io.imp.output.pop_front().unwrap();
        assert_eq!(sent, [0x45, 0, 0, 5, 0xfe, 0xdc, 0xba, 0x98]);
        // The host is not ready: the datagram is lost.
        b.io.imp_arrive(&[1, 2, 3, 4]);
        b.listen(0o100);
        b.run();
        assert!(!b.io.imp.rx_irq);
        // Two datagrams for one transfer: the second waits.
        b.io.imp_arrive(&[1, 2, 3, 4, 5]);
        b.io.imp_arrive(&[6, 7, 8, 9]);
        b.io.run_events(&mut b.mem, b.now);
        assert!(b.io.imp.rx_irq);
        let leader = word([0o233, 0, 0, 40]);
        assert_eq!(
            b.input(5),
            [
                word([0o17, 192, 0, 0]),
                word([0, 168, 1, 2]),
                leader,
                word([1, 2, 3, 4]),
                word([5, 0, 0, 0])
            ]
        );
        // A buffer of 4 words: the rest of the message comes with the next transfer.
        b.io.imp_arrive(&[0xaa; 8]);
        b.listen(4);
        b.run();
        assert_ne!(b.read(BASE + l::ICS) & l::ics::EOM, 0);
        assert_eq!(b.input(4)[3], word([6, 7, 8, 9]));
        b.listen(4);
        b.run();
        assert_eq!(b.read(BASE + l::ICS) & l::ics::EOM, 0);
        assert!(b.io.imp.rx_irq);
        b.listen(4);
        b.run();
        assert_ne!(b.read(BASE + l::ICS) & l::ics::EOM, 0);
        assert_eq!(b.input(1), [word([0xaa; 4])]);
    }

    // A page of the adapter that is not valid: NXM, which ITS takes as an error
    // (IMPIBK, IMPOBK). A reset stops the transfers.
    #[test]
    fn errors_and_the_reset() {
        let mut b = Bench::new();
        b.write(0o3_763001, 1);
        b.listen(4);
        b.io.imp_arrive(&[1; 4]);
        b.send(&[0; 3], l::ocs::ELB);
        b.run();
        assert!(b.io.imp.rx_irq && b.io.imp.tx_irq);
        assert_ne!(b.read(BASE + l::ICS) & l::ics::NXM, 0);
        assert_ne!(b.read(BASE + l::OCS) & l::ocs::NXM, 0);
        b.write(0o3_763001, 1 << 14 | 1);
        b.listen(4);
        b.send(&[word([0o17, 0, 0, 4]), 0, 0], l::ocs::ELB);
        b.write(BASE + l::OCS, l::ocs::RST);
        assert_eq!(b.read(BASE + l::ICS), l::ics::RDY);
        b.listen(4);
        b.run();
        assert!(!b.io.imp.rx_irq && !b.io.imp.tx_irq);
        assert_eq!(
            b.io.imp.address.map(|a| a.gateway()),
            Some([192, 168, 1, 2])
        );
    }
}
