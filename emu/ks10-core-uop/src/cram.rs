//! The microword and the RAM file entry.
//!
//! A microword has 108 bits in the numbering of MICRO: bit 0 is the left
//! end (`.WIDTH/108`) **[microcode]** (ks10, "MICROCODE FIELDS"). The
//! control RAM holds only the fields that the RAM file carries; the other
//! bits (`STATE`, for example) exist only in the assembler.
//!
//! The RAM file entry of one control RAM word is three 36-bit words, 108
//! bits with bit 0 at the left end of the first word **[microcode]** (ks10,
//! ".RAMFILE"; micro, RAMFL4). [`fields::RAMFILE`] gives the place of each
//! field, each pad and each parity bit in it.

use pdp10::W36;

use crate::fields::{self, Field, RamItem, u};

/// The number of control RAM words **[its]** (cmds.m80, DMEM2CR: the
/// loader stops at CRAM address 4000).
pub const CRAM_WORDS: usize = 0o4000;

/// The mask of a 108-bit word.
const MASK108: u128 = (1u128 << fields::WIDTH) - 1;

/// Bits `first..first + width` of a 108-bit value, bit 0 at the left end.
fn bits(v: u128, first: u32, width: u32) -> u128 {
    (v >> (fields::WIDTH - first - width)) & ((1u128 << width) - 1)
}

/// `v` with bits `first..first + width` replaced by `x`.
fn with_bits(v: u128, first: u32, width: u32, x: u128) -> u128 {
    let shift = fields::WIDTH - first - width;
    let mask = ((1u128 << width) - 1) << shift;
    (v & !mask) | ((x << shift) & mask)
}

/// A microword: 108 bits, bit 0 at the left end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Microword(u128);

impl Microword {
    /// The microword with these 108 bits (bit 0 of the word is bit 107 of
    /// the integer). Higher bits are dropped.
    pub const fn from_bits(v: u128) -> Self {
        Microword(v & MASK108)
    }

    pub const fn bits(self) -> u128 {
        self.0
    }

    /// The value of a field.
    pub fn get(self, f: Field) -> u32 {
        bits(self.0, u32::from(f.first), width(f)) as u32
    }

    /// The microword with a field set to `v` (truncated to the field).
    pub fn with(self, f: Field, v: u32) -> Self {
        Microword(with_bits(
            self.0,
            u32::from(f.first),
            width(f),
            u128::from(v),
        ))
    }
}

fn width(f: Field) -> u32 {
    u32::from(f.last) - u32::from(f.first) + 1
}

/// Why a RAM file entry is not valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamError {
    /// A pad has bits that are not 0. `dest` is its first bit in the entry.
    Pad { dest: u8 },
    /// A parity bit is wrong. `dest` is its bit in the entry.
    Parity { dest: u8 },
}

/// The 108 bits of a RAM file entry.
fn entry_bits(words: [W36; 3]) -> u128 {
    words
        .iter()
        .fold(0u128, |acc, w| (acc << 36) | u128::from(w.get()))
}

/// The XOR of the entry bits in `ranges` (inclusive, bit 0 at the left).
fn xor_ranges(entry: u128, ranges: &[(u8, u8)]) -> u32 {
    ranges
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (u32::from(a), u32::from(b));
            bits(entry, a, b - a + 1).count_ones()
        })
        .sum::<u32>()
        & 1
}

/// The microword of a RAM file entry. The pads must be 0 and the parity
/// bits must be right.
pub fn from_ram_entry(words: [W36; 3]) -> Result<Microword, RamError> {
    let entry = entry_bits(words);
    // The pads first: a pad bit is also in a parity range, and a bad pad is
    // the more exact report.
    for item in fields::RAMFILE {
        if let RamItem::Pad { width, dest } = *item
            && bits(entry, u32::from(dest), u32::from(width)) != 0
        {
            return Err(RamError::Pad { dest });
        }
    }
    for item in fields::RAMFILE {
        // The parity bit is in its own ranges; with it, the XOR is 0 for
        // "ODD PARITY" and 1 for "EVEN PARITY".
        if let RamItem::Parity { odd, ranges, dest } = *item
            && xor_ranges(entry, ranges) != u32::from(!odd)
        {
            return Err(RamError::Parity { dest });
        }
    }
    Ok(entry_fields(entry))
}

/// The microword of the fields of a RAM file entry, without a check of
/// the pads and the parity bits.
fn entry_fields(entry: u128) -> Microword {
    let mut mw = Microword::default();
    for item in fields::RAMFILE {
        if let RamItem::Field { field, dest } = *item {
            let v = bits(entry, u32::from(dest), width(field));
            mw = Microword(with_bits(mw.0, u32::from(field.first), width(field), v));
        }
    }
    mw
}

/// The first RAM file entry bit of the 12 bits that diagnostic function
/// `function` (0 to 7) writes. The 8080 takes the RAM file entry of a
/// control RAM word from three memory words, 12 bits at a time: bits 24
/// to 35, 12 to 23 and 0 to 11 of the first two words, then bits 24 to 35
/// and 12 to 23 of the third, with the functions 7 down to 0 **[its]**
/// (cmds.m80, MEM2CRAM, BBLOOP). It does not send bits 0 to 11 of the
/// third word, the pad of 12 bits at entry bit 72 (`.RAMFILE`).
pub fn segment_first(function: u8) -> u32 {
    let k = 7 - u32::from(function & 7);
    36 * (k / 3) + 24 - 12 * (k % 3)
}

/// `mw` after a diagnostic write of `data` (12 bits) with function
/// `function` (0 to 7). The function selects a group of 12 control RAM
/// bits (EK-OKS10-TM-002 5.3.8, 5.4.6). The bits of each group are the
/// fields that `.RAMFILE` puts at the entry bits that the 8080 sends with
/// that function (`segment_first`) **[microcode]** **[its]**. The CRA4 and
/// CRM3 drawings give the groups too; the model does not take them from
/// there (docs/unknowns.md). The parity bits of the entry have no place
/// in the microword, and the model drops them.
pub fn write_segment(mw: Microword, function: u8, data: u16) -> Microword {
    let entry = entry_bits(to_ram_entry(mw));
    let entry = with_bits(
        entry,
        segment_first(function),
        12,
        u128::from(data & 0o7777),
    );
    entry_fields(entry)
}

/// The RAM file entry of a microword, as MICRO writes it (micro, PNTB90
/// and PNTB91): the fields, then each parity bit in the order of the
/// items.
pub fn to_ram_entry(mw: Microword) -> [W36; 3] {
    let mut entry = 0u128;
    for item in fields::RAMFILE {
        if let RamItem::Field { field, dest } = *item {
            let v = bits(mw.0, u32::from(field.first), width(field));
            entry = with_bits(entry, u32::from(dest), width(field), v);
        }
    }
    for item in fields::RAMFILE {
        if let RamItem::Parity { odd, ranges, dest } = *item {
            let p = xor_ranges(entry, ranges) ^ u32::from(!odd);
            entry ^= u128::from(p) << (fields::WIDTH - 1 - u32::from(dest));
        }
    }
    [
        W36::wrap((entry >> 72) as u64),
        W36::wrap((entry >> 36) as u64),
        W36::wrap(entry as u64),
    ]
}

/// The microword bits that the RAM file carries.
pub fn ram_mask() -> u128 {
    fields::RAMFILE.iter().fold(0u128, |m, item| match *item {
        RamItem::Field { field, .. } => {
            with_bits(m, u32::from(field.first), width(field), u128::MAX)
        }
        _ => m,
    })
}

/// Why a RAM file does not give a control RAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamFileError {
    /// The file has `0` words; it must have 3 for each control RAM word.
    Length(usize),
    /// The entry of control RAM word `addr` is not valid.
    Entry { addr: usize, error: RamError },
}

/// The control RAM from a RAM file (three words for each control RAM
/// word, in the order of the addresses).
pub fn cram_from_ram_file(words: &[W36]) -> Result<Vec<Microword>, RamFileError> {
    if words.len() != 3 * CRAM_WORDS {
        return Err(RamFileError::Length(words.len()));
    }
    words
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(addr, w)| from_ram_entry(*w).map_err(|error| RamFileError::Entry { addr, error }))
        .collect()
}

/// The microword that the 8080 puts into the control RAM from a RAM file
/// entry: the eight segments of MEM2CRAM. The 8080 does not look at the
/// pads or the parity bits **[its]** (cmds.m80, MEM2CRAM, BBLOOP), so this
/// function does not check them; [`ram_file_errors`] does.
pub fn ram_entry_microword(words: [W36; 3]) -> Microword {
    entry_fields(entry_bits(words))
}

/// The control RAM that the 8080 loads from a RAM file, with no check of
/// the pads and the parity bits. The file must have at least three words
/// for each control RAM word: the loader stops at address 4000, and words
/// after that are not read.
pub fn cram_from_ram_file_unchecked(words: &[W36]) -> Result<Vec<Microword>, RamFileError> {
    if words.len() < 3 * CRAM_WORDS {
        return Err(RamFileError::Length(words.len()));
    }
    Ok(words[..3 * CRAM_WORDS]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|w| ram_entry_microword(*w))
        .collect())
}

/// The entries of a RAM file with a bad pad or a bad parity bit, with the
/// address of each.
pub fn ram_file_errors(words: &[W36]) -> Vec<(usize, RamError)> {
    words
        .as_chunks::<3>()
        .0
        .iter()
        .take(CRAM_WORDS)
        .enumerate()
        .filter_map(|(addr, w)| from_ram_entry(*w).err().map(|e| (addr, e)))
        .collect()
}

/// The RAM file of a control RAM: three words for each control RAM word,
/// with the parity bits of `.RAMFILE`.
pub fn ram_file_of(cram: &[Microword]) -> Vec<W36> {
    cram.iter().flat_map(|mw| to_ram_entry(*mw)).collect()
}

/// The control RAM of a MICRO listing. A line `U aaaa, ` followed by nine
/// groups of four octal digits gives the 108 bits of the word at address
/// aaaa **[microcode]** (micro, the listing format of the U lines; the same
/// in the ITS listing `MCR 262` and in the DEC listings `KS10.MCR`). The
/// other addresses have the word 0, as in the RAM file. A word with a bit
/// outside the fields of the RAM file, an address that is not in the
/// control RAM, or a second word for an address is an error.
pub fn cram_from_listing(text: &str) -> Result<Vec<Microword>, String> {
    let mut cram = vec![Microword::default(); CRAM_WORDS];
    let mut seen = vec![false; CRAM_WORDS];
    let mut words = 0;
    for (n, line) in text.lines().enumerate() {
        let Some(rest) = line.strip_prefix("U ") else {
            continue;
        };
        // The cross reference has lines "U aaaa<TAB>..." without a comma.
        let Some((addr, tail)) = rest.split_once(", ") else {
            continue;
        };
        let line_no = n + 1;
        let addr = usize::from_str_radix(addr, 8)
            .map_err(|_| format!("line {line_no}: address \"{addr}\" is not octal"))?;
        let groups: Vec<&str> = tail
            .split(['\t', ' ', ';'])
            .next()
            .unwrap_or("")
            .split(',')
            .collect();
        if groups.len() != 9
            || groups
                .iter()
                .any(|g| g.len() != 4 || !g.bytes().all(|b| (b'0'..=b'7').contains(&b)))
        {
            return Err(format!(
                "line {line_no}: nine groups of four octal digits expected"
            ));
        }
        let bits = u128::from_str_radix(&groups.concat(), 8)
            .map_err(|_| format!("line {line_no}: a bad word"))?;
        if addr >= CRAM_WORDS {
            return Err(format!(
                "line {line_no}: address {addr:o} is not in the control RAM"
            ));
        }
        if seen[addr] {
            return Err(format!("line {line_no}: a second word for {addr:04o}"));
        }
        if bits & !ram_mask() != 0 {
            return Err(format!(
                "line {line_no}: word {addr:04o} has bits outside the fields of the RAM file"
            ));
        }
        seen[addr] = true;
        cram[addr] = Microword::from_bits(bits);
        words += 1;
    }
    if words == 0 {
        return Err("no U lines: not a MICRO listing".into());
    }
    Ok(cram)
}

/// The control RAM of a MICRO load file (`KS10.ULD` of the DEC microcode).
/// A line `[aaaa]=` followed by 36 octal digits gives the 108 bits of
/// the word at address aaaa **[microcode]** (the U words of the ULD files
/// of V117, V123 and V130; the field definitions before them have other
/// forms). The rules of [`cram_from_listing`] apply.
pub fn cram_from_uld(text: &str) -> Result<Vec<Microword>, String> {
    let mut cram = vec![Microword::default(); CRAM_WORDS];
    let mut seen = vec![false; CRAM_WORDS];
    let mut words = 0;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix('[') else {
            continue;
        };
        let Some((addr, digits)) = rest.split_once("]=") else {
            continue;
        };
        let line_no = n + 1;
        let addr = usize::from_str_radix(addr, 8)
            .map_err(|_| format!("line {line_no}: address \"{addr}\" is not octal"))?;
        if digits.len() != 36 || !digits.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
            return Err(format!("line {line_no}: 36 octal digits expected"));
        }
        let bits =
            u128::from_str_radix(digits, 8).map_err(|_| format!("line {line_no}: a bad word"))?;
        if addr >= CRAM_WORDS {
            return Err(format!(
                "line {line_no}: address {addr:o} is not in the control RAM"
            ));
        }
        if seen[addr] {
            return Err(format!("line {line_no}: a second word for {addr:04o}"));
        }
        if bits & !ram_mask() != 0 {
            return Err(format!(
                "line {line_no}: word {addr:04o} has bits outside the fields of the RAM file"
            ));
        }
        seen[addr] = true;
        cram[addr] = Microword::from_bits(bits);
        words += 1;
    }
    if words == 0 {
        return Err("no [aaaa]= lines: not a MICRO load file".into());
    }
    Ok(cram)
}

/// The words of a RAM file in a file of the host, in one of three forms:
/// 8 bytes for each word, little-endian (the disk image format); 5
/// bytes of 7 bits with bit 35 in the eighth bit of the fifth byte (the
/// files that `t10backup` writes, `ks10_machine::sav::words`); 5 bytes of
/// the core dump format (a word of a tape image: bits 0 to 31 in four
/// bytes, bits 32 to 35 in the low half of the fifth). The two forms of 5
/// bytes have the same length, so the form is the one in which all
/// entries have good parity bits and pads.
fn ram_file_words(bytes: &[u8]) -> Result<(Vec<W36>, &'static str), String> {
    let n = 3 * CRAM_WORDS;
    if bytes.len() == 8 * n {
        let words = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| W36::wrap(u64::from_le_bytes(*b)))
            .collect();
        return Ok((words, "RAM file, 8 bytes for each word"));
    }
    if bytes.len() != 5 * n {
        return Err(format!(
            "{} bytes: a MICRO listing, or a RAM file of {n} words ({} or {} bytes) expected",
            bytes.len(),
            5 * n,
            8 * n
        ));
    }
    let seven = ks10_machine::sav::words(bytes);
    let dump: Vec<W36> = bytes
        .as_chunks::<5>()
        .0
        .iter()
        .map(|b| {
            W36::wrap(
                (u64::from(b[0]) << 28)
                    | (u64::from(b[1]) << 20)
                    | (u64::from(b[2]) << 12)
                    | (u64::from(b[3]) << 4)
                    | u64::from(b[4] & 0o17),
            )
        })
        .collect();
    let (e7, ed) = (ram_file_errors(&seven).len(), ram_file_errors(&dump).len());
    match (e7, ed) {
        (0, _) => Ok((seven, "RAM file, 5 bytes of 7 bits for each word")),
        (_, 0) => Ok((dump, "RAM file, core dump format")),
        _ => Err(format!(
            "a RAM file of 5 bytes for each word, but {e7} entries (7-bit bytes) or {ed} entries (core dump) have a bad parity bit or pad"
        )),
    }
}

/// The control RAM of a file of the host: a MICRO listing (U lines), or a
/// RAM file ([`ram_file_words`]). A RAM file must have good parity bits
/// and pads in all entries: a file with errors is most likely a bad copy.
/// The second value names the form.
pub fn cram_from_file(bytes: &[u8]) -> Result<(Vec<Microword>, &'static str), String> {
    let text = String::from_utf8_lossy(bytes);
    if text.lines().any(|l| l.starts_with("U ")) && bytes.is_ascii() {
        return Ok((cram_from_listing(&text)?, "MICRO listing"));
    }
    if text.lines().any(|l| l.starts_with("[0000]=")) && bytes.is_ascii() {
        return Ok((cram_from_uld(&text)?, "MICRO load file"));
    }
    let (words, form) = ram_file_words(bytes)?;
    let bad = ram_file_errors(&words);
    if let Some((addr, e)) = bad.first() {
        return Err(format!(
            "{form}: {} entries have a bad parity bit or pad, the first at {addr:04o} ({e:?})",
            bad.len()
        ));
    }
    Ok((
        cram_from_ram_file_unchecked(&words).map_err(|e| format!("{e:?}"))?,
        form,
    ))
}

/// A class of the check of a control RAM before the PS loads it
/// (archive/ucode-core/docs/pl-core.md, decisions 12 and 40): a word that the decisions of
/// step R2 define and that no supported microcode has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningClass {
    /// DP depends on D, and the DBus takes DP: DBUS 1, or a DBM input
    /// that takes DP or SCAD of DP (decision 30). The bits of DP outside
    /// an inserted byte are not in this class: the macro `[]_FE` of the
    /// supported microcodes takes them (decision 30).
    DpOfD,
    /// `RAMADR` 7 or `SPEC/FLAGS` with a DBM other than 7 (decision 31).
    NumberField,
    /// `RAMADR` 1 with an ACALU other than 62 (decision 40).
    Acalu,
    /// A DISP that selects DIAG ADR (decision 37).
    DiagAddress,
    /// SPEC 35, 55 or 75: `SPEC/NICOND` with a load of the APR enables or
    /// EXP TEST (decision 32).
    NicondLoad,
}

/// A warning of [`warnings`]: the address of the word, its class and a
/// text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub address: usize,
    pub class: WarningClass,
    pub text: String,
}

/// DP in each half (bits 00–17, 18–35) depends on D: DEST is not A, a
/// source of the half uses D, and the function is not constant in D. AND
/// and NOT R AND S with the source DZ give 0 for each D. With MULTI PREC
/// or DIVIDE the weight-1 bit of the function can be 1 (DPE5 E503). In a
/// sum, the right half reaches the left half through the carry unless
/// `SPEC/INHCRY18`.
fn dp_of_d(w: Microword) -> (bool, bool) {
    let g = |f| w.get(f);
    if g(u::DEST) == 0 {
        return (false, false);
    }
    let ad = g(u::AD);
    let f0 = (ad >> 3) as u8;
    let funcs = if g(u::MULTI_PREC) != 0 || g(u::DIVIDE) != 0 {
        [f0, f0 | 1]
    } else {
        [f0, f0]
    };
    let half = |src: u32| {
        crate::alu::uses_d(src as u8) && !(src == 7 && funcs.iter().all(|&f| f == 4 || f == 5))
    };
    let (left, right) = (half(ad & 7), half(g(u::RSRC)));
    let spec = g(u::SPEC);
    let inhibit_18 = spec >> 3 & 4 != 0 && spec & 7 == 0;
    let sum = funcs.iter().any(|&f| f <= 2);
    (left || (right && sum && !inhibit_18), right)
}

/// The halves of DP that SCAD takes through SCADA and SCADB (M8621-0-DPM3
/// rev B; `Machine::scad`). SCAD 0 (A*2), 6 (A-1) and 7 (A) do not take
/// SCADB.
fn scad_dp(w: Microword) -> (bool, bool) {
    let a = match w.get(u::SCADA) {
        // PTR44: DP 06. BYTE1, BYTE2: DP 00–13. BYTE3: DP 14–20.
        2..=4 => (true, false),
        5 => (true, true),
        // BYTE4, BYTE5: DP 21–34.
        6 | 7 => (false, true),
        _ => (false, false),
    };
    let b = match (w.get(u::SCAD), w.get(u::SCADB)) {
        (0 | 6 | 7, _) => (false, false),
        // EXP: DP 00–08. SIZE: DP 06–11.
        (_, 1 | 3) => (true, false),
        // SHIFT: DP 18, 28–35.
        (_, 2) => (false, true),
        _ => (false, false),
    };
    (a.0 || b.0, a.1 || b.1)
}

/// The halves of DP that the DBus takes (`Machine::dbus`, `Machine::dbm`),
/// without the bits outside an inserted byte.
fn dbus_dp(w: Microword) -> (bool, bool) {
    let scad = scad_dp(w);
    match w.get(u::DBUS) {
        1 => (true, true),
        3 => match w.get(u::DBM) {
            0 => scad,
            // DP 35.
            1 => (scad.0, true),
            // DP 09–17.
            2 => (true, scad.1),
            3 if matches!(w.get(u::SPEC) & 7, 0 | 6 | 7) => (true, true),
            3 => scad,
            4 => (true, true),
            _ => (false, false),
        },
        _ => (false, false),
    }
}

/// The warnings of the check of a control RAM before the PS loads it
/// (archive/ucode-core/docs/pl-core.md, decisions 12 and 40): one for each word in each class
/// of [`WarningClass`]. A word of all 0 bits is a place that the assembly
/// did not fill; the check skips it. The control RAMs of the supported
/// microcodes give no warning.
///
/// The check reads the fields of each word alone. It has no class for a
/// read of an E603 line after a word that does not drive it: the
/// predecessors of a word depend on the dispatch ROM word of the path (the
/// IR), on DP and on the stack, which the fields do not give. A scan that
/// takes each dispatch ROM word at each dispatch, and returns to the call
/// sites whose callee reaches the return, finds such paths in each
/// supported microcode **[measured]** 2026-11-30 (ITS 1052 and 3111, V117
/// 0473 and 3214, V123 and V130 0473). The scan goes, for example, from
/// the `B DISP` of the I/O instructions (ITS 1614) to a `RETURN [4]`
/// (2133) without its CALL, a path that another dispatch ROM word gives.
pub fn warnings(cram: &[Microword]) -> Vec<Warning> {
    let mut v = Vec::new();
    let mut warn = |address: usize, class: WarningClass, text: String| {
        v.push(Warning {
            address,
            class,
            text,
        })
    };
    for (a, &w) in cram.iter().enumerate().filter(|(_, w)| w.bits() != 0) {
        let g = |f| w.get(f);
        let (dep, takes) = (dp_of_d(w), dbus_dp(w));
        if (dep.0 && takes.0) || (dep.1 && takes.1) {
            warn(
                a,
                WarningClass::DpOfD,
                format!(
                    "DP depends on D (AD {:o}, RSRC {}, DEST {}) and the DBus takes it (DBUS {}, DBM {})",
                    g(u::AD),
                    g(u::RSRC),
                    g(u::DEST),
                    g(u::DBUS),
                    g(u::DBM)
                ),
            );
        }
        let spec = g(u::SPEC);
        let flags = spec >> 3 & 4 != 0 && spec & 7 == 6;
        if (g(u::RAMADR) == 7 || flags) && g(u::DBM) != 7 {
            let what = if flags { "SPEC/FLAGS" } else { "RAMADR 7" };
            let text = format!("{what} with DBM {}", g(u::DBM));
            warn(a, WarningClass::NumberField, text);
        }
        if g(u::RAMADR) == 1 && g(u::ACALU) != 0o62 {
            let text = format!("RAMADR 1 with ACALU {:o}", g(u::ACALU));
            warn(a, WarningClass::Acalu, text);
        }
        let disp = g(u::DISP);
        let (en, sel) = (disp >> 3, disp & 7);
        if (en & 2 == 0 && sel & 3 == 0) || (en & 1 == 0 && sel == 0) {
            warn(
                a,
                WarningClass::DiagAddress,
                format!("DISP {disp:02o} selects DIAG ADR"),
            );
        }
        if matches!(spec, 0o35 | 0o55 | 0o75) {
            warn(a, WarningClass::NicondLoad, format!("SPEC {spec:02o}"));
        }
    }
    v.sort_by_key(|w| (w.address, w.class));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fields::u;

    // The check of decision 40 gives no warning for the ITS microcode
    // (archive/ucode-core/docs/pl-core.md, decisions 30 to 40: each class is a word that no
    // supported microcode has). tests/diag.rs checks the DEC microcodes.
    #[test]
    fn the_its_microcode_gives_no_warning() {
        let mut c = vec![Microword::default(); CRAM_WORDS];
        for &(a, w) in crate::ucode::CRAM {
            c[usize::from(a)] = Microword::from_bits(w);
        }
        assert_eq!(warnings(&c), []);
    }

    // One word of each class, and words next to each class that give no
    // warning.
    #[test]
    fn a_word_of_each_class_gives_its_warning() {
        // J 1 and no dispatch: a word that gives no warning.
        let base = Microword::from_bits(0).with(u::DISP, 0o70).with(u::J, 1);
        let class = |w: Microword| -> Vec<WarningClass> {
            let mut c = vec![Microword::default(); CRAM_WORDS];
            c[0o100] = w;
            warnings(&c)
                .into_iter()
                .inspect(|x| assert_eq!(x.address, 0o100))
                .map(|x| x.class)
                .collect()
        };
        use WarningClass as C;
        assert_eq!(class(base), []);
        // ADD of D and A (AD 05, RSRC 5), DEST 1, DBUS 1 (decision 30).
        let add = base
            .with(u::AD, 0o05)
            .with(u::RSRC, 5)
            .with(u::DEST, 1)
            .with(u::DBUS, 1);
        assert_eq!(class(add), [C::DpOfD]);
        // DEST 0 (Y is A), or AND with the source DZ: Y does not depend
        // on D.
        assert_eq!(class(add.with(u::DEST, 0)), []);
        assert_eq!(class(add.with(u::AD, 0o47).with(u::RSRC, 7)), []);
        // A sum with D in the right half reaches the left half, and DBM 2
        // takes DP 09-17; AND does not carry, and SPEC/INHCRY18 stops it.
        let left = add.with(u::AD, 0o01).with(u::DBUS, 3).with(u::DBM, 2);
        assert_eq!(class(left), [C::DpOfD]);
        assert_eq!(class(left.with(u::AD, 0o41)), []);
        assert_eq!(class(left.with(u::SPEC, 0o40)), []);
        // DBM 3 with a byte insertion: the bits outside the byte are not
        // in the class, SCAD of DP is (SCADB SHIFT: DP 18, 28-35).
        let byte = add.with(u::DBUS, 3).with(u::DBM, 3).with(u::SPEC, 5);
        assert_eq!(class(byte), []);
        assert_eq!(class(byte.with(u::SCADB, 2).with(u::SCAD, 4)), [C::DpOfD]);
        assert_eq!(class(byte.with(u::SPEC, 0)), [C::DpOfD]);
        // SCAD 0 (A*2), 6 (A-1) and 7 (A) do not take SCADB: with SCADA #
        // (1), SCAD of DBM 0 does not depend on DP.
        let scad = add.with(u::DBUS, 3).with(u::DBM, 0).with(u::SCADA, 1);
        assert_eq!(class(scad.with(u::SCADB, 2).with(u::SCAD, 4)), [C::DpOfD]);
        for f in [0, 6, 7] {
            for b in [1, 2, 3] {
                assert_eq!(
                    class(scad.with(u::SCADB, b).with(u::SCAD, f)),
                    [],
                    "SCAD {f} SCADB {b}"
                );
            }
        }
        // RAMADR 7 and SPEC/FLAGS with a DBM other than 7 (decision 31).
        assert_eq!(class(base.with(u::RAMADR, 7).with(u::DBM, 7)), []);
        assert_eq!(
            class(base.with(u::RAMADR, 7).with(u::DBM, 6)),
            [C::NumberField]
        );
        let flags = base.with(u::SPEC, 0o46);
        assert_eq!(class(flags.with(u::DBM, 7)), []);
        assert_eq!(class(flags.with(u::DBM, 0)), [C::NumberField]);
        // RAMADR 1 with ACALU other than 62 (decision 40).
        let ramadr_1 = base.with(u::RAMADR, 1).with(u::DBM, 7);
        assert_eq!(class(ramadr_1.with(u::ACALU, 0o62)), []);
        assert_eq!(class(ramadr_1.with(u::ACALU, 0o25)), [C::Acalu]);
        // A DISP that selects DIAG ADR (decision 37): group 20 with select
        // 0 or 4, group 10 with select 0. DISP 41 (RETURN) does not.
        for disp in [0o00, 0o04, 0o14, 0o60, 0o44] {
            assert_eq!(
                class(base.with(u::DISP, disp)),
                [C::DiagAddress],
                "DISP {disp:o}"
            );
        }
        for disp in [0o41, 0o12, 0o64, 0o37] {
            assert_eq!(class(base.with(u::DISP, disp)), [], "DISP {disp:o}");
        }
        // SPEC 35, 55 and 75 (decision 32).
        for spec in [0o35, 0o55, 0o75] {
            assert_eq!(
                class(base.with(u::SPEC, spec)),
                [C::NicondLoad],
                "SPEC {spec:o}"
            );
        }
        assert_eq!(class(base.with(u::SPEC, 0o15)), []);
        // A word of all 0 bits is not checked.
        assert_eq!(warnings(&vec![Microword::default(); CRAM_WORDS]), []);
    }

    #[test]
    fn a_file_of_the_host_gives_the_control_ram_in_each_form() {
        let mut c = vec![Microword::default(); CRAM_WORDS];
        for &(a, w) in crate::ucode::CRAM {
            c[usize::from(a)] = Microword::from_bits(w);
        }
        let words = ram_file_of(&c);
        let eight: Vec<u8> = words.iter().flat_map(|w| w.get().to_le_bytes()).collect();
        let seven: Vec<u8> = words
            .iter()
            .flat_map(|w| {
                let v = w.get();
                [
                    (v >> 29) as u8 & 0o177,
                    (v >> 22) as u8 & 0o177,
                    (v >> 15) as u8 & 0o177,
                    (v >> 8) as u8 & 0o177,
                    ((v >> 1) as u8 & 0o177) | ((v as u8 & 1) << 7),
                ]
            })
            .collect();
        let dump: Vec<u8> = words
            .iter()
            .flat_map(|w| {
                let v = w.get();
                [
                    (v >> 28) as u8,
                    (v >> 20) as u8,
                    (v >> 12) as u8,
                    (v >> 4) as u8,
                    v as u8 & 0o17,
                ]
            })
            .collect();
        for (bytes, form) in [(eight, "8 bytes"), (seven, "7 bits"), (dump, "core dump")] {
            let (got, f) = cram_from_file(&bytes).unwrap();
            assert!(f.contains(form), "{f}");
            assert_eq!(got, c, "{form}");
        }
        // A copy that lost bit 35 of each word.
        let lost: Vec<u8> = words
            .iter()
            .flat_map(|w| {
                let v = w.get() & !1;
                [
                    (v >> 29) as u8 & 0o177,
                    (v >> 22) as u8 & 0o177,
                    (v >> 15) as u8 & 0o177,
                    (v >> 8) as u8 & 0o177,
                    (v >> 1) as u8 & 0o177,
                ]
            })
            .collect();
        assert!(cram_from_file(&lost).unwrap_err().contains("bad parity"));
        assert!(cram_from_file(&[0; 7]).unwrap_err().contains("expected"));
    }

    /// The U line of a word, as MICRO writes it.
    fn u_line(addr: usize, w: u128) -> String {
        let digits = format!("{w:036o}");
        let groups: Vec<&str> = (0..9).map(|k| &digits[4 * k..4 * k + 4]).collect();
        format!("U {addr:04o}, {}\t; 1\tcomment", groups.join(","))
    }

    #[test]
    fn a_listing_of_the_its_microcode_gives_its_control_ram() {
        let mut text = String::from("; a header\n");
        for &(a, w) in crate::ucode::CRAM {
            text += &u_line(usize::from(a), w);
            text += "\n";
            // A line of the cross reference.
            text += &format!("U {a:04o}\t\t2151:\t7947:\n");
        }
        let cram = cram_from_listing(&text).unwrap();
        let mut want = vec![Microword::default(); CRAM_WORDS];
        for &(a, w) in crate::ucode::CRAM {
            want[usize::from(a)] = Microword::from_bits(w);
        }
        assert_eq!(cram, want);
    }

    #[test]
    fn a_load_file_of_the_its_microcode_gives_its_control_ram() {
        let mut text = String::from("RADIX 8\nFIELD A=<26:29>\n PC=1\nADDRESS J=<0:11>\n");
        let mut want = vec![Microword::default(); CRAM_WORDS];
        for &(a, w) in crate::ucode::CRAM {
            text += &format!("[{a:04o}]={w:036o}\r\n");
            want[usize::from(a)] = Microword::from_bits(w);
        }
        text += "END\n";
        assert_eq!(cram_from_uld(&text).unwrap(), want);
        assert_eq!(
            cram_from_file(text.as_bytes()).unwrap(),
            (want, "MICRO load file")
        );
        assert!(
            cram_from_uld("[0001]=0123\n")
                .unwrap_err()
                .contains("36 octal")
        );
        assert!(cram_from_uld("RADIX 8\n").is_err());
        let one = format!("[0005]={:036o}\n", 0);
        assert!(
            cram_from_uld(&format!("{one}{one}"))
                .unwrap_err()
                .contains("second")
        );
    }

    #[test]
    fn a_bad_listing_is_an_error() {
        assert!(cram_from_listing("; nothing\n").is_err());
        let one = u_line(5, 0);
        assert!(
            cram_from_listing(&format!("{one}\n{one}\n"))
                .unwrap_err()
                .contains("second")
        );
        assert!(
            cram_from_listing(&u_line(0o4000, 0))
                .unwrap_err()
                .contains("not in")
        );
        assert!(
            cram_from_listing("U 0001, 0002,3771\n")
                .unwrap_err()
                .contains("nine")
        );
        let outside = !ram_mask() & MASK108;
        if outside != 0 {
            let bit = outside & outside.wrapping_neg();
            assert!(
                cram_from_listing(&u_line(1, bit))
                    .unwrap_err()
                    .contains("outside")
            );
        }
    }

    #[test]
    fn the_unchecked_load_keeps_the_fields_and_drops_the_parity() {
        let mw = Microword::from_bits(0o123456701234567012345670123456701234 & ram_mask());
        let mut e = to_ram_entry(mw);
        assert_eq!(ram_entry_microword(e), mw);
        // A wrong bit 35 of the third word (the last bit of DISP_HIGH in
        // the RAM file) changes the field and makes the parity wrong.
        e[2] = W36::wrap(e[2].get() ^ 1);
        assert_ne!(ram_entry_microword(e), mw);
        let mut words = ram_file_of(&vec![Microword::default(); CRAM_WORDS]);
        words[3 * 7..3 * 7 + 3].copy_from_slice(&e);
        let errors = ram_file_errors(&words);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].0, 7);
        assert_eq!(
            cram_from_ram_file_unchecked(&words).unwrap()[7],
            ram_entry_microword(e)
        );
        assert!(cram_from_ram_file_unchecked(&words[..30]).is_err());
    }

    #[test]
    fn the_ram_file_layout_fills_108_bits_without_overlap() {
        let mut used = 0u128;
        for item in fields::RAMFILE {
            let (dest, w) = match *item {
                RamItem::Field { field, dest } => (dest, width(field)),
                RamItem::Pad { width, dest } => (dest, u32::from(width)),
                RamItem::Parity { dest, .. } => (dest, 1),
            };
            let m = with_bits(0, u32::from(dest), w, u128::MAX);
            assert_eq!(used & m, 0, "overlap at {dest}");
            used |= m;
        }
        assert_eq!(used, MASK108);
    }

    #[test]
    fn a_field_reads_back_what_was_written() {
        let mw = Microword::default().with(u::J, 0o3777).with(u::AD, 0o55);
        assert_eq!(mw.get(u::J), 0o3777);
        assert_eq!(mw.get(u::AD), 0o55);
        assert_eq!(mw.bits() >> 96, 0o3777);
    }

    #[test]
    fn an_entry_decodes_to_its_microword() {
        // A pattern over all the bits that the RAM file carries.
        let mw = Microword::from_bits(0o123456701234567012345670123456701234 & ram_mask());
        let e = to_ram_entry(mw);
        assert_eq!(from_ram_entry(e), Ok(mw));
        assert_eq!(
            from_ram_entry(to_ram_entry(Microword::default())),
            Ok(Microword::default())
        );
    }

    #[test]
    fn eight_segments_in_the_order_of_mem2cram_give_the_microword() {
        // MEM2CRAM (cmds.m80): from each memory word, bits 24-35, then
        // 12-23, then 0-11 (only for the first two words), with the
        // functions 7, 6, 5, ... 0.
        let mw = Microword::from_bits(0o765432107654321076543210765432107654 & ram_mask());
        let words = to_ram_entry(mw);
        let mut pieces = Vec::new();
        for (k, w) in words.iter().enumerate() {
            let slices: &[u32] = if k < 2 { &[24, 12, 0] } else { &[24, 12] };
            for &first in slices {
                pieces.push(w.field(first, first + 11) as u16);
            }
        }
        assert_eq!(pieces.len(), 8);
        let mut got = Microword::default();
        for (piece, function) in pieces.iter().zip((0..8u8).rev()) {
            got = write_segment(got, function, *piece);
        }
        assert_eq!(got, mw);
        // One segment changes only its own bits.
        let one = write_segment(Microword::default(), 0, 0o7777);
        assert_eq!(one, entry_fields(with_bits(0, 84, 12, 0o7777)));
    }

    #[test]
    fn a_wrong_parity_bit_or_pad_is_found() {
        let mw = Microword::default().with(u::J, 1);
        let e = to_ram_entry(mw);
        for item in fields::RAMFILE {
            let (dest, want) = match *item {
                RamItem::Parity { dest, .. } => (dest, RamError::Parity { dest }),
                RamItem::Pad { dest, .. } => (dest, RamError::Pad { dest }),
                RamItem::Field { .. } => continue,
            };
            let flip = 1u128 << (fields::WIDTH - 1 - u32::from(dest));
            let bad = entry_bits(e) ^ flip;
            let words = [
                W36::wrap((bad >> 72) as u64),
                W36::wrap((bad >> 36) as u64),
                W36::wrap(bad as u64),
            ];
            assert_eq!(from_ram_entry(words), Err(want));
        }
    }

    #[test]
    fn a_ram_file_has_three_words_for_each_cram_word() {
        assert_eq!(
            cram_from_ram_file(&[W36::ZERO; 5]),
            Err(RamFileError::Length(5))
        );
        let words = vec![W36::ZERO; 3 * CRAM_WORDS];
        assert_eq!(cram_from_ram_file(&words).map(|c| c.len()), Ok(CRAM_WORDS));
    }
}
