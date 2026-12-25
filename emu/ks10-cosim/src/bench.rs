//! The testbench of the core (tb/core/tb_core.cpp) as a child process.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ks10_core_pl::state::State;
use ks10_core_soft::Machine;
use ks10_machine::debug::IoCycle;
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
    Limit,
    /// Before the limit, by a request of the testbench.
    Request,
    /// The core waits for the answer to an I/O instruction.
    Io(IoCycle),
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
    /// An I/O instruction whose device does not answer: its page fail is done on
    /// `ks10-core-soft`. The words of memory that changed.
    pub failed: Option<Vec<(u32, W36)>>,
}

pub struct Bench {
    /// The state of the core at the last stop.
    known: Option<State>,
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    line: String,
    /// The passes of the instruction that waits for the PS.
    now: Option<Record>,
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
            now: None,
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

    /// Run to the limit of `n` instructions, or for `max` clocks. `wait` is the
    /// chance of 256 that the memory makes a read and a write wait. If both are
    /// 0, the times are those of the board. After [`Cause::Io`], the run goes on
    /// with [`Bench::answer_io`].
    pub fn go(&mut self, n: u64, wait: (u32, u32), max: u64, out: &mut Run) -> R<Cause> {
        *out = Run::default();
        self.known = None;
        writeln!(self.input, "g {n:x} {:x} {:x} {max:x}", wait.0, wait.1).map_err(text)?;
        self.now = None;
        self.records(out)
    }

    /// Give the core the word `answer` of an I/O read, or `None` if no device
    /// answers, the requests of the devices, and the limit from the start of the
    /// run. `out` gets the records after it.
    pub fn answer_io(&mut self, answer: Option<W36>, bus: u8, n: u64, out: &mut Run) -> R<Cause> {
        out.records.clear();
        let (bad, word) = (u8::from(answer.is_none()), answer.unwrap_or(W36::ZERO));
        writeln!(self.input, "v {bad} {:x} {bus:x} {n:x}", word.get()).map_err(text)?;
        self.records(out)
    }

    fn records(&mut self, out: &mut Run) -> R<Cause> {
        self.input.flush().map_err(text)?;
        let mut now = self.now.take();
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
            } else if let Some(r) = line.strip_prefix("o ") {
                let &[address, kind, word] = &numbers(r)?[..] else {
                    return Err(format!("a bad I/O instruction: {line}"));
                };
                self.now = now;
                return Ok(Cause::Io(IoCycle {
                    address: address as u32,
                    write: kind & 1 != 0,
                    byte: kind & 2 != 0,
                    word: W36::wrap(word),
                }));
            } else if let Some(r) = line.strip_prefix("e ") {
                let (cause, clocks) = r.split_once(' ').ok_or("a bad end")?;
                out.clocks = u64::from_str_radix(clocks, 16).map_err(|e| e.to_string())?;
                let cause = match cause {
                    "i" => Cause::Instruction,
                    "l" => Cause::Limit,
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
