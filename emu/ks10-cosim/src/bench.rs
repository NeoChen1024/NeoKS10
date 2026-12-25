//! The testbench of the core (tb/core/tb_core.cpp) as a child process.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use pdp10::{Half, W36};

/// A completed instruction: the records of its passes (`record_t` of
/// rtl/core/pdp10_pkg.sv) together.
#[derive(Clone, Debug, Default)]
pub struct Record {
    pub pc: Half,
    pub word: W36,
    pub next: Half,
    /// The left half of the PC word.
    pub flags: u32,
    /// The writes of main memory, in order: the address and the word.
    pub mem: Vec<(u32, W36)>,
    /// The writes of ACs, in order.
    pub acs: Vec<(usize, W36)>,
    /// The clock of W of the last pass, from the start of the run.
    pub clock: u64,
}

/// Why the core stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The logic does not have the instruction at the PC.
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
    /// The passes of an instruction that a reset divided.
    pub divided: Option<Record>,
}

pub struct Bench {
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

    pub fn memory(&mut self, a: u32, w: W36) -> R<()> {
        writeln!(self.input, "m {a:x} {:x}", w.get()).map_err(text)
    }

    pub fn ac(&mut self, k: usize, w: W36) -> R<()> {
        writeln!(self.input, "s {k:x} {:x}", w.get()).map_err(text)
    }

    pub fn pc(&mut self, pc: Half) -> R<()> {
        writeln!(self.input, "s 10 {:x}", pc.get()).map_err(text)
    }

    /// `flags` is the left half of a PC word.
    pub fn flags(&mut self, flags: u32) -> R<()> {
        writeln!(self.input, "s 11 {:x}", u64::from(flags) << 18).map_err(text)
    }

    /// Run until `n` instructions are done, or for `max` clocks. `wait` is
    /// the chance of 256 that a fetch and a read of data wait.
    pub fn go(&mut self, n: u64, wait: (u32, u32), max: u64, out: &mut Run) -> R<Cause> {
        *out = Run::default();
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
                r.pc = Half::wrap(pc);
                r.word = W36::wrap(word);
                r.next = Half::wrap(next);
                r.flags = (flags << 5) as u32;
                r.clock = clock;
                if kinds & 1 != 0 {
                    r.mem.push((e as u32, W36::wrap(e_val)));
                }
                if kinds & 2 != 0 {
                    r.acs.push((e as usize & 15, W36::wrap(e_val)));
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
                if now.is_some() && cause != Cause::Time {
                    return Err("a stop inside an instruction".into());
                }
                out.divided = now;
                return Ok(cause);
            } else {
                return Err(format!("a bad line: {line}"));
            }
        }
    }

    /// The ACs, the PC and the flags.
    pub fn state(&mut self) -> R<([W36; 16], Half, u32)> {
        writeln!(self.input, "x").map_err(text)?;
        self.input.flush().map_err(text)?;
        let v = numbers(self.answer()?)?;
        if v.len() != 18 {
            return Err("a bad state".into());
        }
        let ac = std::array::from_fn(|k| W36::wrap(v[k]));
        Ok((ac, Half::wrap(v[16]), (v[17] >> 18) as u32))
    }

    /// All words of the memory.
    pub fn dump(&mut self) -> R<Vec<W36>> {
        writeln!(self.input, "d").map_err(text)?;
        self.input.flush().map_err(text)?;
        (0..1 << 18)
            .map(|_| Ok(W36::wrap(numbers(self.answer()?)?[0])))
            .collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = writeln!(self.input, "q");
        let _ = self.input.flush();
        let _ = self.child.wait();
    }
}
