//! The lockstep mode of `ks10-pl` (docs/pl-core.md, decision 56, and
//! "Verification", "The lockstep mode"): DEC diagnostics in sequence from
//! one power on of the core, at full speed, with a compare at each stop.
//!
//! - The images are the text of `ks10-core-uop/examples/diag_image.rs`,
//!   which `tb_ks10 --diag` reads too. They hold third-party words, so
//!   they stay in `build/`.
//! - Start: the power-up in step mode, as in `cases`. Before each image,
//!   the guest memory goes to 0 on both sides, as at the power on of
//!   `tb_ks10 --diag` with the fill 0 (each word that is not 0, through
//!   GUEST); then both sides get the master reset, all ones in word 0 and
//!   the run to the halt loop; then the start of `tb_ks10 --diag`: the
//!   words through GUEST, PC through ALU_REGS, and the console bits 073.
//!   There is no EXECUTE. Without the clear, PASCNT of one program stays
//!   for the next: DSKAB then passes at once with the count of DSKAA.
//! - Time base: after the power on, TICK_MODE, the increments and the
//!   counters of the core must be DEVICE and those of the model. With
//!   `--ucycle-ns X`, both sides change the increment after the power-up
//!   and before the first image (decisions 64 and 68): the core with
//!   `PlCore::change_increment`, the model with `set_ucycle_ns`.
//! - Run: CTRL.RUN with RUN_LIMIT `period`. At each stop the model steps
//!   to the microcycle of the stop, and the stop service of the PS serves
//!   it with the devices of the PS ([`crate::session::Pair::serve`]). At
//!   each LIMIT stop, the four counters of the time base of the core must
//!   be those of the model (decision 68).
//! - Script: the answers to SUBSM are typed at a LIMIT stop when the CTY
//!   output of the PS is quiet (`Script::tick`), into both consoles.
//! - End of an image: HALT, the pass count, the PC of the end, or the
//!   pass text of SUBSM on the CTY of the PS. Then the full compare: the
//!   state, the RAM file, all guest memory, the page table, and the CTY
//!   text of the PS against that of the model. A program passes with
//!   PASCNT, with its end PC, or with "END PASS n." and no "ERROR".
//! - The CTY output of each image starts empty on both sides, so that the
//!   script and the pass text see only the output of that image.

use std::io::Write;

use ks10_core_uop::alu;
use ks10_core_uop::cases;
use ks10_core_uop::cram::ram_mask;
use ks10_machine::console::Script;
use ks10_machine::time::Increment;
use pdp10::W36;
use plio::Regs;
use plio::regmap::ks10 as rm;

use crate::core::PlCore;
use crate::regs::cause_name;
use crate::session::{
    self, End, EndRule, Outcome, Pair, Pass, check_fill, check_rom, check_time_base, load_cram,
    new_model, power_on, power_up,
};

/// RUN_LIMIT of the runs between the stops: below the depth of the trace.
pub const PERIOD: u32 = 1000;
/// The most microcycles without an instruction (STALL_CYCLES of
/// `ks10-core-uop/tests/diag.rs` and of `tb_ks10`).
pub const STALL_CYCLES: u64 = 10_000_000;
/// The microcycles of one image, at most.
pub const IMAGE_LIMIT: u64 = 2_000_000_000;
/// PASCNT, the pass count of a diagnostic.
pub const PASCNT: usize = 0o30047;

/// The image of a diagnostic (`examples/diag_image.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub name: String,
    pub iterations: u64,
    pub start: u64,
    /// The left and right half switches of SUBSM.
    pub subsm: Option<(String, String)>,
    pub end_pc: Option<u64>,
    pub words: Vec<(usize, u64)>,
}

/// The text of an image. Numbers are octal.
pub fn parse_image(text: &str) -> Result<Image, String> {
    let mut im = Image::default();
    let oct = |s: Option<&str>, line: &str| -> Result<u64, String> {
        s.and_then(|v| u64::from_str_radix(v, 8).ok())
            .ok_or_else(|| format!("not an octal number in the line {line:?}"))
    };
    for line in text.lines() {
        let mut f = line.split_whitespace();
        match f.next() {
            None => {}
            Some(k) if k.starts_with('#') => {}
            Some("diag") => {
                im.name = f.next().ok_or("diag without a name")?.to_string();
                im.iterations = oct(f.next(), line)?;
                im.start = oct(f.next(), line)?;
            }
            Some("subsm") => {
                let lh = f.next().ok_or("subsm without switches")?.to_string();
                let rh = f.next().ok_or("subsm without switches")?.to_string();
                im.subsm = Some((lh, rh));
            }
            Some("end_pc") => im.end_pc = Some(oct(f.next(), line)?),
            Some("word") => {
                let a = oct(f.next(), line)? as usize;
                let w = oct(f.next(), line)?;
                im.words.push((a, w));
            }
            Some(k) => return Err(format!("unknown line {k:?}")),
        }
    }
    if im.name.is_empty() || im.words.is_empty() {
        return Err("no diagnostic in the image".into());
    }
    Ok(im)
}

/// A control RAM file in the form of `rtl/gen/ks10_cram.mem`
/// (`examples/cram_mem.rs`): one line of 27 hexadecimal digits for each
/// of the 2048 words.
pub fn parse_cram(text: &str) -> Result<Vec<u128>, String> {
    let mut v = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        if line.len() != 27 {
            return Err(format!("a line of {} digits", line.len()));
        }
        v.push(u128::from_str_radix(line, 16).map_err(|_| format!("not hexadecimal: {line}"))?);
    }
    if v.len() != ks10_core_uop::cram::CRAM_WORDS {
        return Err(format!(
            "{} words, not {}",
            v.len(),
            ks10_core_uop::cram::CRAM_WORDS
        ));
    }
    Ok(v)
}

/// An error message in the CTY output (`has_error` of
/// `ks10-core-uop/tests/diag.rs` and of `tb_ks10`). The help text of DSKDA
/// has the word too: "^E PRINT ERROR PC AND TOTAL ERRORS" (DSKDAM.MAC).
pub fn has_error(out: &str) -> bool {
    out.split("PRINT ERROR PC AND TOTAL ERRORS")
        .any(|part| part.contains("ERROR"))
}

/// The options of `ks10-pl lockstep`.
#[derive(Clone, Debug)]
pub struct Options {
    /// The images, with their names for the text.
    pub images: Vec<Image>,
    /// A control RAM to load through the port, with its name.
    pub cram: Option<(String, Vec<u128>)>,
    pub period: u32,
    /// The switches of SUBSM in place of those of the images.
    pub switches: Option<(String, String)>,
    pub build: Option<u32>,
    /// The increment of both sides after the power-up (`--ucycle-ns`).
    pub ucycle_ns: Option<Increment>,
}

/// The switches of SUBSM for an image under SUBSM: those of the options,
/// else those of the image.
fn switches(im: &Image, o: &Options) -> Option<(String, String)> {
    im.subsm
        .as_ref()
        .map(|s| o.switches.clone().unwrap_or_else(|| s.clone()))
}

/// How an image ends.
enum ImageEnd {
    Pass(String),
    Fail(String),
}

impl<R: Regs> Pair<'_, R> {
    /// One image from the halt loop: the start, the runs, the end, and the
    /// full compare.
    fn image(&mut self, im: &Image, o: &Options) -> Result<(ImageEnd, u64, u64), End> {
        // Each program of `tests/diag.rs` and of `tb_ks10 --diag` starts
        // with a guest memory of 0 (the fill 0). The words that the last
        // image left go to 0 on both sides; the model has the same memory
        // as the core (the full compare at the end of each image).
        for a in 0..rm::MEM_WORDS.reset as usize {
            if self.model.examine(a).is_some_and(|w| w != W36::ZERO) {
                self.model.deposit(a, W36::ZERO);
                self.core.deposit(a, W36::ZERO);
            }
        }
        self.master_reset(Pass::Fast)?;
        for out in [
            &mut self.ps.cty.output,
            &mut self.model.machine_mut().cty.output,
        ] {
            out.clear();
        }
        let start_cycles = self.last.cycles;
        for &(a, w) in &im.words {
            let w = W36::wrap(w);
            if a >= rm::MEM_WORDS.reset as usize || !self.model.deposit(a, w) {
                return Err(End::NotRun(format!(
                    "the word {a:o} of the image is at MEM_WORDS or above"
                )));
            }
            self.core.deposit(a, w);
        }
        let mut script = Script::default();
        let mut want = None;
        if let Some((lh, rh)) = switches(im, o) {
            script.answer("TTY SWITCH CONTROL", "Y\r");
            script.answer("LH SWITCHES", &format!("{lh}\r"));
            script.answer("RH SWITCHES", &format!("{rh}\r"));
            want = Some(format!("END PASS {}.", im.iterations));
        }
        let pc_reg = cases::symbol("A", "PC");
        self.end_rule = Some(EndRule {
            pascnt: (want.is_none() && im.end_pc.is_none()).then_some((PASCNT, im.iterations)),
            end_pc: im.end_pc.map(|pc| (pc_reg, pc)),
            stall: STALL_CYCLES,
            last_instruction: self.last.cycles,
            ..EndRule::default()
        });
        let pc = alu::d_input(W36::wrap(im.start));
        self.model.set_alu(pc_reg, pc);
        self.core.set_alu(pc_reg, pc);
        self.ps.update(self.core);
        // RUN, CONTINUE, TRAP EN, 1 MSEC EN and CACHE EN.
        self.console(0o73);
        let mut limits = 0u64;
        let end = loop {
            let st = self.run(o.period)?;
            if st.cause == rm::status::cause::LIMIT {
                self.check_time("at the LIMIT stop")?;
            }
            let e = self.end_rule.clone().unwrap_or_default();
            let text = String::from_utf8_lossy(&self.ps.cty.output).into_owned();
            if let Some(w) = &want
                && text.contains(w.as_str())
            {
                break if has_error(&text) {
                    ImageEnd::Fail(format!("\"{w}\" with an error message on the CTY"))
                } else {
                    ImageEnd::Pass(format!("\"{w}\""))
                };
            }
            if let Some(c) = e.ended {
                break ImageEnd::Pass(match im.end_pc {
                    Some(pc) => format!("PC {pc:06o} at microcycle {c}"),
                    None => format!("PASCNT {:o} at microcycle {c}", im.iterations),
                });
            }
            if st.cause == rm::status::cause::HALT {
                let code = self.core.examine(0);
                let pc = self.core.examine(1);
                break ImageEnd::Fail(format!(
                    "a halt: code {:o} PC {:o}",
                    code.get(),
                    pc.get() & 0o777777
                ));
            }
            if let Some(c) = e.stalled {
                break ImageEnd::Fail(format!(
                    "no instruction in {STALL_CYCLES} microcycles, at microcycle {c}"
                ));
            }
            if self.last.cycles - start_cycles >= IMAGE_LIMIT {
                break ImageEnd::Fail(format!("no end after {IMAGE_LIMIT} microcycles"));
            }
            if st.cause != rm::status::cause::LIMIT {
                return Err(End::Differ(format!(
                    "microcycle {}: the core stops with {}, not LIMIT",
                    self.last.cycles,
                    cause_name(st.cause)
                )));
            }
            limits += 1;
            // The script at an instruction boundary of the PS: the text
            // goes into both consoles at this microcycle boundary.
            let n = self.ps.cty.input.len();
            script.tick(self.last.instructions, &mut self.ps.cty);
            if self.ps.cty.input.len() != n {
                let typed: Vec<u8> = self.ps.cty.input.iter().skip(n).copied().collect();
                self.model.machine_mut().cty.input.extend(typed);
                self.ps.update(self.core);
            }
        };
        self.end_rule = None;
        self.check_state()?;
        self.check_all_memory()?;
        Ok((end, self.last.cycles - start_cycles, limits))
    }
}

/// A session of `ks10-pl lockstep`. `out` gets the text that must be the
/// same on the board and on the Verilator model; `times` gets BUILD and
/// the wall times.
pub fn run<R: Regs>(
    core: &mut PlCore<R>,
    o: &Options,
    out: &mut dyn Write,
    times: &mut dyn Write,
) -> Result<Outcome, String> {
    let t0 = std::time::Instant::now();
    let (info, fill) = power_on(core, o.build, times)?;
    if fill.get() != 0 {
        return Err(format!(
            "FILL {:o}: the diagnostics need the bitstream with the fill 0",
            fill.get()
        ));
    }
    if o.images.is_empty() {
        return Err("no image".into());
    }
    let ucode = o.cram.as_ref().map_or("ITS", |c| c.0.as_str());
    // The texts of version 6 name no ucycle_ns.
    let ucycle = o
        .ucycle_ns
        .map_or(String::new(), |i| format!(" ucycle_ns {i}"));
    let _ = writeln!(
        out,
        "ks10-pl lockstep: CYCLE_CLOCKS {} FILL {:o} MEM_WORDS {:o} microcode {ucode} period {}{ucycle}",
        info.cycle_clocks(),
        info.fill,
        info.mem_words,
        o.period
    );
    let mut outcome = Outcome::default();
    let fail = |outcome: &mut Outcome, out: &mut dyn Write, line: String| {
        let _ = writeln!(out, "{line}");
        outcome.differ += 1;
        outcome.first_problem.get_or_insert(line);
    };
    if !check_rom(core, out)? {
        fail(
            &mut outcome,
            out,
            "DIFFER the control RAM or the dispatch ROM".into(),
        );
        return Ok(outcome);
    }
    if let Some((name, words)) = &o.cram {
        // The runs start from the halt loop of the ITS microcode (HALTLP),
        // as `tb_ks10 --diag` (`haltlp_check`).
        let haltlp = usize::from(cases::label("HALTLP"));
        let its = ks10_core_uop::machine::Machine::its(fill).cram()[haltlp].bits() & ram_mask();
        if words[haltlp] & ram_mask() != its {
            return Err(format!(
                "{name}: the word at HALTLP {haltlp:04o} is not that of the ITS microcode; the runs start from that halt loop"
            ));
        }
        if !load_cram(core, Some(words), name, out)? {
            fail(
                &mut outcome,
                out,
                "DIFFER the load of the control RAM".into(),
            );
            return Ok(outcome);
        }
    }
    if let Some(t) = check_fill(core, fill) {
        fail(&mut outcome, out, t);
        return Ok(outcome);
    }
    let model = new_model(fill, o.cram.as_ref().map(|c| c.1.as_slice()));
    if let Some(t) = check_time_base(core, &model)? {
        fail(&mut outcome, out, t);
        return Ok(outcome);
    }
    let mut pair = Pair::new(core, model);
    if let Err(End::Differ(t) | End::NotRun(t)) = power_up(&mut pair) {
        fail(&mut outcome, out, format!("DIFFER [power-up] {t}"));
        return Ok(outcome);
    }
    let _ = writeln!(out, "power-up: {} microcycles, equal", pair.last.cycles);
    if let Some(inc) = o.ucycle_ns {
        match pair.change_increment(inc) {
            Ok(t) => {
                let _ = writeln!(out, "{t}");
            }
            Err(t) => {
                fail(&mut outcome, out, format!("DIFFER [ucycle_ns {inc}] {t}"));
                return Ok(outcome);
            }
        }
    }
    let mut ended = false;
    for im in &o.images {
        let name = match switches(im, o) {
            Some((l, r)) => format!("{} under SUBSM, switches {l} {r}", im.name),
            None => im.name.clone(),
        };
        if ended {
            let _ = writeln!(out, "not run (sequence ended) [{name}]");
            continue;
        }
        let ti = std::time::Instant::now();
        let stops0 = pair.stops;
        let ins0 = pair.last.instructions;
        let r = pair.image(im, o);
        let s = pair.stops;
        let stops = session::Stops {
            io: s.io - stops0.io,
            doorbell: s.doorbell - stops0.doorbell,
            deadline: s.deadline - stops0.deadline,
            cty: s.cty - stops0.cty,
        };
        let _ = writeln!(times, "{name}: {:.1} s", ti.elapsed().as_secs_f64());
        match r {
            Ok((ImageEnd::Pass(why), cycles, limits)) => {
                outcome.equal += 1;
                let _ = writeln!(
                    out,
                    "pass [{name}] {why}; {} instructions, {cycles} microcycles, equal at {limits} LIMIT stops; {}",
                    pair.last.instructions - ins0,
                    stops.text()
                );
            }
            Ok((ImageEnd::Fail(why), cycles, _)) => {
                ended = true;
                fail(
                    &mut outcome,
                    out,
                    format!("FAIL [{name}] {why}; equal for {cycles} microcycles"),
                );
            }
            Err(End::Differ(t)) => {
                ended = true;
                fail(&mut outcome, out, format!("DIFFER [{name}] {t}"));
            }
            Err(End::NotRun(t)) => {
                ended = true;
                outcome.not_run += 1;
                let line = format!("NOT RUN [{name}] {t}");
                let _ = writeln!(out, "{line}");
                outcome.first_problem.get_or_insert(line);
            }
        }
        let tail = String::from_utf8_lossy(&pair.ps.cty.output).replace('\r', "");
        if im.subsm.is_some() && !tail.is_empty() {
            let from = tail.len().saturating_sub(300);
            let from = (from..tail.len())
                .find(|&k| tail.is_char_boundary(k))
                .unwrap_or(0);
            let _ = writeln!(
                out,
                "the end of the CTY output of the PS:\n{}",
                &tail[from..]
            );
        }
    }
    let _ = writeln!(
        out,
        "ks10-pl lockstep: {} pass, {} differ or fail, {} not run",
        outcome.equal, outcome.differ, outcome.not_run
    );
    let _ = writeln!(times, "session: {:.1} s", t0.elapsed().as_secs_f64());
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_text() {
        let im = parse_image(
            "# a comment\ndiag DSKXX 12 30000\nsubsm 000000 14000\nend_pc 1234\nword 100 777\nword 101 1\n",
        )
        .unwrap();
        assert_eq!(im.name, "DSKXX");
        assert_eq!((im.iterations, im.start), (0o12, 0o30000));
        assert_eq!(im.subsm, Some(("000000".into(), "14000".into())));
        assert_eq!(im.end_pc, Some(0o1234));
        assert_eq!(im.words, vec![(0o100, 0o777), (0o101, 1)]);
        assert!(parse_image("diag X 1 30000\n").is_err(), "no words");
        assert!(
            parse_image("diag X 9 30000\nword 1 1\n").is_err(),
            "9 is not octal"
        );
        assert!(parse_image("dig X 1 30000\nword 1 1\n").is_err());
    }

    #[test]
    fn cram_text() {
        let line = "0027f900a8fc8071c000001ffff\n";
        let v = parse_cram(&line.repeat(2048)).unwrap();
        assert_eq!(v[2047], 0x0027f900a8fc8071c000001ffff);
        assert!(parse_cram(&line.repeat(2047)).is_err());
        assert!(parse_cram("123\n").is_err());
    }

    #[test]
    fn error_messages() {
        assert!(!has_error("END PASS 1.\r\n"));
        assert!(has_error("ERROR IN 1234\r\nEND PASS 1."));
        assert!(!has_error(
            "^E PRINT ERROR PC AND TOTAL ERRORS\r\nEND PASS 1."
        ));
        assert!(has_error("^E PRINT ERROR PC AND TOTAL ERRORS\r\nERROR"));
    }
}
