//! The guest memory with its controller (docs/memory-word.md, "The PS
//! side").
//!
//! All code reaches the guest memory through [`Memory`]. It gives the
//! data of a word by index, and it changes a word only through its
//! methods, so that the check bits of a word follow its data.
//!
//! Each word has the check bits of the KS10 memory controller
//! ([`crate::ecc`]). Only an injection or a write with force check bits
//! gives a word check bits that are not those of its data. [`Memory`]
//! keeps the stored check bits of such words in a table, so a read of a
//! correct word costs one test while the table is empty.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::Index;

use pdp10::W36;
use serde::{Deserialize, Serialize};

use crate::devregs;
use crate::ecc;

/// A word as stored: its data and its check bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stored {
    pub data: W36,
    pub check: u8,
}

impl Stored {
    /// The correction code: the stored check bits XOR the check bits of
    /// the data. 0 for a correct word.
    pub fn code(&self) -> u8 {
        self.check ^ ecc::check_bits(self.data)
    }
}

/// The result of a read of the memory by a bus master.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// The word was correct.
    Good(W36),
    /// With ECC ON, the correction code was not 0 and had odd parity: one
    /// wrong bit **[manual]** (EK-OKS10-TM-002 page 5-67, Table 5-6). The
    /// controller complemented a wrong data bit and sent MMCA CORRECTED
    /// DATA (MP00540 MMC5 rev A2, CORRECT EN; MMCA rev B1, E403).
    Corrected(W36),
    /// With ECC ON, the correction code had even parity: the controller
    /// sent the data as stored with BUS BAD DATA CYCLE (Table 5-6; MMC5
    /// UNCORRECTABLE ERR, MMCA BAD DATA XMIT).
    Bad(W36),
}

impl Read {
    /// The data that the master gets.
    pub fn data(self) -> W36 {
        match self {
            Read::Good(w) | Read::Corrected(w) | Read::Bad(w) => w,
        }
    }
}

/// The memory status register of the memory controller **[manual]**
/// (EK-OKS10-TM-002 5.7.7, 5.7.8 and figure 5-30; M8618-0-MMC3, MMC4,
/// MMC5, MMC8; docs/memory-word.md, "What the KS10 has").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemStatus {
    /// ERROR HOLD: the controller holds the address and the correction
    /// code of the first read error (KSREF rev 4, page 2-17).
    pub hold: bool,
    /// BAD DATA: the held error was uncorrectable.
    pub bad: bool,
    /// The correction code of the held error.
    pub code: u8,
    /// The address of the held error, bits 14 to 35.
    pub address: u32,
    /// PAR ERR: a write loads it from its bit.
    pub par: bool,
    /// MMC3 E131 loads ECC ON from the complement of bit 35 at each status
    /// write, and at RESET.
    pub ecc_off: bool,
    /// The force check bits (MMC3 E144, E131), in the order of the check
    /// bits of [`crate::ecc`]. Each one complements its check bit at each
    /// write (EK-0KS10-TM-001 page 5-56).
    pub force: u8,
    /// POWER FAILED (MMC5 E58): the power-up clears E58, which sets the
    /// flag. A write with bit 12 set clears it **[its]** (ksdefs,
    /// `%KEPWR` "[R/C]"; docs/discrepancies.md).
    pub power_failed: bool,
}

impl Default for MemStatus {
    /// The state at power on.
    fn default() -> Self {
        MemStatus {
            hold: false,
            bad: false,
            code: 0,
            address: 0,
            par: false,
            ecc_off: false,
            force: 0,
            power_failed: true,
        }
    }
}

/// The bits of the error address (bits 14 to 35).
const ADDRESS_MASK: u32 = (1 << 22) - 1;

impl MemStatus {
    /// The bus RESET: STATUS LOAD EN with the data lines 0 (MMC3 E70):
    /// ECC ON, no force bits. It clears PAR ERR **[manual]** (KS10
    /// reference card, memory status register, bit 3). A 0 in bit 0 does
    /// not clear ERROR HOLD, so the held error stays, and POWER FAILED
    /// stays.
    fn reset(&mut self) {
        *self = MemStatus {
            power_failed: self.power_failed,
            hold: self.hold,
            bad: self.bad,
            code: self.code,
            address: self.address,
            ..MemStatus::default()
        };
    }

    /// A status read. ERR ADD LOAD loads the error address at each
    /// command/address cycle while no error is held (MMC5 E48; MMCA E53;
    /// MMC8 E100, E149, E135), so without a held error it has the address
    /// of this read. The correction code is that of the last data strobe
    /// (MMC4 E104): 0 for a correct word **[manual]** (EK-OKS10-TM-002
    /// page 5-64: "all-zeros"), and the status read has no data from the
    /// memory.
    pub fn read(&self) -> u64 {
        use devregs::memctl::status as s;
        let bit = |on: bool, m: u64| if on { m } else { 0 };
        let (code, address) = if self.hold {
            (self.code, self.address)
        } else {
            (0, devregs::memctl::STATUS)
        };
        bit(self.hold, s::HLD)
            | bit(self.hold && self.bad, s::UNC)
            | bit(self.par, s::PAR)
            | bit(!self.ecc_off, s::ENA)
            | (u64::from(code) << s::ECC_LSB)
            | bit(self.power_failed, s::PWR)
            | u64::from(address)
    }

    /// A status write (figure 5-30). A 1 in bit 0 clears ERROR HOLD. BAD
    /// DATA ("UNCOR ERR HOLD", KSREF rev 4) shows only with HOLD, and the
    /// next error loads it again.
    pub fn write(&mut self, v: u64) {
        use devregs::memctl::status as s;
        if v & s::HLD != 0 {
            self.hold = false;
        }
        self.par = v & s::PAR != 0;
        self.ecc_off = v & s::OFF != 0;
        self.force = ((v & s::FRC) >> s::FRC_LSB) as u8;
        if v & s::PWR != 0 {
            self.power_failed = false;
        }
    }

    /// A read of the word `s` at `a` with a correction code that is not
    /// 0 **[manual]** (MP00540 MMC5 rev A2, MMC2 rev A1, MMCA rev B1):
    ///
    /// - READ ERROR (MMC5 E612) is a code that is not 0. It sets ERROR
    ///   HOLD with ECC ON and with ECC OFF (E421).
    /// - CORRECT EN and UNCORRECTABLE ERR need ECC ON (E810, E809). With
    ///   ECC OFF, the word goes out as stored with BUS DATA CYCLE only:
    ///   no correction, no CORRECTED DATA and no BAD DATA.
    /// - The decoders of MMC2 complement the data bit of the code. A code
    ///   of a check bit, or a code with odd parity of no data bit,
    ///   complements no bit and still gives CORRECTED DATA.
    /// - BAD DATA of the status register is UNCOR ERR HOLD (MMC4 E821),
    ///   loaded from UNCORRECTABLE ERR.
    fn read_error(&mut self, a: usize, s: Stored) -> Read {
        let code = s.code();
        let r = if self.ecc_off {
            Read::Good(s.data)
        } else if code.count_ones() % 2 == 1 {
            match ecc::CODE_OF_BIT.iter().position(|&c| c == code) {
                Some(n) => Read::Corrected(W36::wrap(s.data.get() ^ 1 << (35 - n))),
                None => Read::Corrected(s.data),
            }
        } else {
            Read::Bad(s.data)
        };
        if !self.hold {
            self.hold = true;
            self.bad = matches!(r, Read::Bad(_));
            self.code = code;
            self.address = a as u32 & ADDRESS_MASK;
        }
        r
    }
}

/// The state of the controller in a checkpoint: the status register and
/// the words whose check bits are not those of their data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControllerState {
    pub status: MemStatus,
    /// The address and the stored check bits of each such word.
    pub wrong: Vec<(u32, u8)>,
}

/// Words outside the process: the reserved region of the board, which a core in
/// the PL uses too, or the file that takes its place in a simulation. A word has
/// the 64 bits of docs/memory-word.md, "The word in the PS memory".
pub trait Region: Send {
    fn read(&self, a: usize) -> u64;
    fn write(&mut self, a: usize, w: u64);
}

/// The place of the check bits in a 64-bit word, and the bits that are always 0.
const CHECK_LSB: u32 = 36;
const RESERVED: u64 = !0 << 43;

/// The second store of the memory: words in a [`Region`].
struct Outside {
    region: Box<dyn Region>,
    /// The lines of 8 words that the PS wrote since the last
    /// [`Memory::take_lines`]: the cache of the core can have old words.
    lines: Vec<u32>,
    /// The reads of a word with a reserved bit (docs/memory-word.md, "format
    /// error").
    format_errors: Cell<u64>,
    /// A word can have wrong check bits: something stored it with them.
    wrong: bool,
}

impl Outside {
    fn stored(&self, a: usize) -> Stored {
        let w = self.region.read(a);
        if w & RESERVED != 0 {
            self.format_errors.set(self.format_errors.get() + 1);
        }
        Stored {
            data: W36::wrap(w & W36::MASK),
            check: (w >> CHECK_LSB) as u8 & 0o177,
        }
    }

    fn store(&mut self, a: usize, w: Stored) {
        let line = (a >> 3) as u32;
        if self.lines.last() != Some(&line) {
            self.lines.push(line);
        }
        let check = u64::from(w.check) << CHECK_LSB;
        self.region.write(a, check | w.data.get());
    }
}

/// The main memory of the KS10 with its controller: the words from
/// address 0, and the memory status register.
///
/// The words are in the process, or in a [`Region`] after [`Memory::move_to`].
/// The index operator is only for words in the process.
pub struct Memory {
    words: Vec<W36>,
    outside: Option<Outside>,
    /// The number of words, in the process or outside.
    len: usize,
    /// The stored check bits of each word whose check bits are not those
    /// of its data.
    wrong: BTreeMap<usize, u8>,
    status: MemStatus,
    /// The addresses of the device writes, if [`Memory::log_device_writes`]
    /// turned the log on: for a trace of the memory references
    /// (docs/mem-path-experiment.md, Part A).
    device_log: Option<Vec<u32>>,
    /// The words are in the process, no word has wrong check bits and no force
    /// check bit is set: a read
    /// is [`Read::Good`] and a write stores correct check bits. The test
    /// of the fast paths ([`Memory::read_fast`], [`Memory::write`]).
    plain: bool,
    device_reads: DeviceReads,
}

/// Device reads with an error, until [`Memory::take_device_bad`] and
/// [`Memory::take_device_corrected`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DeviceReads {
    /// Corrected data. MMCA CORRECTED DATA presets APR flag 29 with no
    /// gate for the cycles of the processor (MP00540 MMCA rev B1, E403;
    /// DPMB rev B, E147), so a device read sets it too **[estimate]**
    /// (basis: the drawings; the backplane wiring is not traced).
    corrected: bool,
    /// Bad data: the Unibus adapter sets "bad mem data" (MP00540 UBA4
    /// rev C, E76, E85). BAD DATA ERR of the processor sets only in a
    /// memory cycle of the processor (DPMC rev D, E4, E39).
    bad: bool,
}

impl Memory {
    /// A memory of `n` words of 0.
    pub fn new(n: usize) -> Self {
        Memory::from(vec![W36::ZERO; n])
    }

    /// Move the words with their check bits to `region`, which has at least the
    /// same number of words.
    pub fn move_to(&mut self, region: Box<dyn Region>) {
        let mut out = Outside {
            region,
            lines: Vec::new(),
            format_errors: Cell::new(0),
            wrong: !self.wrong.is_empty(),
        };
        for a in 0..self.len {
            out.store(a, self.stored(a));
        }
        self.outside = Some(out);
        self.words = Vec::new();
        self.wrong.clear();
        self.update_plain();
    }

    /// The lines of 8 words that changed in the [`Region`] since the last call,
    /// in order and each one once.
    pub fn take_lines(&mut self) -> Vec<u32> {
        let mut l = match &mut self.outside {
            Some(o) => std::mem::take(&mut o.lines),
            None => Vec::new(),
        };
        l.sort_unstable();
        l.dedup();
        l
    }

    /// True if [`Memory::take_lines`] has a line.
    pub fn has_lines(&self) -> bool {
        self.outside.as_ref().is_some_and(|o| !o.lines.is_empty())
    }

    /// The reads of a word that is not a word of the memory format.
    pub fn format_errors(&self) -> u64 {
        self.outside.as_ref().map_or(0, |o| o.format_errors.get())
    }

    /// The number of words.
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Keep only the words below `n`: the words at `n` and above are
    /// nonexistent memory. A larger `n` changes nothing.
    pub fn truncate(&mut self, n: usize) {
        self.words.truncate(n);
        self.len = self.len.min(n);
        self.wrong.retain(|&a, _| a < n);
        self.update_plain();
    }

    /// The data of each word, as stored.
    pub fn data(&self) -> Cow<'_, [W36]> {
        match &self.outside {
            None => Cow::Borrowed(&self.words),
            Some(o) => Cow::Owned((0..self.len).map(|a| o.stored(a).data).collect()),
        }
    }

    /// The data of word `a` as stored, or `None` past the end of the
    /// memory. No correction, and no change of the status register.
    pub fn get(&self, a: usize) -> Option<W36> {
        match &self.outside {
            None => self.words.get(a).copied(),
            Some(o) => (a < self.len).then(|| o.stored(a).data),
        }
    }

    /// The data of word `a` as stored. Panics past the end of the memory.
    pub fn word(&self, a: usize) -> W36 {
        self.stored(a).data
    }

    /// Word `a` as stored. Panics past the end of the memory.
    pub fn stored(&self, a: usize) -> Stored {
        if let Some(o) = &self.outside {
            assert!(a < self.len, "word {a:o} of the memory");
            return o.stored(a);
        }
        let data = self.words[a];
        let check = match self.wrong.get(&a) {
            Some(&c) => c,
            None => ecc::check_bits(data),
        };
        Stored { data, check }
    }

    /// A read of word `a` by a bus master: the correction and the status
    /// register. Panics past the end of the memory.
    #[inline]
    pub fn read(&mut self, a: usize) -> Read {
        match self.read_fast(a) {
            Some(w) => Read::Good(w),
            None => self.read_slow(a),
        }
    }

    /// The data of word `a` if no word of the memory has wrong check
    /// bits: then a read is [`Read::Good`] and changes nothing. `None`
    /// otherwise; the caller then uses [`Memory::read`]. Panics past the
    /// end of the memory.
    #[inline(always)]
    pub fn read_fast(&self, a: usize) -> Option<W36> {
        if self.plain {
            Some(self.words[a])
        } else {
            None
        }
    }

    fn read_slow(&mut self, a: usize) -> Read {
        let s = self.stored(a);
        if s.code() == 0 {
            Read::Good(s.data)
        } else {
            self.status.read_error(a, s)
        }
    }

    /// A read by a device (a Unibus adapter): as [`Memory::read`], or
    /// `None` past the end of the memory. The result is also noted for
    /// the adapter and the processor ([`Memory::take_device_bad`],
    /// [`Memory::take_device_corrected`]).
    pub fn device_read(&mut self, a: usize) -> Option<Read> {
        if a >= self.len() {
            return None;
        }
        let r = self.read(a);
        match r {
            Read::Good(_) => {}
            Read::Corrected(_) => self.device_reads.corrected = true,
            Read::Bad(_) => self.device_reads.bad = true,
        }
        Some(r)
    }

    /// A device can move a word at once in place of its two halves, with the same
    /// result: no word can have wrong check bits, and nothing logs each write.
    pub fn whole_words(&self) -> bool {
        let wrong = match &self.outside {
            Some(o) => o.wrong,
            None => !self.wrong.is_empty(),
        };
        !wrong && self.status.force == 0 && self.device_log.is_none()
    }

    /// Whether a device read gave bad data since the last call: for the
    /// Unibus adapter.
    pub fn take_device_bad(&mut self) -> bool {
        std::mem::take(&mut self.device_reads.bad)
    }

    /// Whether a device read gave corrected data since the last call: for
    /// APR flag 29 of the processor.
    pub fn take_device_corrected(&mut self) -> bool {
        std::mem::take(&mut self.device_reads.corrected)
    }

    /// A write of word `a` by a bus master, with the force check bits of
    /// the status register. Returns false past the end of the memory.
    #[inline]
    pub fn write(&mut self, a: usize, w: W36) -> bool {
        if self.plain {
            return self.set_plain(a, w);
        }
        let force = self.status.force;
        self.store_slow(a, w, force)
    }

    /// A write by a device (a Unibus adapter, the 8080): as
    /// [`Memory::write`], and an entry of the device log.
    pub fn device_write(&mut self, a: usize, w: W36) -> bool {
        let len = self.len();
        if let Some(log) = &mut self.device_log
            && a < len
        {
            log.push(a as u32);
        }
        self.write(a, w)
    }

    /// Turn the log of the device writes on or off.
    pub fn log_device_writes(&mut self, on: bool) {
        self.device_log = on.then(Vec::new);
    }

    /// The device writes since the last call.
    pub fn take_device_log(&mut self) -> Vec<u32> {
        self.device_log
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Store `w` in word `a` with correct check bits, without the force
    /// check bits: a deposit of the operator, a load. Returns false past
    /// the end of the memory.
    #[inline]
    pub fn set(&mut self, a: usize, w: W36) -> bool {
        if self.wrong.is_empty() && self.outside.is_none() {
            return self.set_plain(a, w);
        }
        self.store_slow(a, w, 0)
    }

    #[inline(always)]
    fn set_plain(&mut self, a: usize, w: W36) -> bool {
        match self.words.get_mut(a) {
            Some(m) => {
                *m = w;
                true
            }
            None => false,
        }
    }

    fn update_plain(&mut self) {
        self.plain = self.outside.is_none() && self.wrong.is_empty() && self.status.force == 0;
    }

    #[cold]
    #[inline(never)]
    fn store_slow(&mut self, a: usize, w: W36, force: u8) -> bool {
        if let Some(o) = &mut self.outside {
            let check = ecc::check_bits(w) ^ force;
            let ok = a < self.len;
            if ok {
                o.wrong |= force != 0;
                o.store(a, Stored { data: w, check });
            }
            return ok;
        }
        let Some(m) = self.words.get_mut(a) else {
            return false;
        };
        *m = w;
        if force != 0 {
            self.wrong.insert(a, ecc::check_bits(w) ^ force);
        } else {
            self.wrong.remove(&a);
        }
        self.update_plain();
        true
    }

    /// Store `ws` from word `a` on, with correct check bits. The words
    /// past the end are lost.
    pub fn set_from(&mut self, a: usize, ws: &[W36]) {
        for (k, &w) in ws.iter().enumerate() {
            self.set(a + k, w);
        }
    }

    /// Change bits of word `a` as stored: `data` (36 bits) and `check`
    /// (the check bits of [`crate::ecc`]) give the bits to complement.
    /// Returns false past the end of the memory.
    pub fn inject(&mut self, a: usize, data: W36, check: u8) -> bool {
        if a >= self.len() {
            return false;
        }
        let s = self.stored(a);
        let new = Stored {
            data: W36::wrap(s.data.get() ^ data.get()),
            check: (s.check ^ check) & 0o177,
        };
        if let Some(o) = &mut self.outside {
            o.wrong = true;
            o.store(a, new);
            return true;
        }
        self.words[a] = new.data;
        if new.code() == 0 {
            self.wrong.remove(&a);
        } else {
            self.wrong.insert(a, new.check);
        }
        self.update_plain();
        true
    }

    /// The words whose check bits are not those of their data: the
    /// address and the correction code. In a [`Region`], this reads each word.
    pub fn wrong_words(&self) -> impl Iterator<Item = (usize, u8)> + '_ {
        let outside = 0..if self.outside.is_some() { self.len } else { 0 };
        self.wrong
            .keys()
            .copied()
            .chain(outside)
            .map(|a| (a, self.stored(a).code()))
            .filter(|w| w.1 != 0)
    }

    /// The memory status register.
    pub fn status(&self) -> &MemStatus {
        &self.status
    }

    /// A write of the memory status register (I/O address 100000).
    pub fn write_status(&mut self, v: u64) {
        self.status.write(v);
        self.update_plain();
    }

    /// The bus RESET of the controller.
    pub fn reset(&mut self) {
        self.status.reset();
        self.update_plain();
    }

    /// The state of the controller for a checkpoint.
    pub fn controller_state(&self) -> ControllerState {
        ControllerState {
            status: self.status,
            wrong: self
                .wrong_words()
                .map(|(a, _)| (a as u32, self.stored(a).check))
                .collect(),
        }
    }

    /// Set the state of the controller from a checkpoint, after the data.
    pub fn set_controller_state(&mut self, s: &ControllerState) -> Result<(), String> {
        self.status = s.status;
        self.wrong.clear();
        for &(a, c) in &s.wrong {
            let a = a as usize;
            if a >= self.len() || c > 0o177 {
                return Err(format!("memory controller: word {a:o}, check bits {c:o}"));
            }
            if let Some(o) = &mut self.outside {
                let data = o.stored(a).data;
                o.wrong = true;
                o.store(a, Stored { data, check: c });
            } else {
                self.wrong.insert(a, c);
            }
        }
        self.update_plain();
        Ok(())
    }
}

impl From<Vec<W36>> for Memory {
    fn from(words: Vec<W36>) -> Self {
        Memory {
            len: words.len(),
            words,
            outside: None,
            wrong: BTreeMap::new(),
            status: MemStatus::default(),
            device_log: None,
            plain: true,
            device_reads: DeviceReads::default(),
        }
    }
}

/// The words of a clone are in the process.
impl Clone for Memory {
    fn clone(&self) -> Self {
        let mut m = Memory {
            words: self.data().into_owned(),
            outside: None,
            len: self.len,
            wrong: self
                .wrong_words()
                .map(|(a, _)| (a, self.stored(a).check))
                .collect(),
            status: self.status,
            device_log: self.device_log.clone(),
            plain: false,
            device_reads: self.device_reads,
        };
        m.update_plain();
        m
    }
}

/// The same words with the same check bits, and the same controller.
impl PartialEq for Memory {
    fn eq(&self, o: &Self) -> bool {
        let same = self.status == o.status && self.device_reads == o.device_reads;
        if self.outside.is_none() && o.outside.is_none() {
            return same && self.words == o.words && self.wrong == o.wrong;
        }
        same && self.len() == o.len() && (0..self.len()).all(|a| self.stored(a) == o.stored(a))
    }
}

impl Eq for Memory {}

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memory")
            .field("len", &self.len())
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Index<usize> for Memory {
    type Output = W36;

    /// The data of word `a`, as stored.
    #[inline]
    fn index(&self, a: usize) -> &W36 {
        &self.words[a]
    }
}

impl Index<std::ops::Range<usize>> for Memory {
    type Output = [W36];

    fn index(&self, r: std::ops::Range<usize>) -> &[W36] {
        &self.words[r]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DEC bit n of a word.
    fn bit(n: usize) -> W36 {
        W36::wrap(1 << (35 - n))
    }

    // EK-OKS10-TM-002 Table 5-6: one wrong data bit is corrected; the
    // status register holds the address and the code of the first error.
    // Table 5-5 gives the code 052 for data bit 25.
    #[test]
    fn one_wrong_data_bit_is_corrected_and_held() {
        let mut m = Memory::new(0o2000);
        let w = W36::wrap(0o123456_701234);
        m.set(0o1000, w);
        assert!(m.inject(0o1000, bit(25), 0));
        assert_eq!(m.read(0o1000), Read::Corrected(w));
        let st = m.status().read();
        assert_eq!(st >> 35 & 1, 1, "HOLD");
        assert_eq!(st >> 34 & 1, 0, "BAD DATA");
        assert_eq!(st >> 24 & 0o177, 0o052, "the code");
        assert_eq!(st & 0o17777777, 0o1000, "the address");
        // The word stays wrong: the controller writes nothing back.
        assert_eq!(m.stored(0o1000).code(), 0o052);
        // A second error does not replace the first.
        m.inject(0o1001, bit(0), 0);
        m.read(0o1001);
        assert_eq!(m.status().read() & 0o17777777, 0o1000);
        // A 1 in bit 0 clears HOLD.
        m.write_status(1 << 35);
        assert_eq!(m.status().read() >> 35, 0);
    }

    // Table 5-6: two wrong bits give bad data, as stored.
    #[test]
    fn two_wrong_bits_are_bad_data() {
        let mut m = Memory::new(16);
        m.inject(3, W36::wrap(bit(1).get() | bit(2).get()), 0);
        let stored = m[3];
        assert_eq!(m.read(3), Read::Bad(stored));
        assert_eq!(m.status().read() >> 34 & 3, 3, "HOLD and BAD DATA");
        assert!(!m.take_device_bad(), "a read of the processor");
        m.write_status(1 << 35);
        assert!(matches!(m.device_read(3), Some(Read::Bad(_))));
        assert!(!m.take_device_corrected());
        assert!(m.take_device_bad());
        assert!(!m.take_device_bad());
        assert_eq!(m.device_read(16), None);
    }

    // Table 5-6: a wrong check bit needs no correction.
    #[test]
    fn a_wrong_check_bit_is_corrected_data() {
        let mut m = Memory::new(16);
        m.set(5, W36::wrap(0o777));
        m.inject(5, W36::ZERO, 0o40);
        assert_eq!(m.read(5), Read::Corrected(W36::wrap(0o777)));
        assert_eq!(m.status().read() >> 24 & 0o177, 0o040);
    }

    // EK-0KS10-TM-001 page 5-56: each force bit complements its check bit
    // at a write; a write without force bits makes the word correct.
    #[test]
    fn force_bits_apply_to_each_write() {
        let mut m = Memory::new(16);
        m.write_status(0o052 << 1);
        m.write(1, W36::wrap(5));
        m.write(2, W36::wrap(6));
        assert_eq!(m.stored(1).code(), 0o052);
        assert_eq!(m.stored(2).code(), 0o052);
        // Code 052 is data bit 25: the read complements it.
        assert_eq!(m.read(1), Read::Corrected(W36::wrap(5 ^ 1 << 10)));
        m.write_status(0);
        m.write(1, W36::wrap(5));
        assert_eq!(m.read(1), Read::Good(W36::wrap(5)));
        assert_eq!(m.wrong_words().collect::<Vec<_>>(), vec![(2, 0o052)]);
        // A write of the last wrong word gives the fast path back.
        assert_eq!(m.read_fast(0), None);
        m.write(2, W36::wrap(6));
        assert_eq!(m.read_fast(0), Some(W36::ZERO));
    }

    // A deposit of the operator stores correct check bits.
    #[test]
    fn a_deposit_makes_the_word_correct() {
        let mut m = Memory::new(4);
        m.inject(1, bit(0), 0);
        m.inject(2, bit(0), 0);
        m.set(1, W36::wrap(7));
        assert_eq!(m.stored(1).code(), 0);
        assert_eq!(m.read(1), Read::Good(W36::wrap(7)));
        assert_eq!(m.wrong_words().count(), 1);
    }

    // KSREF rev 4: with ECC OFF, errors are detected and not corrected.
    // MP00540 MMC5: the word goes out as stored, ERROR HOLD sets, BAD
    // DATA does not.
    #[test]
    fn ecc_off_detects_and_does_not_correct() {
        let mut m = Memory::new(16);
        m.inject(7, bit(35), 0);
        m.inject(8, W36::wrap(3), 0);
        m.write_status(1);
        assert_eq!(m.read(8), Read::Good(W36::wrap(3)));
        let st = m.status().read();
        assert_eq!(st >> 34 & 3, 2, "HOLD, no BAD DATA");
        assert_eq!(st >> 31 & 1, 0, "ECC ON is 0");
        assert_eq!(st & 0o17777777, 8);
        assert_eq!(m.read(7), Read::Good(bit(35)));
    }

    #[test]
    fn each_code_of_one_data_bit_corrects_that_bit() {
        for n in 0..36 {
            let mut m = Memory::new(1);
            m.inject(0, bit(n), 0);
            assert_eq!(m.stored(0).code(), ecc::CODE_OF_BIT[n]);
            assert_eq!(m.read(0), Read::Corrected(W36::ZERO), "bit {n}");
        }
    }

    #[test]
    fn the_bus_reset_keeps_the_held_error() {
        let mut m = Memory::new(4);
        m.inject(2, bit(3), 0);
        m.read(2);
        m.write_status(0o376 | 1);
        m.reset();
        assert_eq!(m.status.force, 0);
        assert!(!m.status.ecc_off);
        assert!(m.status.hold);
    }

    #[test]
    fn the_controller_state_round_trips() {
        let mut m = Memory::new(8);
        m.inject(6, bit(9), 0o3);
        m.read(6);
        let s = m.controller_state();
        let mut n = Memory::new(8);
        n.set_from(0, &m.data());
        n.set_controller_state(&s).unwrap();
        assert_eq!(n, m);
        assert!(
            n.set_controller_state(&ControllerState {
                wrong: vec![(8, 1)],
                ..s
            })
            .is_err()
        );
    }

    // A truncated memory has no word at the new size and above, also no
    // word with wrong check bits there; the words below keep their data.
    #[test]
    fn truncate_drops_the_words_above() {
        let mut m = Memory::new(8);
        m.set(3, bit(35));
        m.inject(6, bit(9), 0o3);
        m.truncate(5);
        assert_eq!(m.len(), 5);
        assert_eq!(m.get(3), Some(bit(35)));
        assert_eq!(m.get(5), None);
        assert_eq!(m.wrong_words().count(), 0);
        assert!(!m.set(5, bit(0)));
        m.truncate(8);
        assert_eq!(m.len(), 5);
    }

    // Each check bit makes the parity of its data bits even
    // (EK-OKS10-TM-002 Figure 5-29).
    #[test]
    fn check_bits_are_the_parities_of_the_masks() {
        let mut x = 1u64;
        for _ in 0..10_000 {
            x = x
                .wrapping_mul(0x5851_F42D_4C95_7F2D)
                .wrapping_add(0x1405_7B7E_F767_814F);
            let d = x >> 28;
            let want = (0..7).map(|i| ((d & ecc::MASKS[i]).count_ones() as u8 & 1) << i);
            assert_eq!(ecc::check_bits(W36::wrap(d)), want.sum::<u8>(), "{d:o}");
        }
        for (n, code) in ecc::CODE_OF_BIT.into_iter().enumerate() {
            assert_eq!(ecc::check_bits(bit(n)), code, "bit {n}");
        }
    }

    struct Words(Vec<u64>);

    impl Region for Words {
        fn read(&self, a: usize) -> u64 {
            self.0[a]
        }
        fn write(&mut self, a: usize, w: u64) {
            self.0[a] = w;
        }
    }

    // The same accesses to words in the process and in a region give the same
    // results, also with force check bits, injected errors and ECC OFF.
    #[test]
    fn a_region_is_as_the_words_in_the_process() {
        const N: usize = 64;
        let mut x = 1u64;
        let mut next = move |n: u64| {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (x >> 33) % n
        };
        let mut a = Memory::new(N);
        for k in 0..N {
            a.set(k, W36::wrap(next(1 << 31) << 5 | k as u64));
        }
        a.inject(3, W36::wrap(1 << 20), 0);
        let mut b = a.clone();
        b.move_to(Box::new(Words(vec![!0; N + 8])));
        assert!(a == b && b == a);
        assert_eq!(b.take_lines(), (0..8).collect::<Vec<_>>());
        for _ in 0..20_000 {
            let k = next(N as u64 + 2) as usize;
            let w = W36::wrap(next(1 << 31) << 5);
            match next(16) {
                0..=4 if k < N => assert_eq!(a.read(k), b.read(k)),
                5 => assert_eq!(a.device_read(k), b.device_read(k)),
                6..=8 => assert_eq!(a.write(k, w), b.write(k, w)),
                9 => assert_eq!(a.device_write(k, w), b.device_write(k, w)),
                10 => assert_eq!(a.set(k, w), b.set(k, w)),
                11 => {
                    let (d, c) = (W36::wrap(1 << next(36)), 1 << next(7));
                    assert_eq!(a.inject(k, d, c), b.inject(k, d, c));
                }
                12 => {
                    let v = next(1 << 9) | next(2) << 35;
                    a.write_status(v);
                    b.write_status(v);
                }
                13 => {
                    a.reset();
                    b.reset();
                    assert_eq!(a.take_device_bad(), b.take_device_bad());
                    assert_eq!(a.take_device_corrected(), b.take_device_corrected());
                }
                14 => assert_eq!(a.get(k), b.get(k)),
                _ => assert_eq!(a.status().read(), b.status().read()),
            }
        }
        assert!(a == b && b.clone() == a);
        assert_eq!(a.controller_state(), b.controller_state());
        let state = a.controller_state();
        assert!(!state.wrong.is_empty());
        let mut c = Memory::new(N);
        c.move_to(Box::new(Words(vec![0; N])));
        c.set_from(0, &a.data());
        c.set_controller_state(&state).unwrap();
        assert_eq!(a.data(), c.data());
        assert_eq!(c.controller_state(), state);
        assert_eq!(b.format_errors(), 0);
    }

    #[test]
    fn a_reserved_bit_is_a_format_error() {
        let mut m = Memory::new(2);
        m.move_to(Box::new(Words(vec![0; 2])));
        if let Some(o) = &mut m.outside {
            o.region.write(1, 1 << 50 | 5);
        }
        assert_eq!(m.get(1), Some(W36::wrap(5)));
        assert_eq!(m.format_errors(), 1);
    }
}
