//! The tests of the driver and of the session on the model of the block
//! (`FakeKs10`): the refusals, the whole session on the model (the
//! precondition of the sequence from one power on, docs/pl-core.md,
//! decision 21), and one fault for each compared value, which the check
//! must find.

use ks10_core_uop::alu::W40;
use ks10_core_uop::cases::FILLS;
use ks10_pl::core::{HALT_READS, POLL_READS, PlCore};
use ks10_pl::fake::{FIELDS, FakeKs10, Fault, Target};
use ks10_pl::session::{self, Options, Outcome, Pass};
use plio::Regs;
use plio::regmap::ks10 as rm;

fn session(regs: FakeKs10, opts: &Options) -> Result<(Outcome, String), String> {
    session_on(regs, opts).map(|(o, out, _)| (o, out))
}

/// A session on a register window: the outcome, the text, and the window
/// after the session.
fn session_on<R: Regs>(regs: R, opts: &Options) -> Result<(Outcome, String, R), String> {
    let mut core = PlCore::new(regs);
    let mut out = Vec::new();
    let mut times = Vec::new();
    let o = session::run(&mut core, opts, &mut out, &mut times)?;
    Ok((o, String::from_utf8(out).unwrap(), core.regs))
}

/// A register window that changes the value of one register.
struct Override {
    inner: FakeKs10,
    off: usize,
    value: u32,
    writes: Vec<(usize, u32)>,
}

impl Regs for Override {
    fn read32(&mut self, off: usize) -> u32 {
        if off == self.off {
            self.value
        } else {
            self.inner.read32(off)
        }
    }
    fn write32(&mut self, off: usize, value: u32) {
        self.writes.push((off, value));
        self.inner.write32(off, value)
    }
}

fn run_override(off: usize, value: u32) -> Result<Outcome, String> {
    let mut core = PlCore::new(Override {
        inner: FakeKs10::new(FILLS[0]),
        off,
        value,
        writes: Vec::new(),
    });
    session::run(
        &mut core,
        &Options::default(),
        &mut Vec::new(),
        &mut Vec::new(),
    )
}

#[test]
fn refusals() {
    let e = run_override(rm::ID.offset, 0x1234).unwrap_err();
    assert!(e.contains("ID"), "{e}");
    let e = run_override(rm::VERSION.offset, 1).unwrap_err();
    assert!(e.contains("VERSION"), "{e}");
    // A core that is not at its power on: FRESH 0, or microcycles.
    let e = run_override(rm::STATUS.offset, 0).unwrap_err();
    assert!(e.contains("power on"), "{e}");
    let e = run_override(rm::MICROCYCLES_LO.offset, 7).unwrap_err();
    assert!(e.contains("power on"), "{e}");
    let mut f = FakeKs10::new(FILLS[1]);
    f.write32(rm::CTRL.offset, rm::ctrl::STEP.mask());
    let e = session(f, &Options::default()).unwrap_err();
    assert!(e.contains("power on"), "{e}");
    // A fill that is not a fill of the tests.
    let e = session(FakeKs10::new(W40::wrap(0o123)), &Options::default()).unwrap_err();
    assert!(e.contains("FILL"), "{e}");
}

// A core whose RUNNING never falls: the driver writes HALT_NOW after
// POLL_READS reads of STATUS and gives an error; it does not hang.
#[test]
fn a_core_that_does_not_stop() {
    let mut core = PlCore::new(Override {
        inner: FakeKs10::new(FILLS[0]),
        off: rm::STATUS.offset,
        value: 1,
        writes: Vec::new(),
    });
    let e = core.step().unwrap_err();
    assert!(e.contains("does not stop"), "{e}");
    let w = &core.regs.writes;
    assert_eq!(
        w.last(),
        Some(&(rm::CTRL.offset, rm::ctrl::HALT_NOW.mask()))
    );
    const { assert!(POLL_READS > HALT_READS) };
}

// The whole session on the model of the block, for both fills: each case
// stays in the scope of step R2d in the sequence, and nothing differs. Each
// pass runs the cases, the programs of `cases::programs` (each after a
// master reset) and a last master reset.
#[test]
fn dry_run() {
    for fill in FILLS {
        for quick in [true, false] {
            let opts = Options {
                quick,
                ..Options::default()
            };
            let (o, out, fake) = session_on(FakeKs10::new(fill), &opts).unwrap();
            assert!(
                o.passed(false),
                "fill {:o} quick {quick}:\n{out}",
                fill.get()
            );
            // The driver answers each I/O stop with the answer of the model.
            assert!(fake.replies > 0, "no I/O stop");
            assert_eq!(fake.replies_differ, 0, "answers of the PS that differ");
            let programs = session::selected_programs(&opts).len();
            assert_eq!(programs, ks10_core_uop::cases::programs().len());
            assert_eq!(o.equal, 2 * (session::selected(&opts).len() + programs + 1));
            assert!(out.contains("power-up: 642 microcycles, equal"), "{out}");
            assert!(out.contains("equal [master reset]"), "{out}");
            assert!(out.contains("equal [program: ITS paging"), "{out}");
        }
    }
}

// The scope cases end as expected on the model of the block.
#[test]
fn scope_cases() {
    use ks10_pl::session::ScopeCase;
    for (sc, pass) in [
        (ScopeCase::Doorbell, Pass::Fast),
        (ScopeCase::Doorbell, Pass::Step),
    ] {
        let opts = Options {
            passes: vec![pass],
            count: Some(1),
            scope_case: Some(sc),
            ..Options::default()
        };
        let (o, out) = session(FakeKs10::new(FILLS[0]), &opts).unwrap();
        assert!(o.passed(true), "{sc:?} {pass:?}:\n{out}");
    }
    // As a normal case, the doorbell case ends the session as NOT RUN: not
    // a pass. A session without a case is an error, not a pass.
    let opts = Options {
        passes: vec![Pass::Fast],
        count: Some(0),
        scope_as_normal: Some(ScopeCase::Doorbell),
        ..Options::default()
    };
    let (o, out) = session(FakeKs10::new(FILLS[0]), &opts).unwrap();
    assert!(!o.passed(false) && o.not_run == 1, "{out}");
    let opts = Options {
        count: Some(0),
        ..Options::default()
    };
    assert!(session(FakeKs10::new(FILLS[0]), &opts).is_err());
}

/// The microcycle of the faults: in the first case after the power-up
/// (642 microcycles).
const AT: u64 = 647;

/// Each value that the check compares, with a bit that the core reports
/// for it, and whether the fault stays from microcycle AT on. The values
/// that the signature does not cover (the counts, the 2901 registers, the
/// stack, the RAM file and the guest memory) stay, so that the check at the
/// end of a case or of a pass sees them.
fn faults() -> Vec<(Fault, String)> {
    let mut v = Vec::new();
    for &name in FIELDS {
        // The bus state is not in the signature: a run at full speed finds
        // it in the state at the halt.
        let persistent = matches!(name, "cycles" | "instructions" | "bus");
        v.push((
            Fault {
                target: Target::Field(name),
                at: AT,
                bit: 0,
                persistent,
            },
            name.to_string(),
        ));
    }
    for k in 0..16 {
        for (target, name) in [(Target::Stack(k), "stack"), (Target::R(k), "r")] {
            v.push((
                Fault {
                    target,
                    at: AT,
                    bit: 1,
                    persistent: true,
                },
                format!("{name}[{k:o}]"),
            ));
        }
    }
    v.push((
        Fault {
            target: Target::Signature,
            at: AT,
            bit: 3,
            persistent: true,
        },
        "SIGNATURE model".into(),
    ));
    v.push((
        Fault {
            target: Target::RamFile(0o1000),
            at: AT,
            bit: 2,
            persistent: true,
        },
        "RAM file 1000:".into(),
    ));
    v.push((
        Fault {
            target: Target::Guest(0o3000),
            at: AT,
            bit: 4,
            persistent: true,
        },
        "guest memory 3000:".into(),
    ));
    v.push((
        Fault {
            target: Target::PageTable(0o401),
            at: AT,
            bit: 13,
            persistent: true,
        },
        "page table 401:".into(),
    ));
    v
}

/// The text of the comparison of the value `name` itself.
fn own(name: &str) -> String {
    if name.ends_with(':') || name.ends_with(" model") {
        name.to_string()
    } else {
        format!(": {name} model ")
    }
}

fn one_case(pass: Pass) -> Options {
    Options {
        passes: vec![pass],
        count: Some(1),
        ..Options::default()
    }
}

// Pass `step`: each fault is found by the comparison of its own value
// ("<name> model <value> core <value>"), at microcycle AT for a field of the
// record, at the end of the pass for the RAM file and the guest memory.
#[test]
fn step_mode_finds_each_fault() {
    for (fault, name) in faults() {
        let (o, out) =
            session(FakeKs10::with_fault(FILLS[1], fault), &one_case(Pass::Step)).unwrap();
        let p = o.first_problem.clone().unwrap_or_default();
        assert_eq!(o.differ, 1, "{name}: not found:\n{out}");
        assert!(p.contains(&own(&name)), "{name}: {p}");
        if !matches!(
            fault.target,
            Target::RamFile(_) | Target::Guest(_) | Target::PageTable(_)
        ) {
            assert!(p.contains(&format!("microcycle {AT}")), "{name}: {p}");
        }
    }
}

// Pass `fast`: a fault of a value of the signature is found by the
// signature at the halt, and the trace gives its microcycle; the other
// values by the check of the counts, of the state or of memory.
#[test]
fn fast_mode_finds_each_fault() {
    for (fault, name) in faults() {
        let (o, out) =
            session(FakeKs10::with_fault(FILLS[0], fault), &one_case(Pass::Fast)).unwrap();
        let p = o.first_problem.clone().unwrap_or_default();
        assert_eq!(o.differ, 1, "{name}: not found:\n{out}");
        match fault.target {
            Target::Field("cycles" | "instructions") => {
                assert!(p.contains("counts at the halt"), "{name}: {p}")
            }
            Target::Field("bus") => {
                assert!(
                    p.contains("state at the halt") && p.contains(&own(&name)),
                    "{name}: {p}"
                )
            }
            Target::Field(_) => assert!(
                p.contains("SIGNATURE") && p.contains(&format!("at microcycle {AT}")),
                "{name}: {p}"
            ),
            Target::Signature => assert!(p.contains("SIGNATURE"), "{name}: {p}"),
            Target::Stack(_) | Target::R(_) => {
                assert!(
                    p.contains("state at the halt") && p.contains(&own(&name)),
                    "{name}: {p}"
                )
            }
            Target::RamFile(_) | Target::Guest(_) | Target::PageTable(_) => {
                assert!(p.contains(&name), "{name}: {p}")
            }
            Target::Scope | Target::IoRequest => unreachable!("faults() has no such fault"),
        }
    }
}

/// The microcycle of the scope stop of a scope case on the model of the
/// block, from the line "SCOPE [..] as expected: microcycle N: ...".
fn scope_stop(sc: session::ScopeCase, pass: Pass) -> u64 {
    let opts = Options {
        passes: vec![pass],
        count: Some(1),
        scope_case: Some(sc),
        ..Options::default()
    };
    let (o, out) = session(FakeKs10::new(FILLS[0]), &opts).unwrap();
    assert!(o.passed(true), "{out}");
    let line = out.lines().find(|l| l.starts_with("SCOPE [")).unwrap();
    let t = line.split("as expected: microcycle ").nth(1).unwrap();
    t.split(':').next().unwrap().parse().unwrap()
}

// A core that gives the expected scope bit of a scope case one microcycle
// before the event of the model does not pass: the model must have the
// doorbell (bit 1) in the same microcycle.
#[test]
fn an_early_scope_bit_does_not_pass() {
    use ks10_pl::session::ScopeCase;
    {
        let (sc, bit) = (ScopeCase::Doorbell, 1);
        for pass in [Pass::Step, Pass::Fast] {
            let at = scope_stop(sc, pass) - 1;
            let fault = Fault {
                target: Target::Scope,
                at,
                bit,
                persistent: false,
            };
            let opts = Options {
                passes: vec![pass],
                count: Some(1),
                scope_case: Some(sc),
                ..Options::default()
            };
            let (o, out) = session(FakeKs10::with_fault(FILLS[0], fault), &opts).unwrap();
            assert!(
                !o.passed(true),
                "{sc:?} {pass:?}: an early scope bit passes:\n{out}"
            );
            assert!(
                out.contains(&format!("microcycle {at}")) && out.contains("the model has no"),
                "{sc:?} {pass:?}:\n{out}"
            );
        }
    }
}

// Pass `fast` of a scope case: a difference in the microcycle before the
// scope stop is found by the trace of that microcycle.
#[test]
fn fast_scope_checks_the_microcycle_before_the_stop() {
    use ks10_pl::session::ScopeCase;
    {
        let sc = ScopeCase::Doorbell;
        let at = scope_stop(sc, Pass::Fast) - 1;
        let fault = Fault {
            target: Target::Field("dp"),
            at,
            bit: 5,
            persistent: false,
        };
        let opts = Options {
            passes: vec![Pass::Fast],
            count: Some(1),
            scope_case: Some(sc),
            ..Options::default()
        };
        let (o, out) = session(FakeKs10::with_fault(FILLS[0], fault), &opts).unwrap();
        assert!(!o.passed(true), "{sc:?}: passes:\n{out}");
        assert!(
            out.contains(&format!(
                "the trace of microcycle {at} before the scope stop"
            )),
            "{sc:?}:\n{out}"
        );
    }
}

// The text of a session does not depend on BUILD, which differs between a
// bitstream and the Verilator model; BUILD goes to the second writer, and
// `Options::build` refuses a core with another value.
#[test]
fn build_is_not_in_the_compared_text() {
    let opts = Options {
        passes: vec![Pass::Fast],
        count: Some(1),
        build: Some(0),
        ..Options::default()
    };
    let mut core = PlCore::new(FakeKs10::new(FILLS[0]));
    let (mut out, mut times) = (Vec::new(), Vec::new());
    let o = session::run(&mut core, &opts, &mut out, &mut times).unwrap();
    let (out, times) = (
        String::from_utf8(out).unwrap(),
        String::from_utf8(times).unwrap(),
    );
    assert!(o.passed(false), "{out}");
    assert!(!out.contains("BUILD"), "{out}");
    assert!(times.contains("BUILD 00000000"), "{times}");
    let opts = Options {
        build: Some(0x5eed_0001),
        ..opts
    };
    let e = session(FakeKs10::new(FILLS[0]), &opts).unwrap_err();
    assert!(e.contains("BUILD 00000000, not 5eed0001"), "{e}");
}

// The programs at full speed and in step mode find a fault of the page
// table at their own check, after the master reset and the program.
#[test]
fn a_program_finds_a_fault_of_the_page_table() {
    for pass in [Pass::Step, Pass::Fast] {
        let fault = Fault {
            target: Target::PageTable(0o1),
            at: 700,
            bit: 0,
            persistent: true,
        };
        let opts = Options {
            passes: vec![pass],
            only: Some("ITS paging".into()),
            ..Options::default()
        };
        let (o, out) = session(FakeKs10::with_fault(FILLS[0], fault), &opts).unwrap();
        let p = o.first_problem.clone().unwrap_or_default();
        assert_eq!(o.differ, 1, "{pass:?}: not found:\n{out}");
        assert!(
            p.contains("[program: ITS paging") && p.contains("page table 1:"),
            "{p}"
        );
    }
}

// The I/O cycles (step R2d): a request of the core that is not that of the
// model differs, in pass `step` at the stop and in pass `fast` in the I/O
// cycles of the run. The program of the ITS I/O instructions has them.
#[test]
fn an_io_request_that_differs_is_found() {
    for pass in [Pass::Step, Pass::Fast] {
        let fault = Fault {
            target: Target::IoRequest,
            at: 0,
            bit: 2,
            persistent: true,
        };
        let opts = Options {
            passes: vec![pass],
            only: Some("ITS I/O instructions".into()),
            ..Options::default()
        };
        let (o, out) = session(FakeKs10::with_fault(FILLS[0], fault), &opts).unwrap();
        let p = o.first_problem.clone().unwrap_or_default();
        assert_eq!(o.differ, 1, "{pass:?}: not found:\n{out}");
        assert!(p.contains("I/O cycle 0 of"), "{pass:?}: {p}");
        // Without the fault the program is equal, and the answers of the PS
        // are those of the model.
        let (o, out, fake) = session_on(FakeKs10::new(FILLS[0]), &opts).unwrap();
        assert!(o.passed(false), "{pass:?}:\n{out}");
        assert!(fake.replies > 0, "{pass:?}: no I/O stop");
        assert_eq!(fake.replies_differ, 0, "{pass:?}");
    }
}

/// A register window that records the writes; each read gives 0.
#[derive(Default)]
struct Recorder {
    writes: Vec<(usize, u32)>,
}

impl Regs for Recorder {
    fn read32(&mut self, _off: usize) -> u32 {
        0
    }
    fn write32(&mut self, off: usize, value: u32) {
        self.writes.push((off, value));
    }
}

// The answer of the PS (spec/regmap.toml, IO_REPLY): IO_REPLY_LO (offset
// 060 hex) with DEC bits 4 to 35 of the word, then IO_REPLY_HI (offset 064
// hex) with DEC bits 0 to 3 in bits 3:0 and LATCH in bit 4. The offsets and
// the bits are literal values from the register map, not the constants of
// the driver.
#[test]
fn the_answer_goes_to_io_reply() {
    use pdp10::W36;
    let word = W36::wrap(0o123456701234);
    for (latch, hi) in [(false, 0x2), (true, 0x12)] {
        let mut core = PlCore::new(Recorder::default());
        core.reply(word, latch);
        assert_eq!(
            core.regs.writes,
            [(0x060, 0x9cbb_829c), (0x064, hi)],
            "LATCH {latch}"
        );
    }
}

/// A register window that inverts IO_REPLY_HI.LATCH in each write.
struct FlipLatch(FakeKs10);

impl Regs for FlipLatch {
    fn read32(&mut self, off: usize) -> u32 {
        self.0.read32(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        let flip = if off == rm::IO_REPLY_HI.offset {
            1 << 4
        } else {
            0
        };
        self.0.write32(off, value ^ flip)
    }
}

// The fake counts the answers that differ from those of its model: an
// answer with the wrong LATCH counts at each I/O stop.
#[test]
fn a_wrong_answer_of_the_ps_is_counted() {
    let opts = Options {
        passes: vec![Pass::Fast],
        only: Some("ITS I/O instructions".into()),
        ..Options::default()
    };
    let (_, out, w) = session_on(FlipLatch(FakeKs10::new(FILLS[0])), &opts).unwrap();
    assert!(w.0.replies > 0, "no I/O stop:\n{out}");
    assert_eq!(w.0.replies_differ, w.0.replies, "{out}");
}

/// What a write of CTRL did at the first I/O stop with `cause`, before the
/// answer: STATUS after the write of CTRL and after the answer, and
/// MICROCYCLES and INSTRUCTIONS before and after the answer.
#[derive(Clone, Copy, Debug, Default)]
struct AtStop {
    in_wait: u32,
    after: u32,
    cycles: (u64, u64),
    instructions: (u64, u64),
}

/// A register window that writes `bits` to CTRL at the first I/O stop
/// with `cause`, before the answer of the driver. After that stop it drops
/// each write of CTRL and reports a fault, so that the session ends there:
/// a run of the changed session can have no end.
struct CtrlAtStop {
    inner: FakeKs10,
    cause: u32,
    bits: u32,
    seen: Option<AtStop>,
}

impl CtrlAtStop {
    fn read64(&mut self, lo: usize) -> u64 {
        let l = self.inner.read32(lo);
        u64::from(self.inner.read32(lo + 4)) << 32 | u64::from(l)
    }
}

impl Regs for CtrlAtStop {
    fn read32(&mut self, off: usize) -> u32 {
        self.inner.read32(off)
    }
    fn fault(&self) -> Option<String> {
        self.seen.map(|_| "the end of the test".into())
    }
    fn write32(&mut self, off: usize, value: u32) {
        if off == rm::CTRL.offset && self.seen.is_some() {
            return;
        }
        if off == rm::IO_REPLY_HI.offset && self.seen.is_none() {
            let st = self.inner.read32(rm::STATUS.offset);
            if rm::status::CAUSE.get(st) == self.cause {
                let c0 = self.read64(rm::MICROCYCLES_LO.offset);
                let i0 = self.read64(rm::INSTRUCTIONS_LO.offset);
                self.inner.write32(rm::CTRL.offset, self.bits);
                let in_wait = self.inner.read32(rm::STATUS.offset);
                self.inner.write32(off, value);
                let after = self.inner.read32(rm::STATUS.offset);
                let c1 = self.read64(rm::MICROCYCLES_LO.offset);
                let i1 = self.read64(rm::INSTRUCTIONS_LO.offset);
                self.seen = Some(AtStop {
                    in_wait,
                    after,
                    cycles: (c0, c1),
                    instructions: (i0, i1),
                });
                return;
            }
        }
        self.inner.write32(off, value)
    }
}

/// The program of the ITS I/O instructions with `bits` written to CTRL at
/// the first I/O stop with `cause`.
fn ctrl_at_stop(pass: Pass, cause: u32, bits: u32) -> AtStop {
    let opts = Options {
        passes: vec![pass],
        only: Some("ITS I/O instructions".into()),
        ..Options::default()
    };
    let mut core = PlCore::new(CtrlAtStop {
        inner: FakeKs10::new(FILLS[0]),
        cause,
        bits,
        seen: None,
    });
    // The session then differs from the model; only the stop counts here.
    let _ = session::run(&mut core, &opts, &mut Vec::new(), &mut Vec::new());
    core.regs.seen.expect("no I/O stop with that cause")
}

// CTRL.STOP and CTRL.HALT_NOW in an I/O stop (spec/regmap.toml): the
// request waits, the wait stays, and the answer continues the run with it.
// HALT_NOW stops the run at once after the answer to a read, and at the
// end of the microcycle of a write; STOP at the end of the instruction.
#[test]
fn stop_and_halt_now_wait_for_the_answer() {
    use rm::status::{BAD_WRITE, CAUSE, IO_WAIT, cause};
    let waits = |s: &AtStop, c: u32| {
        CAUSE.get(s.in_wait) == c && IO_WAIT.get(s.in_wait) == 1 && BAD_WRITE.get(s.in_wait) == 0
    };
    let halt_now = rm::ctrl::HALT_NOW.mask();
    let stop = rm::ctrl::STOP.mask();
    for pass in [Pass::Step, Pass::Fast] {
        let s = ctrl_at_stop(pass, cause::IO_READ, halt_now);
        assert!(waits(&s, cause::IO_READ), "{pass:?}: {s:?}");
        assert_eq!(CAUSE.get(s.after), cause::OPERATOR, "{pass:?}: {s:?}");
        assert_eq!(IO_WAIT.get(s.after), 0, "{pass:?}: {s:?}");
        assert_eq!(s.cycles.1, s.cycles.0, "{pass:?}: {s:?}");
    }
    let s = ctrl_at_stop(Pass::Fast, cause::IO_WRITE, halt_now);
    assert!(waits(&s, cause::IO_WRITE), "{s:?}");
    assert_eq!(CAUSE.get(s.after), cause::OPERATOR, "{s:?}");
    assert_eq!(s.cycles.1, s.cycles.0 + 1, "{s:?}");
    for c in [cause::IO_READ, cause::IO_WRITE] {
        let s = ctrl_at_stop(Pass::Fast, c, stop);
        assert!(waits(&s, c), "{s:?}");
        assert_eq!(CAUSE.get(s.after), cause::OPERATOR, "{s:?}");
        assert_eq!(s.instructions.1, s.instructions.0 + 1, "{s:?}");
    }
}

// CTRL.MASTER_RESET in an I/O stop (spec/regmap.toml): it ends the wait of
// a read and keeps CAUSE; in the wait of a write it is lost and sets
// BAD_WRITE.
#[test]
fn the_master_reset_in_an_io_stop() {
    use rm::status::{BAD_WRITE, CAUSE, IO_WAIT, cause};
    let reset = rm::ctrl::MASTER_RESET.mask() | rm::ctrl::HALT_NOW.mask();
    let s = ctrl_at_stop(Pass::Fast, cause::IO_READ, reset);
    assert_eq!(IO_WAIT.get(s.in_wait), 0, "{s:?}");
    assert_eq!(BAD_WRITE.get(s.in_wait), 0, "{s:?}");
    assert_eq!(CAUSE.get(s.in_wait), cause::IO_READ, "{s:?}");
    let s = ctrl_at_stop(Pass::Fast, cause::IO_WRITE, reset);
    assert_eq!(IO_WAIT.get(s.in_wait), 1, "{s:?}");
    assert_eq!(BAD_WRITE.get(s.in_wait), 1, "{s:?}");
    assert_eq!(CAUSE.get(s.in_wait), cause::IO_WRITE, "{s:?}");
}
