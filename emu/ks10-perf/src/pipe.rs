//! The clocks of an in-order pipeline that starts at most one or two
//! instructions in each clock ([`Pairs`]).
//!
//! The stages are F (one or two), D, A, T, M, X and W: fetch, decode,
//! address, page table, memory, execution, write of the AC. A shape can
//! join A and T with D. An instruction that must wait does so in D; after D
//! it does not stop. So one number for each instruction, the clock of its
//! D, gives the clock of each other stage ([`Shape`]).
//!
//! The model adds the clocks of each cause in the order of [`Cause`]: a
//! wait that two causes explain counts for the first one.

use crate::operands::{Class, Kind, Mem, extra_clocks};
use crate::trace::{Fetch, Insn};

/// The stages, as clocks after D.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub name: &'static str,
    /// The clocks of the fetch before D.
    pub fetch: u64,
    /// The start of the stage that adds the index register.
    pub address: u64,
    /// The memory read. Its data is there at the start of the next clock.
    pub memory: u64,
    pub execute: u64,
    pub write: u64,
}

pub const FIVE: Shape = Shape {
    name: "5: F D M X W",
    fetch: 1,
    address: 0,
    memory: 1,
    execute: 2,
    write: 3,
};
pub const SIX: Shape = Shape {
    name: "6: F D A M X W",
    fetch: 1,
    address: 1,
    memory: 2,
    execute: 3,
    write: 4,
};
pub const SEVEN: Shape = Shape {
    name: "7: F D A T M X W",
    fetch: 1,
    address: 1,
    memory: 3,
    execute: 4,
    write: 5,
};
pub const EIGHT: Shape = Shape {
    name: "8: F F D A T M X W",
    fetch: 2,
    address: 1,
    memory: 3,
    execute: 4,
    write: 5,
};

/// The next fetch after an instruction that can change the PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// The fetch waits until the instruction knows the next PC.
    Wait,
    /// Skips and conditional jumps continue with PC+1. A jump with its
    /// target in the word changes the fetch in D, also after a skip.
    Static,
    /// As `Static`, but the fetch goes past a jump that follows a skip, to
    /// PC+2 of the skip, until the skip is known. If the skip does not
    /// skip, the fetch changes to the target of the jump then.
    Past,
    /// As `Past`. Also a conditional jump to a lower address jumps, and
    /// POPJ takes its target in D from a stack of 16 return addresses.
    Stack,
    /// A table of 1024 targets with counters of 2 bits, for each
    /// instruction that can change the PC, and the stack.
    Table,
}

/// Which two instructions can be in D in the same clock. In each case:
/// neither needs a result of the other, neither has more than one clock of
/// work, the first one does not change the PC (a skip can be the first
/// one), and neither is an XCT or a serial instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairs {
    /// One instruction in each clock.
    None,
    /// At most `ports` memory references in the pair. With `aligned`, the
    /// first instruction is at an even address and the second one follows
    /// it: the fetch gives one pair of words and has no buffer. With
    /// `over_skip`, a skip that the table predicts goes with the
    /// instruction at PC+2: the fetch gives at least 3 words.
    Two {
        ports: usize,
        aligned: bool,
        over_skip: bool,
        lane: Lane,
    },
}

/// What the second lane can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// Each instruction with one clock of work.
    Full,
    /// Only a jump, a skip or a compare without an index register, a
    /// reference and a result ([`is_test`]). It is one of the two.
    Tests,
    /// The same, and it is the second one.
    TestsSecond,
}

/// An instruction for the lane of the tests (docs/dual-issue.md, "Terms").
fn is_test(i: &Insn) -> bool {
    matches!(i.ops.class, Class::Test | Class::Compare | Class::Jump)
        && i.refs.is_empty()
        && i.passes == 0
        && i.index == 0
        && i.ops.write == 0
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub name: &'static str,
    pub shape: Shape,
    /// A result goes from the end of X to the stage that needs it. Without
    /// it, a reader waits for W.
    pub bypass: bool,
    /// Also the results of the address adder and of the memory
    /// ([`crate::operands::Ops::early`], MOVE) go to a later address
    /// adder before X.
    pub early: bool,
    pub branch: Branch,
    /// A write of the cache takes a clock in which no read can start.
    pub shared_port: bool,
    pub pairs: Pairs,
}

/// The clocks of the parts outside the pipeline.
#[derive(Clone, Copy, Debug)]
pub struct Costs {
    /// A cache miss, to the word that the processor needs: 22 clocks at
    /// the median with random addresses (docs/mem-path-experiment.md, B4).
    pub miss: u64,
    /// A refill of the page table: read the entry through the cache, write
    /// the age bit, load the table. An assumption.
    pub refill: u64,
    /// The write queue: its words, and the clocks of one write. One port
    /// took about 57 million writes in each second (M2b).
    pub queue: u64,
    pub queue_write: u64,
}

pub const COSTS: Costs = Costs {
    miss: 22,
    refill: 10,
    queue: 16,
    queue_write: 2,
};

/// Where the clocks go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Cause {
    /// One clock for each instruction.
    Base,
    /// The change of the PC.
    Control,
    /// A word of the instruction stream that is in an AC or that a store
    /// just wrote.
    FetchData,
    /// The wait for an index register or a stack pointer.
    Address,
    /// The wait for another AC.
    Operand,
    /// The wait for a word that a store just wrote.
    Store,
    /// More references, address calculations or execution clocks than 1.
    Work,
    /// Misses of the cache.
    Miss,
    /// Refills of the page table.
    Refill,
    /// The write queue is full.
    Queue,
}

pub const CAUSES: [Cause; 10] = [
    Cause::Base,
    Cause::Control,
    Cause::FetchData,
    Cause::Address,
    Cause::Operand,
    Cause::Store,
    Cause::Work,
    Cause::Miss,
    Cause::Refill,
    Cause::Queue,
];

/// Why the second place of a clock is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Alone {
    /// The first instruction changed the PC.
    Moved,
    /// The first instruction has more than one clock of work, or it is
    /// serial or an XCT.
    FirstWork,
    /// The same for the instruction after it.
    SecondWork,
    /// That instruction needs an AC that is not there: for its address, or
    /// for its execution.
    Address,
    Operand,
    /// The pair has too many memory references.
    Ports,
    /// The word was not there, or the addresses do not make a pair.
    Fetch,
}

pub const ALONE: [Alone; 7] = [
    Alone::Moved,
    Alone::FirstWork,
    Alone::SecondWork,
    Alone::Address,
    Alone::Operand,
    Alone::Ports,
    Alone::Fetch,
];

/// The misses of the references of one instruction.
#[derive(Clone, Copy, Debug, Default)]
pub struct Misses {
    pub fetch: bool,
    pub data: u32,
}

const TABLE: usize = 1024;

struct Predictor {
    /// The PC, the target and the counter of 2 bits of each entry.
    table: Vec<(u32, u32, u8)>,
    stack: Vec<u32>,
}

impl Predictor {
    fn new() -> Self {
        Predictor {
            table: vec![(u32::MAX, 0, 0); TABLE],
            stack: Vec::new(),
        }
    }

    /// Predict the next PC, then learn it. True if it was right.
    fn right(&mut self, i: &Insn) -> bool {
        let seq = i.pc & 0o1_000000 | (i.pc + 1) & 0o777777;
        if i.ops.kind == Kind::Return {
            return self.stack.pop() == Some(i.next);
        }
        if i.op == 0o260 {
            if self.stack.len() == 16 {
                self.stack.remove(0);
            }
            self.stack.push(seq);
        }
        let e = &mut self.table[i.pc as usize % TABLE];
        let predicted = if e.0 == i.pc && e.2 >= 2 { e.1 } else { seq };
        if e.0 == i.pc {
            if i.taken {
                e.1 = i.next;
                e.2 = (e.2 + 1).min(3);
            } else {
                e.2 = e.2.saturating_sub(1);
            }
        } else if i.taken {
            *e = (i.pc, i.next, 2);
        }
        predicted == i.next
    }
}

pub struct Pipe {
    pub config: Config,
    costs: Costs,
    /// The first clock at which the next instruction can be in D.
    next: u64,
    /// The first clock at which the next instruction has its word in D.
    fetched: u64,
    /// The start of the first clock in which the address adder and the
    /// execution can use each AC.
    address: [u64; 16],
    operand: [u64; 16],
    /// The last stores: address, and the clock at which a read finds it.
    stores: [(u32, u64); 8],
    store: usize,
    queue: u64,
    predictor: Predictor,
    /// The clock at which the skip before this instruction is known, if the
    /// fetch went past this instruction.
    past: u64,
    /// The instruction in the clock before `next`, if a second one can go
    /// with it: its PC and its memory references. Else the reason, or no
    /// reason if the clock is full.
    first: Result<(u32, usize, bool), Option<Alone>>,
    /// The next instruction has only the second place of its clock: a
    /// skipped word has the first one.
    half: bool,
    pub instructions: u64,
    /// The instructions in the second place of a pair.
    pub paired: u64,
    /// The clocks with one instruction, for each reason.
    pub alone: [u64; ALONE.len()],
    pub clocks: [u64; CAUSES.len()],
}

impl Pipe {
    pub fn new(config: Config, costs: Costs) -> Self {
        Pipe {
            config,
            costs,
            next: 0,
            fetched: 0,
            address: [0; 16],
            operand: [0; 16],
            stores: [(u32::MAX, 0); 8],
            store: 0,
            queue: 0,
            predictor: Predictor::new(),
            past: 0,
            first: Err(None),
            half: false,
            instructions: 0,
            paired: 0,
            alone: [0; ALONE.len()],
            clocks: [0; CAUSES.len()],
        }
    }

    pub fn total(&self) -> u64 {
        self.clocks.iter().sum()
    }

    /// Start the counts again; the state of the pipeline stays.
    pub fn clear(&mut self) {
        self.instructions = 0;
        self.paired = 0;
        self.alone = [0; ALONE.len()];
        self.clocks = [0; CAUSES.len()];
    }

    /// Wait in D until `until`, for `cause`.
    fn wait(&mut self, t: &mut u64, until: u64, cause: Cause) {
        if until > *t {
            self.clocks[cause as usize] += until - *t;
            *t = until;
        }
    }

    /// The clock at which a read finds the last store to `a`.
    fn stored(&self, a: u32) -> u64 {
        self.stores
            .iter()
            .filter(|s| s.0 == a)
            .map(|s| s.1)
            .max()
            .unwrap_or(0)
    }

    /// One instruction. Returns the clock of its D.
    pub fn insn(&mut self, i: &Insn, misses: Misses) -> u64 {
        let c = self.config;
        let s = c.shape;
        let o = &i.ops;
        self.instructions += 1;
        let simple = !matches!(o.kind, Kind::Serial | Kind::Execute) && self.work(i) == 0;
        let pair = match self.goes_with_first(i) {
            Ok(()) if !simple => Err(Some(Alone::SecondWork)),
            Ok(()) if misses.fetch => Err(Some(Alone::Fetch)),
            x => x,
        };
        if let Err(Some(why)) = pair {
            self.alone[why as usize] += 1;
        }
        let second = pair.is_ok();
        let half = std::mem::take(&mut self.half);
        let mut t = if second {
            self.paired += 1;
            self.next - 1
        } else {
            self.clocks[Cause::Base as usize] += 1;
            self.next
        };

        // The word.
        self.wait(&mut t, self.fetched, Cause::Control);
        match i.fetch {
            Fetch::Ac(k) => {
                let ready = fetch_after(self.operand[usize::from(k)], s);
                self.wait(&mut t, ready, Cause::FetchData);
            }
            Fetch::Memory(a) => {
                let ready = fetch_after(self.stored(a), s);
                self.wait(&mut t, ready, Cause::FetchData);
            }
            Fetch::Execute => {}
        }
        if misses.fetch {
            let until = t + self.costs.miss;
            self.wait(&mut t, until, Cause::Miss);
        }
        if o.kind == Kind::Serial {
            // All results before it are there.
            let last = self.operand.iter().max().copied().unwrap_or(0);
            self.wait(&mut t, last, Cause::Control);
        }

        // The ACs.
        for k in 0..16 {
            if (i.index | o.address) >> k & 1 != 0 {
                self.wait(
                    &mut t,
                    self.address[k].saturating_sub(s.address),
                    Cause::Address,
                );
            }
        }
        for k in 0..16 {
            if o.read >> k & 1 != 0 {
                self.wait(
                    &mut t,
                    self.operand[k].saturating_sub(s.execute),
                    Cause::Operand,
                );
            }
        }
        // The words that a store before it wrote.
        for r in i.refs.iter().filter(|r| !r.1) {
            let at = if c.bypass { s.execute } else { s.memory };
            self.wait(&mut t, self.stored(r.0).saturating_sub(at), Cause::Store);
        }

        // The work: each address calculation that waits for a word takes
        // the clocks from the address adder to the end of the memory read.
        let start = t;
        let writes = i.refs.iter().filter(|r| r.1).count() as u64;
        let work = self.work(i);
        t += work;
        self.clocks[Cause::Work as usize] += work;
        let until = t + u64::from(misses.data) * self.costs.miss;
        self.wait(&mut t, until, Cause::Miss);
        let until = t + u64::from(i.refills) * self.costs.refill;
        self.wait(&mut t, until, Cause::Refill);
        if writes > 0 {
            self.queue = self.queue.max(t) + writes * self.costs.queue_write;
            let full = self.costs.queue * self.costs.queue_write;
            self.wait(&mut t, self.queue.saturating_sub(full), Cause::Queue);
        }

        // The results. `t` is the clock of D of the last part.
        let after = t + if c.bypass { s.execute + 1 } else { s.write + 1 };
        let early = if !c.early {
            after
        } else if o.early && i.passes == 0 {
            start + s.address + 1
        } else if i.op == 0o200 && i.e >= 16 {
            t + s.memory + 1
        } else {
            after
        };
        for k in 0..16 {
            if o.write >> k & 1 != 0 {
                self.operand[k] = after;
                self.address[k] = early;
            }
        }
        for r in i.refs.iter().filter(|r| r.1) {
            self.stores[self.store] = (r.0, after);
            self.store = (self.store + 1) % self.stores.len();
        }

        self.next = t + 1;
        let over = matches!(
            c.pairs,
            Pairs::Two {
                over_skip: true,
                ..
            }
        );
        let moves = i.taken && !(over && o.kind == Kind::Skip);
        self.first = if second || half {
            Err(None)
        } else if moves {
            Err(Some(Alone::Moved))
        } else if !simple {
            Err(Some(Alone::FirstWork))
        } else {
            Ok((i.pc, i.refs.len(), is_test(i)))
        };
        self.control(i, start, t, second || half);
        start
    }

    /// The clocks of the instruction in D after the first one: each address
    /// calculation that waits for a word takes the clocks from the address
    /// adder to the end of the memory read.
    fn work(&self, i: &Insn) -> u64 {
        let s = self.config.shape;
        let last = &i.refs[i.early_refs..];
        let writes = last.iter().filter(|r| r.1).count() as u64;
        let reads = last.len() as u64 - writes;
        let ports = if self.config.shared_port {
            reads + writes
        } else {
            reads.max(writes)
        };
        u64::from(i.passes) * (s.memory + 1 - s.address)
            + ports.max(1)
            + u64::from(extra_clocks(i.op))
            - 1
    }

    /// The instruction can be in D in the same clock as the one before it,
    /// or the reason why it cannot.
    fn goes_with_first(&self, i: &Insn) -> Result<(), Option<Alone>> {
        let Pairs::Two {
            ports,
            aligned,
            lane,
            ..
        } = self.config.pairs
        else {
            return Err(None);
        };
        let (pc, refs, test) = self.first?;
        let s = self.config.shape;
        let t = self.next - 1;
        let late = |ready: &[u64; 16], mask: u16, stage: u64| {
            (0..16).any(|k| mask >> k & 1 != 0 && ready[k] > t + stage)
        };
        let fetched = match i.fetch {
            Fetch::Ac(k) => fetch_after(self.operand[usize::from(k)], s),
            Fetch::Memory(a) => fetch_after(self.stored(a), s),
            Fetch::Execute => u64::MAX,
        };
        let apart = aligned && !(pc % 2 == 0 && i.pc == pc + 1);
        if apart || self.fetched > t || fetched > t {
            Err(Some(Alone::Fetch))
        } else if late(&self.address, i.index | i.ops.address, s.address) {
            Err(Some(Alone::Address))
        } else if late(&self.operand, i.ops.read, s.execute)
            || (i.refs.iter()).any(|r| !r.1 && self.stored(r.0) > t + s.execute)
        {
            Err(Some(Alone::Operand))
        } else if refs + i.refs.len() > ports
            || lane != Lane::Full && !is_test(i) && !(lane == Lane::Tests && test)
        {
            Err(Some(Alone::Ports))
        } else {
            Ok(())
        }
    }

    /// The clock of the word after a skipped word, which passes empty. With
    /// pairs, the skipped word has the second place in the clock of the
    /// skip, or the first place of the next clock.
    fn skipped(&mut self, t: u64, last: bool) -> u64 {
        if self.config.pairs == Pairs::None {
            return t + 2;
        }
        self.half = last;
        t + 1
    }

    /// The clock at which the next instruction can be in D, from its fetch.
    /// `last`: the instruction is in the last place of its clock.
    fn control(&mut self, i: &Insn, start: u64, t: u64, last: bool) {
        let s = self.config.shape;
        let kind = i.ops.kind;
        let branch = self.config.branch;
        let past = std::mem::take(&mut self.past);
        let known = |clock: u64| clock + 1 + s.fetch;
        // The next PC is known at the end of D, of the address adder, of
        // the memory read and of X.
        let decode = known(start);
        let adder = known(t + s.address);
        let memory = known(t + s.memory);
        let execute = known(t + s.execute);
        self.fetched = match kind {
            Kind::Seq => return,
            // The word comes from the memory into D.
            Kind::Execute => t + s.memory + 1,
            Kind::Serial => execute,
            _ if branch == Branch::Table => {
                let right = self.predictor.right(i);
                match kind {
                    _ if right => return,
                    Kind::Jump if i.direct => decode,
                    Kind::Jump => adder,
                    Kind::Return => memory,
                    // The next word is in the pipeline already.
                    Kind::Skip if i.taken && !i.jump_after => self.skipped(t, last),
                    _ => execute,
                }
            }
            Kind::Jump | Kind::Return if branch == Branch::Stack && self.predictor.right(i) => {
                if i.direct || kind == Kind::Return {
                    decode.max(past)
                } else {
                    adder
                }
            }
            Kind::Jump if i.direct => decode.max(past),
            Kind::Jump => adder,
            Kind::Return => memory,
            Kind::Skip | Kind::CondJump if branch == Branch::Wait => execute,
            Kind::Skip if matches!(branch, Branch::Past | Branch::Stack) => {
                if i.taken {
                    self.skipped(t, last)
                } else {
                    if i.jump_after {
                        self.past = execute;
                    }
                    return;
                }
            }
            Kind::Skip => match (i.taken, i.jump_after) {
                (false, _) => return,
                (true, false) => self.skipped(t, last),
                (true, true) => execute,
            },
            Kind::CondJump => {
                let back = branch == Branch::Stack && i.direct && i.e < i.pc & 0o777777;
                match (i.taken, back) {
                    (false, false) => return,
                    (true, true) => decode,
                    _ => execute,
                }
            }
        };
    }
}

/// The clock of D of a word that is there at the clock `ready`; 0 is a word
/// that nothing wrote.
fn fetch_after(ready: u64, s: Shape) -> u64 {
    if ready == 0 { 0 } else { ready + s.fetch }
}

/// The group of an instruction whose work the PS does.
pub fn on_the_ps(i: &Insn) -> bool {
    matches!(i.ops.class, Class::Io | Class::Escape) || i.ops.mem == Mem::Other && i.op == 0o123
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operands::operands;

    const FULL: Config = Config {
        name: "",
        shape: SEVEN,
        bypass: true,
        early: false,
        branch: Branch::Static,
        shared_port: true,
        pairs: Pairs::None,
    };

    /// `op a,e(x)` at `pc`, with a memory operand if E is one. The next
    /// PC is `next`.
    fn insn(pc: u32, op: u16, a: usize, e: u32, x: u16, next: u32) -> Insn {
        let ops = operands(op, a, e);
        let refs = match ops.mem {
            Mem::Read => vec![(e, false)],
            Mem::Write => vec![(e, true)],
            Mem::Modify => vec![(e, false), (e, true)],
            _ => vec![],
        };
        Insn {
            pc,
            op,
            fetch: Fetch::Memory(pc),
            ops,
            e,
            index: x,
            passes: 0,
            early_refs: 0,
            refs,
            taken: next != pc + 1,
            next,
            direct: x == 0,
            jump_after: false,
            refills: 0,
        }
    }

    /// The clock of D of each instruction.
    fn clocks(c: Config, program: &[Insn]) -> Vec<u64> {
        let mut p = Pipe::new(c, COSTS);
        let d: Vec<u64> = program
            .iter()
            .map(|i| p.insn(i, Misses::default()))
            .collect();
        // Each clock has one cause.
        assert_eq!(p.total(), p.next);
        d
    }

    const MOVE: u16 = 0o200;
    const MOVEI: u16 = 0o201;
    const ADD: u16 = 0o270;
    const SKIPE: u16 = 0o332;
    const JRST: u16 = 0o254;
    const JUMPE: u16 = 0o322;

    // By hand, from the diagram of the stages. With 7 stages, D is 0, A 1,
    // T 2, M 3, X 4 and W 5.
    #[test]
    fn a_result_goes_to_the_stage_that_needs_it() {
        let to_add = [
            insn(0o1000, MOVE, 1, 0o2000, 0, 0o1001),
            insn(0o1001, ADD, 1, 0o2001, 0, 0o1002),
        ];
        // The load is there after M, and ADD needs it in X: no wait.
        assert_eq!(clocks(FULL, &to_add), [0, 1]);
        // Without the bypass, X of ADD is after W of MOVE: X = 6.
        let slow = Config {
            bypass: false,
            ..FULL
        };
        assert_eq!(clocks(slow, &to_add), [0, 2]);

        let to_index = [
            insn(0o1000, MOVE, 1, 0o2000, 0, 0o1001),
            insn(0o1001, MOVE, 2, 0o2001, 0o2, 0o1002),
        ];
        // A of the second MOVE is after X of the first: A = 5, D = 4.
        assert_eq!(clocks(FULL, &to_index), [0, 4]);
        // With early results, after M: A = 4, D = 3.
        let early = Config {
            early: true,
            ..FULL
        };
        assert_eq!(clocks(early, &to_index), [0, 3]);
        // MOVEI has its result after A: no wait.
        let mut from_adder = to_index.clone();
        from_adder[0] = insn(0o1000, MOVEI, 1, 0o2000, 0, 0o1001);
        assert_eq!(clocks(early, &from_adder), [0, 1]);
        // With 5 stages, the index is added in D: D = 3 after X = 2.
        let five = Config {
            shape: FIVE,
            ..FULL
        };
        assert_eq!(clocks(five, &to_index), [0, 3]);
    }

    #[test]
    fn a_jump_changes_the_fetch_in_the_stage_that_knows_the_target() {
        let after = insn(0o3000, MOVEI, 1, 0, 0, 0o3001);
        // JRST: D 0, F of the target 1, D 2.
        let jrst = insn(0o1000, JRST, 0, 0o3000, 0, 0o3000);
        assert_eq!(clocks(FULL, &[jrst.clone(), after.clone()]), [0, 2]);
        // An indexed JRST: A 1, F 2, D 3. With 8 stages, F F: D 4.
        let indexed = insn(0o1000, JRST, 0, 0o3000, 0o2, 0o3000);
        assert_eq!(clocks(FULL, &[indexed.clone(), after.clone()]), [0, 3]);
        let eight = Config {
            shape: EIGHT,
            ..FULL
        };
        assert_eq!(clocks(eight, &[indexed, after.clone()]), [0, 4]);
        // JUMPE that jumps: X 4, F 5, D 6.
        let jumpe = insn(0o1000, JUMPE, 1, 0o3000, 0, 0o3000);
        assert_eq!(clocks(FULL, &[jumpe.clone(), after.clone()]), [0, 6]);
        // The table knows it the second time.
        let table = Config {
            branch: Branch::Table,
            ..FULL
        };
        let there = insn(0o1000, JUMPE, 1, 0o3001, 0, 0o3001);
        let back = insn(0o3001, JRST, 0, 0o1000, 0, 0o1000);
        let twice = [there.clone(), back.clone(), there, back];
        assert_eq!(clocks(table, &twice), [0, 6, 8, 9]);
        // 1000 and 3000 have the same entry of the 1024: each one removes
        // the other.
        let back = insn(0o3000, JRST, 0, 0o1000, 0, 0o1000);
        let twice = [jumpe.clone(), back.clone(), jumpe, back];
        assert_eq!(clocks(table, &twice), [0, 6, 8, 14]);
    }

    #[test]
    fn a_skip_over_a_jump() {
        // SKIPE 2000 / JRST 3000 / MOVEI.
        let mut skip = insn(0o1000, SKIPE, 0, 0o2000, 0, 0o1002);
        skip.jump_after = true;
        let next = insn(0o1002, MOVEI, 1, 0, 0, 0o1003);
        // Static: the fetch went to 3000; after X (4), F 5, D 6.
        assert_eq!(clocks(FULL, &[skip.clone(), next.clone()]), [0, 6]);
        // Past: the word of JRST passes empty.
        let past = Config {
            branch: Branch::Past,
            ..FULL
        };
        assert_eq!(clocks(past, &[skip.clone(), next]), [0, 2]);
        // No skip. Static: JRST in D 1, its target in D 3. Past: the
        // target after X of the skip, D 6.
        (skip.taken, skip.next) = (false, 0o1001);
        let jrst = insn(0o1001, JRST, 0, 0o3000, 0, 0o3000);
        let target = insn(0o3000, MOVEI, 1, 0, 0, 0o3001);
        let program = [skip, jrst, target];
        assert_eq!(clocks(FULL, &program), [0, 1, 3]);
        assert_eq!(clocks(past, &program), [0, 1, 6]);
    }

    #[test]
    fn misses_and_a_full_write_queue_stop_the_pipeline() {
        let mut p = Pipe::new(FULL, COSTS);
        let i = insn(0o1000, MOVE, 1, 0o2000, 0, 0o1001);
        let m = Misses {
            fetch: true,
            data: 1,
        };
        assert_eq!(p.insn(&i, m), 22);
        assert_eq!(
            p.insn(&insn(0o1001, MOVEI, 2, 0, 0, 0o1002), Misses::default()),
            45
        );
        // Stores in each clock: each write takes 2 clocks, so after 32
        // stores the 16 words of the queue are full, and each store waits.
        let mut p = Pipe::new(FULL, COSTS);
        for k in 0..100 {
            p.insn(&insn(k, 0o202, 1, 0o2000 + k, 0, k + 1), Misses::default());
        }
        assert_eq!(p.total(), 100 + p.clocks[Cause::Queue as usize]);
        assert_eq!(p.clocks[Cause::Queue as usize], 100 * 2 - 32 - 99);
    }

    #[test]
    fn two_instructions_in_one_clock() {
        let two = |ports, aligned| Config {
            branch: Branch::Past,
            pairs: Pairs::Two {
                ports,
                aligned,
                over_skip: false,
                lane: Lane::Full,
            },
            ..FULL
        };
        // Four immediate instructions with no common AC.
        let free: Vec<Insn> = (0..4)
            .map(|k| insn(0o1001 + k, MOVEI, k as usize, 0, 0, 0o1002 + k))
            .collect();
        assert_eq!(clocks(two(1, false), &free), [0, 0, 1, 1]);
        // From an odd address, the first one has no partner.
        assert_eq!(clocks(two(1, true), &free), [0, 1, 1, 2]);
        // The second one needs the result of the first one.
        let chain = [
            insn(0o1000, MOVEI, 1, 0, 0, 0o1001),
            insn(0o1001, ADD, 1, 0o2000, 0, 0o1002),
        ];
        assert_eq!(clocks(two(1, false), &chain), [0, 1]);
        // Two reads need two ports.
        let reads = [
            insn(0o1000, MOVE, 1, 0o2000, 0, 0o1001),
            insn(0o1001, MOVE, 2, 0o2001, 0, 0o1002),
        ];
        assert_eq!(clocks(two(1, false), &reads), [0, 1]);
        assert_eq!(clocks(two(2, false), &reads), [0, 0]);

        // A skip that skips: the skipped word is the second one, and the
        // word after it is in the next clock. If the skip is the second
        // one, the skipped word is the first one of the next clock, and
        // the word after it is the second one.
        let skip = insn(0o1001, SKIPE, 0, 0o2000, 0, 0o1003);
        let after = [
            insn(0o1003, MOVEI, 1, 0, 0, 0o1004),
            insn(0o1004, MOVEI, 2, 0, 0, 0o1005),
        ];
        let first = [skip.clone(), after[0].clone(), after[1].clone()];
        assert_eq!(clocks(two(1, false), &first), [0, 1, 1]);
        let before = insn(0o1000, MOVEI, 3, 0, 0, 0o1001);
        let second = [before, skip, after[0].clone(), after[1].clone()];
        assert_eq!(clocks(two(1, false), &second), [0, 0, 1, 2]);

        // SKIPE that does not skip, with the JRST after it: the JRST goes
        // with it, and its target waits for X of the skip (4): D 6.
        let mut skip = insn(0o1000, SKIPE, 0, 0o2000, 0, 0o1001);
        skip.jump_after = true;
        let program = [
            skip,
            insn(0o1001, JRST, 0, 0o3000, 0, 0o3000),
            insn(0o3000, MOVEI, 1, 0, 0, 0o3001),
        ];
        assert_eq!(clocks(two(1, false), &program), [0, 0, 6]);
    }

    #[test]
    fn a_skip_goes_with_the_word_after_the_skipped_one() {
        let c = Config {
            branch: Branch::Table,
            pairs: Pairs::Two {
                ports: 1,
                aligned: false,
                over_skip: true,
                lane: Lane::Full,
            },
            ..FULL
        };
        // Twice SKIPE / (skipped) / JRST back. The first time, the table
        // does not know the skip: the skipped word is the second one, and
        // JRST has D 1, its target D 3. The second time, JRST goes with the
        // skip.
        let skip = insn(0o1000, SKIPE, 0, 0o2000, 0, 0o1002);
        let back = insn(0o1002, JRST, 0, 0o1000, 0, 0o1000);
        let twice = [skip.clone(), back.clone(), skip, back];
        assert_eq!(clocks(c, &twice), [0, 1, 3, 3]);
    }
}
