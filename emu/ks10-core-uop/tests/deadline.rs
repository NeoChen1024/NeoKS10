//! The protocol of the PS for the device stops of the core, on the model
//! alone (archive/ucode-core/docs/pl-core.md, decisions 42 to 47 and 54).
//!
//! The PS gives the core a deadline D, a watch W of word 32 and the bus
//! requests R. It changes them only at a stop of the core, or after a
//! change of the model between microcycles (a master reset, the disk
//! load, an input of the script). The core stops:
//!
//! - at each I/O cycle (`io` bit 0 or 16). The PS then writes R and D
//!   from the record of the word: `io_bus_req` and `io_deadline`, the
//!   values after the I/O cycles and before the devices of the word;
//! - with DOORBELL at a rise of APR flag 25;
//! - with DEADLINE at a NICOND word whose time at its start (t0) is at or
//!   after D, also after an I/O stop of the same word;
//! - with CTY at a NICOND word at or after a processor write of word 32
//!   while W watches it.
//!
//! At a device stop the PS writes R, D and W of the model after the word.
//! Each other microcycle must have no device effect: no event, no device
//! write, and requests equal to R (or to `io_bus_req` after an I/O
//! stop). A microcycle that has one is a miss: the core would not have
//! stopped there. The test steps the model with `Stepper::step`, one
//! microcycle at a time, as the co-simulation does; `step_idle` would
//! jump over words (archive/ucode-core/docs/pl-core.md, decision 19).
//!
//! The runs must give 0 misses: the ITS boot to IN OPERATION
//! (`KS10_ITS_DISK`, `make microcode`), DSKEC on the DEC microcode V117
//! and DSKAI on the ITS microcode (`KS10_DIAG_DIR`, `make diag-uop`).
//! Three negative runs show that each part of the protocol can fail: the
//! ITS boot without the watch, the ITS boot without a new D at the I/O
//! stops, and DSKEC without the doorbell stop with a DZ11 receive poll of
//! 50 ms (the 1 ms poll hides a missing doorbell stop, decision 46).
//! Their protocols watch the same records as the protocol of the PS, so
//! one run of a workload checks several protocols.

mod common;

use std::path::Path;

use common::FILLS;
use ks10_core_uop::cram;
use ks10_core_uop::machine::Machine;
use ks10_core_uop::ucycle::{CTY_WATCH_ENABLE, Stepper, UCycle};
use ks10_machine::boot::Processor;
use ks10_machine::diag::{dir, load, run_file};
use pdp10::W36;

/// The most microcycles without an instruction.
const STALL_CYCLES: u64 = 10_000_000;

/// A protocol of the PS, and what it saw.
#[derive(Default)]
struct Protocol {
    name: &'static str,
    /// No watch of word 32 (decision 47).
    no_watch: bool,
    /// No new D at an I/O stop.
    no_io_deadline: bool,
    /// No stop at the doorbell (decision 46).
    no_doorbell: bool,
    /// D, W and R as the core has them.
    d: u64,
    w: u32,
    r: u32,
    /// A processor write of the watched word, since the last device stop
    /// of a NICOND word.
    pending: bool,
    misses: u64,
    first_misses: Vec<String>,
    /// Stops by kind: I/O, doorbell, deadline, CTY.
    io_stops: u64,
    doorbells: u64,
    deadlines: u64,
    cty_stops: u64,
    /// I/O stops without a device stop whose `io_deadline` differs from
    /// the deadline after the word.
    io_deadline_differs: u64,
}

impl Protocol {
    fn new(name: &'static str) -> Self {
        Protocol {
            name,
            ..Protocol::default()
        }
    }

    /// The PS reads D, W and R from the model: after a change of the model
    /// between microcycles. A master reset also clears the pending hit.
    fn start(&mut self, s: &Stepper, reset: bool) {
        (self.d, self.w) = s.device_deadline();
        self.r = u32::from(s.bus_requests());
        if reset {
            self.pending = false;
        }
    }

    /// An input of the script: the PS writes D and W.
    fn input(&mut self, s: &Stepper) {
        (self.d, self.w) = s.device_deadline();
    }

    /// The microcycle `u`, which started at the device time `t0` with the
    /// APR flags `flags` and the instruction count `count`. `s` is the
    /// model after it.
    fn microcycle(&mut self, u: &UCycle, t0: u64, flags: u32, count: u64, s: &Stepper) {
        let io = u.io & (1 | 1 << 16) != 0;
        if io {
            self.io_stops += 1;
            self.r = u.io_bus_req;
            if !self.no_io_deadline {
                self.d = u.io_deadline;
            }
        }
        let nicond = u.instructions != count;
        let watched = self.w & CTY_WATCH_ENABLE != 0 && !self.no_watch;
        if watched && u.writes & 2 != 0 && u.mem_address == self.w & 0x3f_ffff {
            self.pending = true;
        }
        let doorbell = !self.no_doorbell && u.apr_flags & !flags & 0o100 != 0;
        let deadline = nicond && t0 >= self.d;
        let cty = nicond && self.pending;
        if doorbell || deadline || cty {
            if doorbell {
                self.doorbells += 1;
            } else if deadline {
                self.deadlines += 1;
            } else {
                self.cty_stops += 1;
            }
            self.r = u.bus_req;
            (self.d, self.w) = s.device_deadline();
            if nicond {
                self.pending = false;
            }
            return;
        }
        let effect = u.events != 0 || u.device_writes != 0;
        let miss = if io {
            effect || u.bus_req != u.io_bus_req
        } else {
            effect || u.io_bus_req != self.r || u.bus_req != self.r
        };
        if io && !miss && u.io_deadline != s.device_deadline().0 {
            self.io_deadline_differs += 1;
        }
        if miss {
            self.misses += 1;
            if self.first_misses.len() < 5 {
                self.first_misses.push(format!(
                    "microcycle {}, instruction {}, t0 {t0} ns, D {} ns, events {}, \
                     device writes {}, requests {:o} {:o} R {:o}, nicond {nicond}",
                    u.cycles,
                    u.instructions,
                    self.d,
                    u.events,
                    u.device_writes,
                    u.io_bus_req,
                    u.bus_req,
                    self.r
                ));
            }
            // As after a stop: the next microcycles test the protocol
            // again.
            self.r = u.bus_req;
            (self.d, self.w) = s.device_deadline();
            self.pending = false;
        }
    }

    fn report(&self) {
        println!(
            "{}: {} misses; stops: I/O {}, doorbell {}, deadline {}, CTY {}; \
             io_deadline differs {}",
            self.name,
            self.misses,
            self.io_stops,
            self.doorbells,
            self.deadlines,
            self.cty_stops,
            self.io_deadline_differs
        );
        for m in &self.first_misses {
            println!("  miss: {m}");
        }
    }
}

/// The model and the protocols that watch it.
struct Run {
    s: Stepper,
    p: Vec<Protocol>,
    /// The time, the APR flags and the instruction count before the next
    /// microcycle.
    t0: u64,
    flags: u32,
    count: u64,
}

impl Run {
    fn new(m: Machine, p: Vec<Protocol>) -> Self {
        let mut r = Run {
            s: Stepper::new(m),
            p,
            t0: 0,
            flags: 0,
            count: 0,
        };
        r.changed(true);
        r
    }

    /// The model changed between microcycles: the PS reads D, W and R.
    fn changed(&mut self, reset: bool) {
        let m = self.s.machine();
        (self.t0, self.flags, self.count) = (m.now(), u32::from(m.apr_flags), m.instructions);
        for p in &mut self.p {
            p.start(&self.s, reset);
        }
    }

    /// One microcycle, and the script at an instruction boundary.
    fn step(&mut self) -> Result<UCycle, String> {
        let u = self.s.step()?;
        for p in &mut self.p {
            p.microcycle(&u, self.t0, self.flags, self.count, &self.s);
        }
        if u.instructions != self.count && self.s.script_tick() {
            for p in &mut self.p {
                p.input(&self.s);
            }
        }
        (self.t0, self.flags, self.count) = (u.time_ns, u.apr_flags, u.instructions);
        Ok(u)
    }

    /// Step until `done`, at most `limit` microcycles.
    fn until(&mut self, limit: u64, done: impl Fn(&Machine) -> bool) -> Result<(), String> {
        for _ in 0..limit {
            if done(self.s.machine()) {
                return Ok(());
            }
            self.step()?;
        }
        Err(format!("no end after {limit} microcycles"))
    }

    /// Step until the CTY output has `text`, at most `limit` microcycles.
    fn until_text(&mut self, text: &str, limit: u64) -> Result<(), String> {
        let (mut seen, mut last) = (0, (self.count, self.s.machine().cycles));
        for _ in 0..limit {
            let u = self.step()?;
            let out = self.s.cty_output();
            if out.len() != seen {
                seen = out.len();
                let from = seen.saturating_sub(2 * text.len());
                if out[from..]
                    .windows(text.len())
                    .any(|w| w == text.as_bytes())
                {
                    return Ok(());
                }
            }
            if u.instructions != last.0 {
                last = (u.instructions, u.cycles);
            } else if u.cycles - last.1 > STALL_CYCLES {
                return Err(format!("no instruction at {:04o}", u.upc));
            }
        }
        Err(format!("no {text:?} after {limit} microcycles"))
    }

    fn report(&self, what: &str) {
        let m = self.s.machine();
        println!(
            "{what}: {} instructions, {} microcycles, {} ns",
            m.instructions,
            m.cycles,
            m.now()
        );
        for p in &self.p {
            p.report();
        }
    }

    fn misses(&self, name: &str) -> u64 {
        let p = self.p.iter().find(|p| p.name == name).expect("a protocol");
        p.misses
    }

    fn io_deadline_differs(&self) -> u64 {
        self.p.iter().map(|p| p.io_deadline_differs).sum()
    }
}

const PS: &str = "the protocol of the PS";
const NO_WATCH: &str = "without the watch";
const NO_IO_DEADLINE: &str = "without a new D at the I/O stops";
const NO_DOORBELL: &str = "without the doorbell stop";

/// The ITS boot to IN OPERATION with the start of `tb_ks10 --its-boot`
/// (archive/ucode-core/docs/pl-core.md, "Verification", "The device side"): power on, the
/// master reset with all ones in word 0 and the run to the halt loop; the
/// disk part of BT; EXECUTE of JRST 1000 with CONTINUE and I/O DATA CYCLE
/// to the halt loop; then RUN, CONTINUE, TRAP EN, 1 MSEC EN and CACHE EN.
/// The script answers DSKDMP with "its" and then ESC g, as
/// tests/its_boot.rs. Each word of the start is a microcycle of the
/// protocol.
#[test]
fn its_boot_to_in_operation() {
    let Some(src) = std::env::var_os("KS10_ITS_DISK") else {
        println!("SKIPPED: deadline protocol on the ITS boot: KS10_ITS_DISK is not set");
        return;
    };
    let copy = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uop-deadline.dsk");
    std::fs::copy(&src, &copy).expect("copy the disk image");
    let mut no_watch = Protocol::new(NO_WATCH);
    no_watch.no_watch = true;
    let mut no_io = Protocol::new(NO_IO_DEADLINE);
    no_io.no_io_deadline = true;
    let mut r = Run::new(
        Machine::its(FILLS[0]),
        vec![Protocol::new(PS), no_watch, no_io],
    );
    let halt_loop = |m: &Machine| m.csl.halt_loop;
    r.until(100_000, halt_loop)
        .expect("power-up to the halt loop");
    r.s.machine_mut().ctrl_master_reset();
    assert!(r.s.deposit(0, W36::ONES));
    r.changed(true);
    r.until(100_000, halt_loop)
        .expect("the halt loop after the reset");
    r.s.attach_disk(0, &copy).expect("attach the copy");
    r.s.boot_disk_load(0).expect("the disk part of BT");
    r.changed(false);
    r.s.set_console_data(W36::wrap(0o254000_001000));
    // EXECUTE, CONTINUE and I/O DATA CYCLE (bits of ks10_ucycle.csl).
    assert!(r.s.set_console(0o106));
    r.until(100_000, |m| !m.csl.cont).expect("EXECUTE");
    r.until(100_000, halt_loop)
        .expect("the halt loop after EXECUTE");
    // RUN, CONTINUE, TRAP EN, 1 MSEC EN and CACHE EN.
    assert!(r.s.set_console(0o073));
    r.s.script_answer("DSKDMP", "its\r");
    r.s.script_answer("\r", "\x1bg");
    let end = r.until_text("IN OPERATION", 400_000_000);
    let _ = std::fs::remove_file(&copy);
    r.report("ITS boot");
    end.expect("IN OPERATION");
    assert_eq!(r.misses(PS), 0, "misses of the protocol of the PS");
    assert_eq!(r.io_deadline_differs(), 0);
    // `Console::deadline` does not depend on word 32 (`INPUT_LOOK`), so the
    // protocol needs no watch of it.
    assert_eq!(
        r.misses(NO_WATCH),
        0,
        "misses of the run without the watch of word 32"
    );
    assert_ne!(
        r.misses(NO_IO_DEADLINE),
        0,
        "the run without a new D has misses"
    );
}

/// A model with the program `name` under SUBSM, started at 30000 as in
/// tests/diag.rs, with the answers of SUBSM.
fn subsm(m: Machine, d: &Path, name: &str, lh: &str, rh: &str, p: Vec<Protocol>) -> Run {
    let mut m = m;
    m.master_reset();
    load(&mut m, d, "subsm");
    load(&mut m, d, &name.to_lowercase());
    m.start_at(0o30000);
    assert!(m.pending_stop.is_none(), "{name}: the start");
    let mut r = Run::new(m, p);
    r.s.script_answer("TTY SWITCH CONTROL", "Y\r");
    r.s.script_answer("LH SWITCHES", &format!("{lh}\r"));
    r.s.script_answer("RH SWITCHES", &format!("{rh}\r"));
    r
}

/// The right half of the switches and the iterations of `name` in
/// SMCPU.CMD.
fn run_line(d: &Path, name: &str) -> (String, u64) {
    let (_, rh, n) = run_file(d)
        .into_iter()
        .find(|(n, ..)| n == name)
        .expect("a program of SMCPU.CMD");
    (rh, n)
}

/// The end of a SUBSM program: "END PASS n." and no error message.
fn end_pass(r: &mut Run, n: u64) {
    let end = r.until_text(&format!("END PASS {n}."), 2_000_000_000);
    let out = String::from_utf8_lossy(r.s.cty_output()).replace('\r', "");
    assert!(end.is_ok(), "{end:?}\n{out}");
    assert!(!out.contains("ERROR"), "an error message\n{out}");
}

/// DSKEC on the DEC microcode V117 (KS10.RAM of the diagnostic tape)
/// under SUBSM with the left half switches 0, as tests/diag.rs runs it,
/// to "END PASS 1.". With the 1 ms DZ11 poll the protocol of the PS has
/// no miss. With a poll of 50 ms, the protocol without the doorbell stop
/// misses the CTY output of DSKEC, and the protocol of the PS has no
/// miss.
#[test]
fn dskec_on_v117() {
    let Some(d) = dir() else {
        println!("SKIPPED: deadline protocol on DSKEC: KS10_DIAG_DIR is not set");
        return;
    };
    let bytes = std::fs::read(d.join("diagnostics..ks10.ram")).expect("KS10.RAM of the tape");
    let (c, _) = cram::cram_from_file(&bytes).expect("a RAM file");
    let (rh, n) = run_line(&d, "DSKEC");
    for poll in [ks10_machine::dz11::CHAR_TIME, 50_000_000] {
        let mut m = Machine::with_microcode(c.clone(), FILLS[0]);
        m.io.dz.set_poll_period(poll);
        let mut no_doorbell = Protocol::new(NO_DOORBELL);
        no_doorbell.no_doorbell = true;
        let p = vec![Protocol::new(PS), no_doorbell];
        let mut r = subsm(m, &d, "DSKEC", "000000", &rh, p);
        end_pass(&mut r, n);
        r.report(&format!("DSKEC on V117, DZ11 poll {poll} ns"));
        assert_eq!(r.misses(PS), 0, "misses of the protocol of the PS");
        assert_eq!(r.io_deadline_differs(), 0);
        if poll != ks10_machine::dz11::CHAR_TIME {
            assert_ne!(
                r.misses(NO_DOORBELL),
                0,
                "the run without the doorbell stop"
            );
        }
    }
}

/// DSKAI on the ITS microcode under SUBSM with the left half switches of
/// tests/diag.rs (000100), to the end of its iterations.
#[test]
fn dskai_on_its() {
    let Some(d) = dir() else {
        println!("SKIPPED: deadline protocol on DSKAI: KS10_DIAG_DIR is not set");
        return;
    };
    let (rh, n) = run_line(&d, "DSKAI");
    let mut r = subsm(
        Machine::its(FILLS[0]),
        &d,
        "DSKAI",
        "000100",
        &rh,
        vec![Protocol::new(PS)],
    );
    end_pass(&mut r, n);
    r.report("DSKAI on ITS");
    assert_eq!(r.misses(PS), 0, "misses of the protocol of the PS");
    assert_eq!(r.io_deadline_differs(), 0);
}
