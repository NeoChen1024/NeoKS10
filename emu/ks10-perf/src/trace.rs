//! The instructions that `ks10-core-soft` executes, with the data that a
//! pipeline needs: the fetch, the ACs, the memory references and the
//! change of the PC.
//!
//! [`Tracer::step`] looks at the machine before and after one step. The
//! data references are those that the processor makes
//! (`ks10_machine::debug::Debug::refs`), so they do not come from the
//! decoder of this crate. [`Checks`] counts where the two differ.

use std::collections::BTreeMap;

use ks10_core_soft::byte;
use ks10_core_soft::flags::Flags;
use ks10_core_soft::machine::{Machine, OneProc, Stop};
use ks10_core_soft::pager;
use pdp10::{Half, W36};

use crate::operands::{Class, Kind, Mem, Ops, operands};

/// Where the instruction word comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch {
    /// Main memory, at a physical address.
    Memory(u32),
    /// An AC.
    Ac(u8),
    /// The word that an XCT before it read.
    Execute,
}

/// One executed instruction. An XCT and its target are two of them.
#[derive(Clone, Debug)]
pub struct Insn {
    /// The virtual address, with bit 18 set in user mode.
    pub pc: u32,
    pub op: u16,
    pub fetch: Fetch,
    pub ops: Ops,
    /// The effective address.
    pub e: u32,
    /// The ACs of the address calculation: the index registers and the
    /// indirect words in ACs.
    pub index: u16,
    /// The address calculations that must wait for a memory word: indirect
    /// words and the word of a byte pointer.
    pub passes: u32,
    /// The references to main memory of those passes, before the last one.
    pub early_refs: usize,
    /// All references to main memory, in order: address, write.
    pub refs: Vec<(u32, bool)>,
    /// The PC changed to something else than PC+1.
    pub taken: bool,
    /// The next PC, in the form of `pc`.
    pub next: u32,
    /// E comes from the instruction word alone: no index, no indirect.
    pub direct: bool,
    /// For a skip: the next word is a jump with a direct address.
    pub jump_after: bool,
    /// The refills of the page table in this step.
    pub refills: u32,
}

/// The comparison of the decoder with the processor.
#[derive(Clone, Debug, Default)]
pub struct Checks {
    /// Instructions compared.
    pub compared: u64,
    /// An AC changed that the decoder does not name as written.
    pub ac: u64,
    /// The memory references are not those of the decoder.
    pub mem: u64,
    /// Reads of E by the processor that the instruction does not need: the
    /// memory and self modes of the halfwords and of SETZ, SETCA and SETO.
    /// They are not in the trace.
    pub extra_reads: u64,
    /// The first difference of each opcode, as text, and their number.
    pub cases: BTreeMap<u16, (String, u64)>,
}

#[derive(Default)]
pub struct Tracer {
    pub checks: Checks,
    /// The words that devices wrote since the last take.
    pub device_writes: Vec<u32>,
}

/// An address calculation, without a change of the machine.
struct Address {
    e: Half,
    index: u16,
    indirect: u32,
    memory: usize,
}

/// The user bit and the AC block of a reference, as `Machine::context` for
/// the PXCT bit `bit`.
fn context(m: &Machine, pxct: u8, bit: u8) -> (bool, bool) {
    if pxct & bit != 0 {
        (m.flags.has(Flags::USERIO), true)
    } else {
        (m.flags.is_user(), false)
    }
}

fn peek(m: &Machine, a: Half, user: bool, prev: bool) -> Option<W36> {
    if a.get() < 16 {
        return Some(m.ac_get(a.get() as usize, prev));
    }
    m.mem.get(pager::peek(m, a, user)? as usize)
}

fn address(m: &Machine, mut w: W36, pxct: u8, bit: u8) -> Option<Address> {
    let (user, prev) = context(m, pxct, bit);
    let mut r = Address {
        e: Half::ZERO,
        index: 0,
        indirect: 0,
        memory: 0,
    };
    for _ in 0..64 {
        let x = w.field(14, 17) as usize;
        let mut e = w.field(18, 35);
        if x != 0 {
            e += m.ac_get(x, prev).rh().get();
            r.index |= 1 << x;
        }
        r.e = Half::wrap(e);
        if !w.bit(13) {
            return Some(r);
        }
        r.indirect += 1;
        if r.e.get() < 16 {
            r.index |= 1 << r.e.get();
        } else {
            r.memory += 1;
        }
        w = peek(m, r.e, user, prev)?;
    }
    None
}

fn virt(pc: Half, user: bool) -> u32 {
    pc.get() as u32 | u32::from(user) << 18
}

/// The word is a jump whose target is in the word.
fn direct_jump(w: W36) -> bool {
    let op = w.field(0, 8) as u16;
    let o = operands(op, w.field(9, 12) as usize, w.field(18, 35) as u32);
    o.kind == Kind::Jump && w.field(13, 17) == 0
}

impl Tracer {
    /// Do one step of the machine and give its instructions to `f`. The
    /// log of the references of the machine must be on.
    pub fn step(&mut self, m: &mut Machine, mut f: impl FnMut(&Insn)) -> Result<(), Stop> {
        let user = m.flags.is_user();
        let pc = m.pc;
        let refills = m.pager.refills;
        // What the instruction is, before it changes the state.
        let trap =
            m.paging && m.flags.has(Flags::TRAP1 | Flags::TRAP2) || m.oneproc == OneProc::Running;
        let mut chain: Vec<Insn> = Vec::new();
        let mut known = !trap;
        let mut word = peek(m, pc, user, false);
        let mut fetch = if pc.get() < 16 {
            Fetch::Ac(pc.get() as u8)
        } else {
            Fetch::Memory(pager::peek(m, pc, user).unwrap_or(0))
        };
        let mut pxct = 0;
        let mut target = Half::ZERO;
        while known {
            let Some((w, a)) = word.and_then(|w| Some((w, address(m, w, pxct, 0o10)?))) else {
                known = false;
                break;
            };
            let (op, n) = (w.field(0, 8) as u16, w.field(9, 12) as usize);
            let ops = operands(op, n, a.e.get() as u32);
            let mut i = Insn {
                pc: virt(pc, user),
                op,
                fetch,
                ops,
                e: a.e.get() as u32,
                index: a.index,
                passes: a.indirect,
                early_refs: a.memory,
                refs: Vec::new(),
                taken: false,
                next: 0,
                direct: w.field(13, 17) == 0,
                jump_after: false,
                refills: 0,
            };
            if ops.class == Class::Byte && op != 0o133 {
                let (eu, ep) = context(m, pxct, 0o4);
                let p = peek(m, a.e, eu, ep).and_then(|p| {
                    // ILDB and IDPB use the pointer after the increment.
                    let p = if op == 0o134 || op == 0o136 {
                        byte::increment(p)
                    } else {
                        p
                    };
                    address(m, p, pxct, 0o2)
                });
                match p {
                    Some(b) => {
                        // The byte is in an AC.
                        if b.e.get() < 16 {
                            i.ops.read |= 1 << b.e.get();
                            if op == 0o136 || op == 0o137 {
                                i.ops.write |= 1 << b.e.get();
                            }
                        }
                        i.index |= b.index;
                        i.passes += 1 + b.indirect;
                        let words = if a.e.get() < 16 {
                            0
                        } else if op == 0o134 || op == 0o136 {
                            2
                        } else {
                            1
                        };
                        i.early_refs += words + b.memory;
                    }
                    None => known = false,
                }
            }
            if ops.class == Class::Block {
                // The ACs of the source and the destination.
                let w = m.ac[n];
                let (from, to) = (w.lh().get(), w.rh().get());
                let last = a.e.get().max(to);
                for k in 0..=last - to {
                    if from + k < 16 {
                        i.ops.read |= 1 << (from + k);
                    }
                    if to + k < 16 {
                        i.ops.write |= 1 << (to + k);
                    }
                    if k >= 16 {
                        break;
                    }
                }
            }
            target = a.e;
            let execute = ops.kind == Kind::Execute;
            chain.push(i);
            if !execute || chain.len() > 8 {
                break;
            }
            let (eu, ep) = context(m, pxct, 0o4);
            word = peek(m, a.e, eu, ep);
            fetch = Fetch::Execute;
            if op != 0o256 {
                pxct = n as u8;
            }
        }
        if let Some(i) = chain.last_mut()
            && i.ops.kind == Kind::Skip
        {
            i.jump_after = peek(m, Half::wrap(pc.get() + 1), user, false).is_some_and(direct_jump);
        }

        let before = (m.ac, m.cur_block, m.pi.in_progress);
        if let Some(r) = &mut m.debug.refs {
            r.clear();
        }
        let done = m.step();
        self.device_writes.extend(m.mem.take_device_log());
        done?;
        let mut refs = m
            .debug
            .refs
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        let refills = (m.pager.refills - refills) as u32;
        let next = virt(m.pc, m.flags.is_user());

        // An interrupt, a trap or a page fail in place of the instruction.
        let seq = |n: u64| Half::wrap(pc.get() + n);
        let last = chain.last().map(|i| i.ops);
        let at = m.pc;
        let expected = match last.map(|o| (o.kind, o.class)) {
            None => false,
            Some((Kind::Seq, _)) => at == seq(1),
            Some((Kind::Skip, _)) => at == seq(1) || at == seq(2),
            Some((Kind::CondJump, _)) => at == seq(1) || at == target,
            Some((Kind::Jump, _)) => at == target || at == Half::wrap(target.get() + 1),
            Some((Kind::Execute, _)) => false,
            Some((Kind::Return, _)) => true,
            Some((Kind::Serial, _)) => true,
        };
        let interrupt =
            m.pi.in_progress & !before.2 != 0 && last.is_none_or(|o| o.class != Class::Privileged);
        if !known || interrupt || !expected {
            f(&Insn {
                pc: virt(pc, user),
                op: 0,
                fetch: Fetch::Execute,
                ops: Ops {
                    read: 0,
                    address: 0,
                    write: 0,
                    kind: Kind::Serial,
                    mem: Mem::Other,
                    class: Class::Exception,
                    early: false,
                },
                e: 0,
                index: 0,
                passes: 0,
                early_refs: 0,
                refs,
                taken: true,
                next,
                direct: false,
                jump_after: false,
                refills,
            });
            return Ok(());
        }

        // Give each instruction of the chain its references: an XCT has
        // its indirect words and the word that it executes.
        let n = chain.len();
        for (k, i) in chain.iter_mut().enumerate() {
            i.next = virt(pc, user);
            if k + 1 < n {
                let mine = i.early_refs + usize::from(i.ops.read == 0);
                let rest = refs.split_off(mine.min(refs.len()));
                i.refs = std::mem::replace(&mut refs, rest);
            } else {
                i.refs = std::mem::take(&mut refs);
                self.drop_extra_read(i);
                i.next = next;
                i.taken = at != seq(1);
                i.refills = refills;
                self.check(i, k > 0, m, &before.0, before.1);
            }
            i.early_refs = i.early_refs.min(i.refs.len());
            f(i);
        }
        Ok(())
    }

    /// `ks10-core-soft` reads E one time more than the instruction needs
    /// in some modes (`half`, `boolean` of `ops.rs`).
    fn drop_extra_read(&mut self, i: &mut Insn) {
        let extra = match i.ops.mem {
            Mem::Write => matches!(i.refs[..], [.., (a, false), (b, true)] if a == b),
            Mem::Modify => {
                matches!(i.refs[..], [.., (a, false), (b, false), (c, true)] if a == b && b == c)
            }
            _ => false,
        };
        if extra && matches!(i.op, 0o400..=0o577) {
            i.refs.remove(i.refs.len() - 2);
            self.checks.extra_reads += 1;
        }
    }

    fn check(&mut self, i: &Insn, xct: bool, m: &Machine, ac: &[W36; 16], block: u8) {
        self.checks.compared += 1;
        let mut bad = None;
        if m.cur_block == block && i.ops.kind != Kind::Serial {
            let changed = (0..16).fold(0u16, |c, k| c | u16::from(m.ac[k] != ac[k]) << k);
            let ends = i.ops.write;
            if changed & !ends != 0 {
                self.checks.ac += 1;
                bad = Some(format!("ACs {changed:06o} changed, expected in {ends:06o}"));
            }
        }
        let r = &i.refs[i.early_refs.min(i.refs.len())..];
        let own: Vec<bool> = r.iter().map(|r| r.1).collect();
        let want: &[bool] = match i.ops.mem {
            Mem::None => &[],
            Mem::Read => &[false],
            Mem::Write => &[true],
            Mem::Modify => &[false, true],
            Mem::Read2 => &[false, false],
            Mem::Write2 => &[true, true],
            Mem::Other => return self.note(bad, i, xct),
        };
        // An operand in the ACs is no reference to main memory; the pair at
        // E = 17 has its second word at 20.
        let want = match i.e {
            0..15 => &[],
            15 => {
                &want[..want
                    .len()
                    .saturating_sub(1)
                    .min(usize::from(i.ops.mem != Mem::Modify))]
            }
            _ => want,
        };
        if own != want {
            self.checks.mem += 1;
            bad = Some(format!("references {own:?}, expected {want:?}"));
        }
        self.note(bad, i, xct);
    }

    fn note(&mut self, bad: Option<String>, i: &Insn, xct: bool) {
        if let Some(b) = bad {
            let text = || {
                let xct = if xct { " (XCT)" } else { "" };
                format!("at {:06o}{xct}, E {:06o}: {b}", i.pc, i.e)
            };
            self.checks
                .cases
                .entry(i.op)
                .or_insert_with(|| (text(), 0))
                .1 += 1;
        }
    }
}
