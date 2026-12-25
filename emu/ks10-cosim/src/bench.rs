//! The testbench of the core (tb/core/tb_core.cpp) as a child process.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ks10_core_soft::Machine;
use ks10_core_soft::apr::{Apr, Pi};
use ks10_core_soft::flags::Flags;
use ks10_core_soft::machine::context_word;
use ks10_machine::ecc::check_bits;
use ks10_machine::memory::Stored;
use pdp10::{Half, W36};

/// A completed instruction: the records of its passes (`record_t` of
/// rtl/core/pdp10_pkg.sv) together.
#[derive(Clone, Debug, Default)]
pub struct Record {
    /// An interrupt or a trap, in place of the instruction.
    pub event: bool,
    pub pc: Half,
    pub word: W36,
    pub next: Half,
    /// The left half of the PC word.
    pub flags: u32,
    /// The writes of main memory, in order: the address and the word.
    pub mem: Vec<(u32, W36)>,
    /// The writes of ACs, in order.
    pub acs: Vec<(usize, W36)>,
    /// The writes of ACs of the previous block.
    pub previous: Vec<(usize, W36)>,
    /// The clock of W of the last pass, from the start of the run.
    pub clock: u64,
}

/// Why the core stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The logic does not have the instruction at the PC, or the interrupt
    /// before it, or it has a page fail.
    Instruction,
    Request,
    /// The core did not stop, and had a reset.
    Time,
}

/// What one run gave.
#[derive(Default)]
pub struct Run {
    pub records: Vec<Record>,
    pub clocks: u64,
    /// The passes of an instruction that a reset divided, or that does not
    /// end in the logic: a page fail, or an LUUO with an instruction for the
    /// PS.
    pub divided: Option<Record>,
}

/// The state of the processor, without the page table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub acs: [[W36; 16]; 8],
    pub pc: Half,
    /// The left half of the PC word.
    pub flags: u32,
    /// The words from ST_UBR to ST_BUS of rtl/core/pdp10_pkg.sv.
    pub sys: [W36; 11],
}

impl State {
    pub fn of(m: &Machine) -> State {
        let mut acs = m.blocks;
        acs[usize::from(m.cur_block)] = m.ac;
        let [d1, d2, d3, d4] = m.dbr;
        let bus = W36::wrap(u64::from(m.io.requests()));
        State {
            acs,
            pc: m.pc,
            flags: m.flags.0 & Flags::ALL,
            sys: [
                // The core keeps the bits that RDUBR gives.
                context_word(m),
                m.ebr,
                d1,
                d2,
                d3,
                d4,
                m.apr.word(),
                m.pi.word(),
                m.pcst,
                m.timer.quan,
                bus,
            ],
        }
    }

    /// Give a processor this state: what the PS does at a stop. The page table
    /// is empty after it.
    pub fn put(&self, m: &mut Machine) {
        let word = |k: usize| self.sys[k];
        (m.ubr, m.ebr) = (word(0), word(1));
        m.cur_block = m.ubr.field(6, 8) as u8;
        m.blocks = self.acs;
        m.ac = self.acs[usize::from(m.cur_block)];
        m.pc = self.pc;
        m.flags = Flags(self.flags);
        m.paging = m.ebr.bit(13);
        m.dbr.copy_from_slice(&self.sys[2..6]);
        m.apr = Apr {
            enabled: word(6).field(6, 13) as u8,
            flags: word(6).field(24, 31) as u8,
            level: word(6).field(33, 35) as u8,
        };
        m.pi = Pi {
            on: word(7).bit(28),
            active: word(7).field(29, 35) as u8,
            requested: word(7).field(11, 17) as u8,
            in_progress: word(7).field(21, 27) as u8,
        };
        m.pcst = word(8);
        m.timer.quan = word(9);
        m.pager.clear_all();
    }

    /// Each value with its number in the testbench.
    fn words(&self) -> impl Iterator<Item = W36> {
        let acs = self.acs.into_iter().flatten();
        let two = [
            W36::wrap(self.pc.get()),
            W36::wrap(u64::from(self.flags) << 18),
        ];
        acs.chain(two).chain(self.sys)
    }

    /// The values that differ, for a message.
    pub fn differences(&self, other: &State) -> String {
        const NAMES: [&str; 13] = [
            "PC", "flags", "UBR", "EBR", "DBR1", "DBR2", "DBR3", "DBR4", "APR", "PI", "PCST",
            "quantum", "bus",
        ];
        let pairs = self.words().zip(other.words()).enumerate();
        pairs
            .filter(|(_, (a, b))| a != b)
            .map(|(k, (a, b))| {
                let name = match k.checked_sub(128) {
                    Some(n) => NAMES[n].to_string(),
                    None => format!("AC {:o} of block {}", k % 16, k / 16),
                };
                format!("{name} {}, {}", a.halves_text(), b.halves_text())
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

pub struct Bench {
    /// The state of the core at the last stop.
    known: Option<State>,
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    line: String,
}

type R<T> = Result<T, String>;

fn text(e: std::io::Error) -> String {
    format!("the testbench: {e}")
}

fn numbers(s: &str) -> R<Vec<u64>> {
    s.split_whitespace()
        .map(|x| u64::from_str_radix(x, 16).map_err(|e| format!("{s:?}: {e}")))
        .collect()
}

/// The 64-bit word of the memory (docs/memory-word.md).
fn word(line: &str) -> R<Stored> {
    let v = numbers(line)?[0];
    if v >> 43 != 0 {
        return Err(format!("not a word: {v:x}"));
    }
    Ok(Stored {
        data: W36::wrap(v & W36::MASK),
        check: (v >> 36) as u8,
    })
}

impl Bench {
    pub fn new(program: &str, seed: u64) -> R<Self> {
        let mut child = Command::new(program)
            .arg(seed.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = child.stdout.take().ok_or("no stdout")?;
        Ok(Bench {
            known: None,
            child,
            input: BufWriter::new(input),
            output: BufReader::new(output),
            line: String::new(),
        })
    }

    fn answer(&mut self) -> R<&str> {
        self.line.clear();
        match self.output.read_line(&mut self.line).map_err(text)? {
            0 => Err("the testbench ended".into()),
            _ => Ok(self.line.trim_end()),
        }
    }

    /// Write a word with correct check bits.
    pub fn memory(&mut self, a: u32, w: W36) -> R<()> {
        let check = check_bits(w);
        self.store(a, Stored { data: w, check })
    }

    /// Write a word as it is.
    pub fn store(&mut self, a: u32, w: Stored) -> R<()> {
        let v = u64::from(w.check) << 36 | w.data.get();
        writeln!(self.input, "m {a:x} {v:x}").map_err(text)
    }

    /// Give the core the word `a` of `m`, also with wrong check bits.
    pub fn copy(&mut self, m: &Machine, a: u32) -> R<()> {
        self.store(a, m.mem.stored(a as usize))
    }

    pub fn read(&mut self, a: u32) -> R<Stored> {
        writeln!(self.input, "r {a:x}").map_err(text)?;
        self.input.flush().map_err(text)?;
        word(self.answer()?)
    }

    /// Clear the page table of the core.
    pub fn sweep(&mut self) -> R<()> {
        writeln!(self.input, "s 8d 0").map_err(text)
    }

    /// Give the core the state `s`.
    pub fn load(&mut self, s: &State) -> R<()> {
        let old: Vec<_> = self.known.iter().flat_map(State::words).collect();
        for (k, w) in s.words().enumerate() {
            if old.get(k) != Some(&w) {
                writeln!(self.input, "s {k:x} {:x}", w.get()).map_err(text)?;
            }
        }
        self.known = Some(s.clone());
        Ok(())
    }

    /// Run until `n` instructions are done, or for `max` clocks. `wait` is
    /// the chance of 256 that the memory makes a read and a write wait. If both
    /// are 0, the times are those of the board.
    pub fn go(&mut self, n: u64, wait: (u32, u32), max: u64, out: &mut Run) -> R<Cause> {
        *out = Run::default();
        self.known = None;
        writeln!(self.input, "g {n:x} {:x} {:x} {max:x}", wait.0, wait.1).map_err(text)?;
        self.input.flush().map_err(text)?;
        let mut now: Option<Record> = None;
        loop {
            let line = self.answer()?;
            if let Some(r) = line.strip_prefix("r ") {
                let v = numbers(r)?;
                let &[pc, word, next, flags, kinds, e, e_val, ac_n, ac_val, clock] = &v[..] else {
                    return Err(format!("a bad record: {line}"));
                };
                let mut r = now.take().unwrap_or_default();
                r.event = kinds & 16 != 0;
                r.pc = Half::wrap(pc);
                r.word = W36::wrap(word);
                r.next = Half::wrap(next);
                r.flags = (flags << 5) as u32;
                r.clock = clock;
                if kinds & 1 != 0 {
                    r.mem.push((e as u32, W36::wrap(e_val)));
                }
                if kinds & 2 != 0 {
                    let list = if kinds & 32 != 0 {
                        &mut r.previous
                    } else {
                        &mut r.acs
                    };
                    list.push((e as usize & 15, W36::wrap(e_val)));
                }
                if kinds & 4 != 0 {
                    r.acs.push((ac_n as usize, W36::wrap(ac_val)));
                }
                if kinds & 8 != 0 {
                    out.records.push(r);
                } else {
                    now = Some(r);
                }
            } else if let Some(r) = line.strip_prefix("e ") {
                let (cause, clocks) = r.split_once(' ').ok_or("a bad end")?;
                out.clocks = u64::from_str_radix(clocks, 16).map_err(|e| e.to_string())?;
                let cause = match cause {
                    "i" => Cause::Instruction,
                    "r" => Cause::Request,
                    _ => Cause::Time,
                };
                out.divided = now;
                return Ok(cause);
            } else {
                return Err(format!("a bad line: {line}"));
            }
        }
    }

    pub fn state(&mut self) -> R<State> {
        writeln!(self.input, "x").map_err(text)?;
        self.input.flush().map_err(text)?;
        let v = numbers(self.answer()?)?;
        if v.len() != 141 {
            return Err("a bad state".into());
        }
        let s = State {
            acs: std::array::from_fn(|b| std::array::from_fn(|k| W36::wrap(v[16 * b + k]))),
            pc: Half::wrap(v[128]),
            flags: (v[129] >> 18) as u32,
            sys: std::array::from_fn(|k| W36::wrap(v[130 + k])),
        };
        self.known = Some(s.clone());
        Ok(s)
    }

    /// The first `n` words of the memory.
    pub fn dump(&mut self, n: usize) -> R<Vec<Stored>> {
        writeln!(self.input, "d {n:x}").map_err(text)?;
        self.input.flush().map_err(text)?;
        (0..n).map(|_| word(self.answer()?)).collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = writeln!(self.input, "q");
        let _ = self.input.flush();
        let _ = self.child.wait();
    }
}
