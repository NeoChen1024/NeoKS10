//! `ks10-core-soft` follows the core: it does the instruction of each
//! record and compares the result (docs/core.md, "The comparison").

use std::collections::BTreeMap;

use ks10_core_soft::apr::Pi;
use ks10_core_soft::flags::Flags;
use ks10_core_soft::pager;
use ks10_core_soft::{Machine, Stop};
use pdp10::{Half, W36};

use crate::bench::{Bench, Cause, Record, Run};
use ks10_core_pl::state::State;

/// The writes of memory of the last step, also if it did not end.
fn writes(m: &Machine) -> Vec<u32> {
    let refs = m.debug.refs.iter().flatten();
    let refs = refs.filter(|r| r.1).map(|r| r.0);
    refs.chain(m.debug.phys.iter().flatten().copied()).collect()
}

/// The last step did not end, and the case ends here: the core gets the memory.
pub fn abandon(m: &mut Machine, b: &mut Bench, out: &Run) -> Result<(), String> {
    let left = out.divided.iter().flat_map(|r| &r.mem).map(|w| w.0);
    for a in writes(m).into_iter().chain(left) {
        if (a as usize) < m.mem.len() {
            b.copy(m, a)?;
        }
    }
    Ok(())
}

/// Forget the references of the last step.
fn clear(m: &mut Machine) {
    if let Some(r) = &mut m.debug.refs {
        r.clear();
    }
    if let Some(r) = &mut m.debug.phys {
        r.clear();
    }
}

/// The writes of memory of one step.
fn step(m: &mut Machine) -> Result<Vec<u32>, Stop> {
    clear(m);
    m.step()?;
    Ok(writes(m))
}

/// The most instructions that the core can do before `ks10-core-soft` must do
/// the work of a device.
pub fn most(m: &Machine) -> u64 {
    m.plain_until().map_or(0, |t| t - m.count)
}

/// How to run the core.
pub struct Way {
    /// The limit.
    pub n: u64,
    /// As [`Bench::go`].
    pub wait: (u32, u32),
    pub clocks: u64,
    /// The end of the program, if the core must not follow past it.
    pub stop: Option<u64>,
}

/// Run the core from the state that it has, follow each record, and do the I/O
/// instructions here for the core. `bus` has the requests that the core has.
/// `None`: `m` is at `stop`. After an error, `out` has the records that `m` did
/// not do.
pub fn run(
    m: &mut Machine,
    b: &mut Bench,
    way: &Way,
    bus: &mut u8,
    out: &mut Run,
    mut seen: impl FnMut(&Record),
) -> Result<Option<Cause>, Failure> {
    let start = m.count;
    let mut cause = b.go(way.n, way.wait, way.clocks, out)?;
    let mut io: Option<(u8, [W36; 16], Half, Vec<u32>)> = None;
    loop {
        for (k, r) in out.records.iter().enumerate() {
            let done = match io.take() {
                Some((block, ac, pc, writes)) if pc == r.pc => {
                    compare(m, (block, ac), &writes, r).map_err(Failure::from)
                }
                Some(_) => Err(format!("{}: no I/O instruction", r.pc).into()),
                None if way.stop == Some(m.pc.get()) => return Ok(None),
                None => follow(m, r, *bus),
            };
            if let Err(e) = done {
                let mut left = out.records.split_off(k);
                left.extend(out.divided.take());
                while let Cause::Io(_) = cause {
                    cause = b.answer_io(None, 0, way.n, out)?;
                    left.append(&mut out.records);
                    left.extend(out.divided.take());
                }
                out.records = left;
                return Err(e);
            }
            seen(r);
        }
        let Cause::Io(c) = cause else {
            return Ok(Some(cause));
        };
        let old = (m.cur_block, m.ac, m.pc);
        let writes = match step(m) {
            Ok(w) => w,
            Err(e) => {
                // The page fail for no device halted.
                while let Cause::Io(_) = cause {
                    cause = b.answer_io(None, 0, way.n, out)?;
                }
                return Err(e.into());
            }
        };
        if m.debug.io != Some(c) {
            return Err(format!("{c:?} in the core, {:?} here", m.debug.io).into());
        }
        if had_page_fail(m) {
            // The core gives up, and the PS does the instruction again. Here it
            // is done.
            out.failed = Some(changed(m, writes));
            return Ok(Some(b.answer_io(None, *bus, way.n, out)?));
        }
        // With a force check bit or ECC OFF, the core does not go on
        // (docs/core.md, "Step P6"). A random program must not set them.
        let status = m.mem.status();
        if status.ecc_off || status.force != 0 {
            m.mem.write_status(0);
        }
        // The number of the AC does not matter: a write gives the same word.
        let answer = m.debug.io_answer.unwrap_or(c.word);
        let more = if m.service_requests() { most(m) } else { 0 };
        *bus = m.io.requests();
        io = Some((old.0, old.1, old.2, writes));
        cause = b.answer_io(Some(answer), *bus, way.n.min(m.count - start + more), out)?;
    }
}

fn stops(s: Stop) -> String {
    format!("ks10-core-soft stops: {s:?}")
}

/// The word at a virtual address, or 0 if there is no access.
fn word_at(m: &Machine, a: Half) -> W36 {
    let k = a.get() as usize;
    if k < 16 {
        return m.ac[k];
    }
    // The entry of the table can be older than the page table in memory.
    let user = m.flags.is_user();
    let entry = m.pager.table[k >> 9];
    let p = if m.paging && entry.valid && entry.user == user {
        Some(entry.page << 9 | k as u32 & 0o777)
    } else {
        pager::peek(m, a, user)
    };
    p.and_then(|p| m.mem.get(p as usize)).unwrap_or(W36::ZERO)
}

/// The interrupt or the trap before the next instruction, and true if it is an
/// interrupt with the level of one of the requests `bus` of the devices.
pub fn event(m: &Machine, bus: u8) -> Option<bool> {
    let apr = if m.apr.requesting() && m.apr.level != 0 {
        Pi::level_bit(m.apr.level)
    } else {
        0
    };
    match m.pi.accept(apr | bus) {
        Some(n) => Some(bus & Pi::level_bit(n) != 0),
        None if m.paging && m.flags.has(Flags::TRAP1 | Flags::TRAP2) => Some(false),
        None => None,
    }
}

/// Do the instruction of the record and compare all that it changed. The core
/// has the requests `bus`.
pub fn follow(m: &mut Machine, r: &Record, bus: u8) -> Result<(), Failure> {
    let word = word_at(m, m.pc);
    let old = (m.cur_block, m.ac);
    let event = event(m, bus);
    if event == Some(true) || event.is_some() != r.event {
        return Err(format!("{}: event {} in the core, {event:?} here", r.pc, r.event).into());
    }
    // An event can come before the core has the word. A program can run into the
    // page tables: the refill for the fetch of a word can clear its age bits, and
    // `word` is from before it.
    let differs = (word.get() ^ r.word.get()) & !AGE != 0 || !m.paging && word != r.word;
    if m.pc != r.pc || differs && !r.event {
        return Err(format!(
            "{} {} in the core, {} {} here",
            r.pc,
            r.word.halves_text(),
            m.pc,
            word.halves_text()
        )
        .into());
    }
    let writes = step(m)?;
    Ok(compare(m, old, &writes, r)?)
}

/// The core stopped by a request, and the next instruction has done something
/// already: a refill, or an LUUO its store at 40. The next start does the
/// instruction again, with the same result.
pub fn inside(m: &mut Machine, out: &Run) -> Result<(), String> {
    match &out.divided {
        Some(r) if !r.acs.is_empty() || !r.previous.is_empty() => {
            Err(format!("a stop inside an instruction: {r:?}"))
        }
        Some(r) => {
            divided(m, r);
            Ok(())
        }
        None => Ok(()),
    }
}

/// The bits of an ITS page table word that a refill clears.
const AGE: u64 = 1 << 31 | 1 << 13;

/// The core stopped before the end of the instruction, or before an event. Do
/// it here in two ways: from the state before the instruction, and as the PS
/// does it, from the state `core` and the memory that the core left. The two
/// must agree. Returns the words of memory that changed.
///
/// These differences are correct:
///
/// - A refill clears an age bit also if the instruction then has a page fail at
///   another address, which the PS finds first.
/// - DMOVNM writes E+1 before the page fail at E. If E is 777777, E+1 is AC 0,
///   which can be an operand of the instruction that the PS does.
/// - An LUUO stores at 40 again. This matters only if the instruction at 41
///   changed the word at 40 before its page fail, for example as its byte pointer.
///   If it is a BLT, the last item applies too.
/// - A byte instruction can have its pointer in its index register, so its first
///   pass changes its address.
/// - A BLT can change its own word, the AC of its address, or the page tables
///   that it uses, before a page fail. Then the PS does the new instruction, as each processor does when
///   the program continues.
pub fn hand_over(
    m: &mut Machine,
    b: &mut Bench,
    core: &State,
    out: &Run,
) -> Result<Vec<(u32, W36)>, Failure> {
    let Some(r) = &out.divided else {
        return Ok(alone(m)?);
    };
    let before = (m.count, m.oneproc);
    let (word, e) = with_address(m);
    // The locations 40 and 41 of an LUUO can be those of the previous context.
    let stored = W36::from_halves(Half::wrap(word.lh().get() & 0o777740), e);
    let at_40 = (r.mem.iter())
        .find(|w| w.1 == stored && (1..0o40).contains(&word.field(0, 8)))
        .map(|w| w.0 as usize);
    let at_41 = at_40.map(|a| m.mem[a + 1]);
    let here = alone(m)?;
    let want = State::of(m);
    let mut changed: BTreeMap<u32, W36> = here.into_iter().collect();
    let left: BTreeMap<u32, W36> = r.mem.iter().copied().collect();
    // The memory of the core.
    for &a in changed.keys().chain(left.keys()) {
        let w = b.read(a)?;
        m.mem.set(a as usize, w.data);
        m.mem.inject(a as usize, W36::ZERO, w.code());
    }
    core.put(m);
    (m.count, m.oneproc) = before;
    // The BLT writes its own AC two times: at the start and at the page fail.
    let table = |a: &u32| {
        let start = |d: &W36| d.get() as u32 & 0o3_777777;
        m.dbr.iter().any(|d| (start(d)..start(d) + 64).contains(a))
    };
    let blt = word.field(0, 8) == 0o251
        && (r.acs.len() > 2 || !r.previous.is_empty() || left.keys().any(table));
    let dmovnm = word.field(0, 8) == 0o125 && !(r.acs.is_empty() && r.previous.is_empty());
    // The instruction at 41 changed itself, the word that the LUUO stored at 40, or
    // the page tables.
    let luuo = at_40.is_some_and(|a| m.mem[a] != stored || Some(m.mem[a + 1]) != at_41)
        || at_40.is_some() && left.keys().any(table);
    let other = blt || dmovnm || luuo || with_address(m) != (word, e);
    let again = alone(m)?;
    if other {
        changed.extend(left);
        changed.extend(again);
        return Ok(changed.keys().map(|&a| (a, m.mem[a as usize])).collect());
    }
    let got = State::of(m);
    if got != want {
        return Err(format!("the PS, here: {}", got.differences(&want)).into());
    }
    for a in left.keys() {
        changed.entry(*a).or_insert(left[a]);
    }
    for (&a, w) in &mut changed {
        let now = m.mem[a as usize];
        let op = word.field(0, 8);
        let partial = left.contains_key(&a) && (op == 0o125 || (1..0o40).contains(&op));
        // The refill that cleared the age bit found an access.
        let access = |half: u64| half >> 16 != 0;
        let aged = (now.get() ^ w.get()) & AGE;
        let odd = aged & 1 << 13 != 0 && !access(now.rh().get())
            || aged & 1 << 31 != 0 && !access(now.lh().get());
        if ((now.get() ^ w.get()) & !AGE != 0 || odd) && !partial {
            return Err(format!(
                "the PS has {} at {a:o}, not {}",
                now.halves_text(),
                w.halves_text()
            )
            .into());
        }
        *w = now;
    }
    Ok(changed.into_iter().collect())
}

/// The last step wrote a page fail word.
pub fn had_page_fail(m: &Machine) -> bool {
    let words = m.ept_addr(0o440)..m.ept_addr(0o470);
    m.debug.phys.iter().flatten().any(|a| words.contains(a))
}

/// Why a step on `ks10-core-soft` did not end.
#[derive(Debug)]
pub enum Failure {
    Stop(Stop),
    Text(String),
}

impl From<Stop> for Failure {
    fn from(s: Stop) -> Self {
        Failure::Stop(s)
    }
}

impl From<String> for Failure {
    fn from(s: String) -> Self {
        Failure::Text(s)
    }
}

/// Compare the state after an instruction with its record. `block` and `ac`
/// have the ACs before it.
fn compare(
    m: &Machine,
    (block, mut ac): (u8, [W36; 16]),
    writes: &[u32],
    r: &Record,
) -> Result<(), String> {
    let mut bad = Vec::new();
    let flags = m.flags.0 & Flags::ALL;
    if (m.pc, flags) != (r.next, r.flags) {
        bad.push(format!(
            "next {} flags {:o} in the core, {} {flags:o} here",
            r.next, r.flags, m.pc
        ));
    }
    for &(k, w) in &r.acs {
        ac[k] = w;
    }
    let now = if m.cur_block == block {
        &m.ac
    } else {
        &m.blocks[usize::from(block)]
    };
    for (k, (core, here)) in ac.iter().zip(now).enumerate() {
        if core != here {
            bad.push(format!(
                "AC {k:o}: {} in the core, {} here",
                core.halves_text(),
                here.halves_text()
            ));
        }
    }
    let previous: BTreeMap<_, _> = r.previous.iter().copied().collect();
    for (k, core) in previous {
        let here = m.blocks[m.ubr.field(9, 11) as usize][k];
        if core != here {
            bad.push(format!(
                "AC {k:o} of the previous block: {} in the core, {} here",
                core.halves_text(),
                here.halves_text()
            ));
        }
    }
    // The last word of each address. The refills and the process tables are in
    // another order here.
    let here: BTreeMap<u32, W36> = writes.iter().map(|&a| (a, m.mem[a as usize])).collect();
    let core: BTreeMap<u32, W36> = r.mem.iter().copied().collect();
    if core != here {
        let text = |v: &BTreeMap<u32, W36>| {
            v.iter()
                .map(|(a, w)| format!("{a:o}/{}", w.halves_text()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        bad.push(format!(
            "writes [{}] in the core, [{}] here",
            text(&core),
            text(&here)
        ));
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} {}: {}",
            r.pc,
            r.word.halves_text(),
            bad.join("; ")
        ))
    }
}

/// The core had no stop in many clocks. That is correct only for an address
/// or an XCT without an end, or for a long BLT, also as the instruction of an
/// LUUO. `r` has the passes that are done. Returns the words of memory that the
/// core did not write.
pub fn endless(m: &mut Machine, r: Option<Record>) -> Result<Vec<(u32, W36)>, String> {
    let (pc, old) = (m.pc, (m.cur_block, m.ac));
    let i = instruction(m);
    let runs = match i.field(0, 8) {
        1..0o40 => address_of(m, word_at(m, Half::wrap(0o41))).0,
        _ => i,
    };
    let mut r = r.unwrap_or(Record {
        flags: m.flags.0 & Flags::ALL,
        ..Record::default()
    });
    let writes = step(m).map_err(stops)?;
    if m.pc == pc {
        r.next = pc;
        // An LUUO whose instruction is an LUUO: the two stopped at different
        // ones.
        if i.field(0, 8) < 0o40 {
            r.mem = writes.iter().map(|&a| (a, m.mem[a as usize])).collect();
        }
        compare(m, old, &writes, &r)?;
        return Ok(r.mem);
    }
    let all: Vec<_> = writes.iter().map(|&a| (a, m.mem[a as usize])).collect();
    if runs.field(0, 8) != 0o251 || !r.mem.iter().all(|w| writes.contains(&w.0)) {
        return Err(format!("{pc} {}: no end", i.halves_text()));
    }
    Ok(all)
}

/// A reset came after some passes of an instruction: do them here.
pub fn divided(m: &mut Machine, r: &Record) {
    for &(a, w) in &r.mem {
        m.mem.set(a as usize, w);
    }
    for &(k, w) in &r.acs {
        m.ac[k] = w;
    }
    for &(k, w) in &r.previous {
        m.blocks[m.ubr.field(9, 11) as usize][k] = w;
    }
    m.flags = Flags(r.flags);
}

/// The instruction at the PC, or the one that XCT or XCTR gives. This changes
/// nothing: `Machine::ea` can do a refill.
pub fn instruction(m: &Machine) -> W36 {
    with_address(m).0
}

/// The same, with its effective address.
fn with_address(m: &Machine) -> (W36, Half) {
    address_of(m, word_at(m, m.pc))
}

fn address_of(m: &Machine, mut w: W36) -> (W36, Half) {
    let mut e = Half::ZERO;
    for _ in 0..100 {
        let index = w.field(14, 17) as usize;
        let base = if index == 0 {
            0
        } else {
            m.ac[index].rh().get()
        };
        e = Half::wrap(w.field(18, 35) + base);
        if w.bit(13) {
            // An indirect word: the operation stays.
            let next = word_at(m, e).get() & 0o37_777777;
            w = W36::wrap(w.get() & !0o37_777777 | next);
        } else if matches!(w.field(0, 8), 0o102 | 0o103 | 0o256) {
            w = word_at(m, e);
        } else {
            break;
        }
    }
    (w, e)
}

/// Do a step with the devices, for the core. Returns the words of memory that
/// changed.
pub fn alone(m: &mut Machine) -> Result<Vec<(u32, W36)>, Stop> {
    let writes = step(m)?;
    Ok(changed(m, writes))
}

/// Do the passes of the idle loop up to the next event, at most to the
/// instruction count `limit`, as [`alone`].
pub fn idle(m: &mut Machine, limit: u64) -> Result<Vec<(u32, W36)>, String> {
    clear(m);
    m.step_idle(limit).map_err(stops)?;
    let writes = writes(m);
    Ok(changed(m, writes))
}

fn changed(m: &mut Machine, mut writes: Vec<u32>) -> Vec<(u32, W36)> {
    writes.extend(m.mem.take_device_log());
    writes
        .iter()
        .filter(|a| (**a as usize) < m.mem.len())
        .map(|&a| (a, m.mem[a as usize]))
        .collect()
}
