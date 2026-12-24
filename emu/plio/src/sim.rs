//! The register window of the Verilator model of a design: a testbench
//! that runs as a child process and answers register accesses on its
//! standard input and output (for example `archive/ucode-core/tb/ks10/tb_ks10_sys.cpp
//! --serve`). The same driver code then runs on the board and on the model.
//!
//! The protocol is lines of text; offsets and values are hexadecimal:
//!
//! ```text
//! r OFF        read one register; the answer is one line with the value
//! R OFF N      read N registers from OFF on; the answer is one line with
//!              N values, separated by spaces
//! w OFF VAL    write a register; no answer
//! c N          clock the design until it stops, at most N clocks; the
//!              answer is one line with the last value of the status
//!              register ([`Regs::clock_until_stop`])
//! q            end
//! ```

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::Regs;

/// The register window of a testbench in a child process.
pub struct PipeRegs {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    fault: Option<String>,
    line: String,
}

impl PipeRegs {
    /// Start `program` with `args`; it must answer the protocol of this
    /// module.
    pub fn spawn(program: &str, args: &[&str]) -> std::io::Result<Self> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no stdin"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;
        Ok(PipeRegs {
            child,
            input,
            output: BufReader::new(output),
            fault: None,
            line: String::new(),
        })
    }

    fn send(&mut self, text: &str) {
        if self.fault.is_some() {
            return;
        }
        if let Err(e) = self.input.write_all(text.as_bytes()) {
            self.fault = Some(format!("write to the model: {e}"));
        }
    }

    /// One line of the answer, with `n` values.
    fn answer(&mut self, out: &mut [u32]) {
        out.fill(0);
        if self.fault.is_some() {
            return;
        }
        if let Err(e) = self.input.flush() {
            self.fault = Some(format!("write to the model: {e}"));
            return;
        }
        self.line.clear();
        match self.output.read_line(&mut self.line) {
            Ok(0) => self.fault = Some("the model ended".into()),
            Err(e) => self.fault = Some(format!("read from the model: {e}")),
            Ok(_) => {
                let mut n = 0;
                for (k, w) in self.line.split_whitespace().enumerate() {
                    match (out.get_mut(k), u32::from_str_radix(w, 16)) {
                        (Some(o), Ok(v)) => *o = v,
                        _ => {
                            self.fault = Some(format!("bad answer of the model: {:?}", self.line));
                            return;
                        }
                    }
                    n += 1;
                }
                if n != out.len() {
                    self.fault = Some(format!("bad answer of the model: {:?}", self.line));
                }
            }
        }
    }
}

impl Regs for PipeRegs {
    fn read32(&mut self, off: usize) -> u32 {
        self.send(&format!("r {off:x}\n"));
        let mut v = [0];
        self.answer(&mut v);
        v[0]
    }

    fn write32(&mut self, off: usize, value: u32) {
        self.send(&format!("w {off:x} {value:x}\n"));
    }

    fn read_many(&mut self, off: usize, out: &mut [u32]) {
        if out.is_empty() {
            return;
        }
        self.send(&format!("R {off:x} {:x}\n", out.len()));
        self.answer(out);
    }

    fn fault(&self) -> Option<String> {
        self.fault.clone()
    }

    fn clock_until_stop(&mut self, clocks: u64) -> Option<u32> {
        self.send(&format!("c {clocks:x}\n"));
        let mut v = [0];
        self.answer(&mut v);
        Some(v[0])
    }
}

impl Drop for PipeRegs {
    fn drop(&mut self) {
        let _ = self.input.write_all(b"q\n");
        let _ = self.input.flush();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A shell script answers the protocol: each read gives 2a (hex), a
    // read of 3 registers gives three values.
    #[test]
    fn protocol() {
        let script = "while read c a b; do case $c in \
                      r) echo 2a;; R) echo 1 2 3;; w) ;; c) echo $a;; q) exit 0;; esac; done";
        let mut p = PipeRegs::spawn("sh", &["-c", script]).unwrap();
        p.write32(0x10, 5);
        assert_eq!(p.read32(0x40), 0x2a);
        let mut v = [0; 3];
        p.read_many(0x300, &mut v);
        assert_eq!(v, [1, 2, 3]);
        // The clock command sends N in hexadecimal; this script answers N.
        assert_eq!(p.clock_until_stop(0x40), Some(0x40));
        assert!(p.fault().is_none());
        let mut v = [0; 2];
        p.read_many(0x300, &mut v);
        assert!(p.fault().is_some(), "three values for two registers");
    }

    #[test]
    fn end_of_the_model() {
        let mut p = PipeRegs::spawn("sh", &["-c", "exit 0"]).unwrap();
        assert_eq!(p.read32(0), 0);
        assert!(p.fault().is_some());
    }
}
