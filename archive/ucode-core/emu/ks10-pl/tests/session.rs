//! The tests of the driver and of the session on the model of the block
//! (`FakeKs10`): the refusals, the whole session on the model (the
//! precondition of the sequence from one power on, docs/pl-core.md,
//! decision 21), and one fault for each compared value, which the check
//! must find.

use ks10_core_uop::alu::W40;
use ks10_core_uop::cases::FILLS;
use ks10_machine::time::Increment;
use ks10_pl::core::{Counters, HALT_READS, POLL_READS, PlCore};
use ks10_pl::diag::{self, PERIOD, parse_image};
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

// The whole session on the model of the block, for both fills: nothing
// differs. Each pass runs the cases, the doorbell case after a master
// reset, the programs of `cases::programs` and `cases::device_programs`
// (each after a master reset) and a last master reset. The PS serves I/O
// stops and device stops, and its answers are those of the model.
#[test]
fn dry_run() {
    for fill in FILLS {
        for quick in [true, false] {
            let opts = Options {
                quick,
                ..Options::default()
            };
            let (o, out, fake) = session_on(FakeKs10::new(fill), &opts).unwrap();
            assert!(o.passed(), "fill {:o} quick {quick}:\n{out}", fill.get());
            // The driver answers each I/O stop with the answer of the model.
            assert!(fake.replies > 0, "no I/O stop");
            assert!(fake.dev_replies > 0, "no device stop");
            assert_eq!(fake.replies_differ, 0, "answers of the PS that differ");
            assert_eq!(fake.time_differ, 0, "time base values that differ");
            let programs = session::selected_programs(&opts, Pass::Fast).len();
            assert_eq!(
                programs,
                ks10_core_uop::cases::programs().len()
                    + ks10_core_uop::cases::device_programs().len()
            );
            assert_eq!(
                o.equal,
                session::items(&opts, Pass::Step).len() + session::items(&opts, Pass::Fast).len()
            );
            assert!(out.contains("equal [WRAPR doorbell]"), "{out}");
            assert!(out.contains("equal [program: CTY output]"), "{out}");
            assert!(out.contains("power-up: 642 microcycles, equal"), "{out}");
            assert!(out.contains("equal [master reset]"), "{out}");
            assert!(out.contains("equal [program: ITS paging"), "{out}");
        }
    }
}

// The NOT RUN case (decision 50) ends the session as NOT RUN: not a pass.
// A session without a case is an error, not a pass.
#[test]
fn the_not_run_case() {
    for pass in [Pass::Fast, Pass::Step] {
        let opts = Options {
            passes: vec![pass],
            count: Some(0),
            not_run_case: true,
            ..Options::default()
        };
        let (o, out) = session(FakeKs10::new(FILLS[0]), &opts).unwrap();
        assert!(!o.passed() && o.not_run == 1, "{pass:?}:\n{out}");
        assert!(
            out.contains("NOT RUN [IORD of controller 0, address 100]"),
            "{out}"
        );
    }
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
        // A wrong MICROCYCLES moves the stop of the step. INSTRUCTIONS is
        // in the stop record.
        let want = match name.as_str() {
            "cycles" => "CTRL.STEP ran 0 microcycles".to_string(),
            "instructions" => "INSTRUCTIONS at the stop".to_string(),
            _ => own(&name),
        };
        assert!(p.contains(&want), "{name}: {p}");
        if !matches!(
            fault.target,
            Target::RamFile(_) | Target::Guest(_) | Target::PageTable(_) | Target::Field("cycles")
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
            Target::Field("cycles") => {
                assert!(p.contains("the core stops with HALT"), "{name}: {p}")
            }
            Target::Field("instructions") => {
                assert!(p.contains("INSTRUCTIONS at the stop"), "{name}: {p}")
            }
            Target::Field("bus") => {
                assert!(
                    p.contains("state at the stop") && p.contains(&own(&name)),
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
                    p.contains("state at the stop") && p.contains(&own(&name)),
                    "{name}: {p}"
                )
            }
            Target::RamFile(_) | Target::Guest(_) | Target::PageTable(_) => {
                assert!(p.contains(&name), "{name}: {p}")
            }
            Target::Cause
            | Target::DeviceStop
            | Target::IoRequest
            | Target::Time
            | Target::TimeRem
            | Target::Msec
            | Target::MsecRem => {
                unreachable!("faults() has no such fault")
            }
        }
    }
}

/// The device programs and the doorbell case, in one pass.
fn device_opts(pass: Pass, only: &str) -> Options {
    Options {
        passes: vec![pass],
        only: Some(only.into()),
        ..Options::default()
    }
}

// A core that does not stop at a device stop (decisions 54 and 56): the
// model has the device effect at a word where the core did not stop, or
// the PS predicts the stop there. The doorbell case and the device
// programs with device stops find it in both passes; without the fault
// they are equal. (The program of the DZ11 has I/O stops only.)
#[test]
fn a_missing_device_stop_is_found() {
    for only in ["WRAPR doorbell", "CTY output", "CH11"] {
        for pass in [Pass::Step, Pass::Fast] {
            let (o, out) = session(FakeKs10::new(FILLS[1]), &device_opts(pass, only)).unwrap();
            assert!(o.passed(), "{only} {pass:?}:\n{out}");
            let fault = Fault {
                target: Target::DeviceStop,
                at: 0,
                bit: 0,
                persistent: true,
            };
            let (o, out) = session(
                FakeKs10::with_fault(FILLS[1], fault),
                &device_opts(pass, only),
            )
            .unwrap();
            let p = o.first_problem.clone().unwrap_or_default();
            assert_eq!(o.differ, 1, "{only} {pass:?}: not found:\n{out}");
            assert!(
                p.contains("the core does not stop") || p.contains("the core did not stop"),
                "{only} {pass:?}: {p}"
            );
        }
    }
}

// A core that gives another CAUSE at a stop: the stop check finds it.
#[test]
fn a_wrong_cause_is_found() {
    for pass in [Pass::Step, Pass::Fast] {
        let fault = Fault {
            target: Target::Cause,
            at: 0,
            bit: 0,
            persistent: true,
        };
        let (o, out) = session(
            FakeKs10::with_fault(FILLS[0], fault),
            &device_opts(pass, "CTY output"),
        )
        .unwrap();
        assert_eq!(o.differ, 1, "{pass:?}: not found:\n{out}");
    }
}

/// A register window that holds the writes of BUS_REQ, DEADLINE and
/// CTY_WATCH in a device stop back until after DEV_REPLY: a PS that writes
/// in the wrong order.
struct LateWrites {
    inner: FakeKs10,
    held: Vec<(usize, u32)>,
    late: u64,
}

impl Regs for LateWrites {
    fn read32(&mut self, off: usize) -> u32 {
        self.inner.read32(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        let device = [
            rm::BUS_REQ.offset,
            rm::DEADLINE_LO.offset,
            rm::DEADLINE_HI.offset,
            rm::CTY_WATCH.offset,
        ];
        let dev_wait = rm::status::DEV_WAIT.get(self.inner.read32(rm::STATUS.offset)) != 0;
        if device.contains(&off) && dev_wait {
            self.held.push((off, value));
            return;
        }
        self.inner.write32(off, value);
        if off == rm::DEV_REPLY.offset {
            self.late += self.held.len() as u64;
            for (o, v) in std::mem::take(&mut self.held) {
                self.inner.write32(o, v);
            }
        }
    }
}

// The stop service writes the device registers before DEV_REPLY (decision
// 48). If they come after it in a run, the core runs on with the old
// DEADLINE, and the session finds a difference at the next device stop.
// (In pass `step` the step ends at DEV_REPLY, so the order does not show.)
#[test]
fn device_writes_after_the_reply_are_found() {
    {
        let pass = Pass::Fast;
        let w = LateWrites {
            inner: FakeKs10::new(FILLS[0]),
            held: Vec::new(),
            late: 0,
        };
        let (o, out, w) = session_on(w, &device_opts(pass, "CTY output")).unwrap();
        assert!(w.late > 0, "{pass:?}: no write held back");
        assert_eq!(o.differ, 1, "{pass:?}: not found:\n{out}");
        let p = o.first_problem.clone().unwrap_or_default();
        assert!(p.contains("DEADLINE"), "{pass:?}: {p}");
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
    assert!(o.passed(), "{out}");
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
        assert!(p.contains("the I/O cycle"), "{pass:?}: {p}");
        // Without the fault the program is equal, and the answers of the PS
        // are those of the model.
        let (o, out, fake) = session_on(FakeKs10::new(FILLS[0]), &opts).unwrap();
        assert!(o.passed(), "{pass:?}:\n{out}");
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

// The time base (docs/pl-core.md, decisions 62 to 64 and 68). The
// expected counters below are computed by hand from the increments: each
// microcycle is one event of Q + R/D ns and 41 (Q D + R) / (10 000 D)
// counts, and a change keeps TIME and the MSEC counter and scales each
// remainder to the new denominator, rounded down.

/// A loop of AOS 30047 and JRST 30000 to a PASCNT of 4000 (octal).
const LOOP: &str = "diag LOOP 4000 30000\nword 30000 350000030047\nword 30001 254000030000\n";

/// A lockstep session of the images `texts` with `--ucycle-ns`
/// `ucycle`: the outcome, the text and the window after the session.
fn lockstep<R: Regs>(regs: R, texts: &[&str], ucycle: Option<&str>) -> (Outcome, String, R) {
    let o = diag::Options {
        images: texts.iter().map(|t| parse_image(t).unwrap()).collect(),
        cram: None,
        period: PERIOD,
        switches: None,
        build: None,
        ucycle_ns: ucycle.map(|u| Increment::parse(u).unwrap()),
    };
    let mut core = PlCore::new(regs);
    let mut out = Vec::new();
    let outcome = diag::run(&mut core, &o, &mut out, &mut Vec::new()).unwrap();
    (outcome, String::from_utf8(out).unwrap(), core.regs)
}

/// A register window that drops each write to the offsets `offs`: a
/// driver that does not write those registers.
struct Drop {
    inner: FakeKs10,
    offs: Vec<usize>,
    dropped: u64,
}

impl Drop {
    fn new(offs: &[plio::Reg]) -> Self {
        Drop {
            inner: FakeKs10::new(FILLS[0]),
            offs: offs.iter().map(|r| r.offset).collect(),
            dropped: 0,
        }
    }
}

impl Regs for Drop {
    fn read32(&mut self, off: usize) -> u32 {
        self.inner.read32(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        if self.offs.contains(&off) {
            self.dropped += 1;
        } else {
            self.inner.write32(off, value)
        }
    }
}

const COUNTER_REGS: [plio::Reg; 5] = [
    rm::MSEC,
    rm::MSEC_REM,
    rm::TIME_REM,
    rm::TIME_LO,
    rm::TIME_HI,
];
const INC_REGS: [plio::Reg; 5] = [rm::INC_Q, rm::INC_RD, rm::INC_A, rm::INC_B, rm::INC_M];

/// The line of the change to 1000/3 ns after the power-up of 642
/// microcycles at 40 ns on the ITS microcode: TIME 642 × 40 ns; MSEC 642 ×
/// 1640 / 10 000 counts = 105 (151 octal) and 2880 / 10 000, scaled to
/// 8640 / 30 000.
const CHANGE_333: &str = "ucycle_ns 1000/3 at microcycle 642: TIME 25680 ns, MSEC 0151; TIME_REM 0 of 1 to 0 of 3, MSEC_REM 2880 of 10000 to 8640 of 30000; equal";

// A lockstep session with --ucycle-ns 1000/3 passes: both sides change
// after the power-up, the four counters are equal at each LIMIT stop and at
// the end, and the fake takes each value. The first line names ucycle_ns
// only with the option.
#[test]
fn a_session_with_a_change_of_the_increment_passes() {
    let (o, out, fake) = lockstep(FakeKs10::new(FILLS[0]), &[LOOP], Some("1000/3"));
    assert!(o.passed(), "{out}");
    let first = out.lines().next().unwrap();
    assert!(first.ends_with(" period 1000 ucycle_ns 1000/3"), "{out}");
    assert!(
        out.contains(&format!("power-up: 642 microcycles, equal\n{CHANGE_333}\n")),
        "{out}"
    );
    // More than one LIMIT stop, and more microcycles than one tick at
    // 1000/3 ns (2998 microcycles).
    let limits: u64 = out
        .split(" equal at ")
        .nth(1)
        .and_then(|t| t.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    assert!(limits >= 5, "{out}");
    assert_eq!(fake.time_differ, 0, "{out}");
    let mut core = PlCore::new(fake);
    let t = core.time_base().unwrap();
    assert_eq!(t.inc.ns_parts(), (333, 1, 3));
    assert_eq!(t.inc.msec_parts(), (1, 11_000, 30_000));
    // Without the option: no change and no ucycle_ns in the text.
    let (o, out, fake) = lockstep(FakeKs10::new(FILLS[0]), &[LOOP], None);
    assert!(o.passed(), "{out}");
    assert!(!out.contains("ucycle_ns"), "{out}");
    assert_eq!(fake.time_differ, 0, "{out}");
}

// A driver that does not write the counters after the increments differs
// at the first compare, the read of the core after the change: the MSEC
// remainder stays 2880, now of 30 000. A driver that does not write the
// increments differs there too.
#[test]
fn a_driver_that_does_not_write_the_counters_differs() {
    let (o, out, w) = lockstep(Drop::new(&COUNTER_REGS), &[LOOP], Some("1000/3"));
    assert_eq!(w.dropped, 5, "{out}");
    assert_eq!((o.differ, o.equal), (1, 0), "{out}");
    let p = o.first_problem.unwrap_or_default();
    assert!(
        p.starts_with(
            "DIFFER [ucycle_ns 1000/3] the time base after the change: core increment 1000/3 ns"
        ) && p.contains("MSEC_REM 2880 of 30000; model")
            && p.contains("MSEC_REM 8640 of 30000"),
        "{p}"
    );
    let (o, out, w) = lockstep(Drop::new(&INC_REGS), &[LOOP], Some("1000/3"));
    assert_eq!(w.dropped, 5, "{out}");
    assert_eq!((o.differ, o.equal), (1, 0), "{out}");
    let p = o.first_problem.unwrap_or_default();
    assert!(
        p.contains("the time base after the change: core increment 40 ns"),
        "{p}"
    );
}

/// Run the core to `n` microcycles from its power on: the run to the halt
/// loop (642 microcycles), then the halt loop to the limit.
fn run_to<R: Regs>(core: &mut PlCore<R>, n: u64) {
    use rm::status::cause;
    loop {
        let mc = core.microcycles();
        if mc == n {
            return;
        }
        assert!(mc < n, "at microcycle {mc}, past {n}");
        let st = core.run((n - mc) as u32).unwrap();
        assert!(
            !st.waits() && !st.bad_write && matches!(st.cause, cause::HALT | cause::LIMIT),
            "{st:?}"
        );
    }
}

/// The counters of a time base (TIME, TIME_REM, MSEC, MSEC_REM), and its
/// increment as Q, R and D.
type Point = ((u64, u64, u64, u64), (u64, u64, u64));

/// The counters of the time base of `core`, and the increment.
fn read<R: Regs>(core: &mut PlCore<R>) -> Point {
    let t = core.time_base().unwrap();
    (
        (t.ns(), t.ns_rem(), t.msec(), t.msec_rem()),
        t.inc.ns_parts(),
    )
}

/// Two changes of the increment with runs between them, on `regs`: the
/// reads of the counters after 1001 microcycles at 40 ns, after the change
/// to 1000/3 ns, after 1000 more microcycles, after the change to 2000/7
/// ns, and after 1000 more microcycles; and the results of the two
/// changes.
fn two_changes<R: Regs>(regs: R) -> (Vec<Point>, Vec<Point>, R) {
    let mut core = PlCore::new(regs);
    let (mut reads, mut results) = (Vec::new(), Vec::new());
    run_to(&mut core, 1001);
    reads.push(read(&mut core));
    for (inc, n) in [("1000/3", 2001), ("2000/7", 3001)] {
        let inc = Increment::parse(inc).unwrap();
        let t = core.change_increment(inc).unwrap();
        results.push((
            (t.ns(), t.ns_rem(), t.msec(), t.msec_rem()),
            t.inc.ns_parts(),
        ));
        reads.push(read(&mut core));
        run_to(&mut core, n);
        reads.push(read(&mut core));
    }
    (reads, results, core.regs)
}

// Two changes, 1000/3 ns and then 2000/7 ns, with 1000 microcycles between
// them: TIME_REM is 1 of 3 at the second change, and the driver scales it
// to 2 of 7. A driver that does not write TIME_REM gives 0 there (the
// staged value), which no session with one change from D = 1 shows.
#[test]
fn two_changes_scale_a_time_remainder() {
    let i40 = (40, 0, 1);
    let i333 = (333, 1, 3);
    let i285 = (285, 5, 7);
    let want = vec![
        // 1001 × 40 ns; 1001 × 1640 / 10 000 counts = 164 + 1640 / 10 000.
        ((40_040, 0, 164, 1640), i40),
        // 1640 / 10 000 = 4920 / 30 000.
        ((40_040, 0, 164, 4920), i333),
        // 1000 × 1000/3 ns = 333 333 + 1/3 ns; 1000 × 41 000 / 30 000
        // counts = 1366 + 20 000 / 30 000, plus 4920 / 30 000.
        ((373_373, 1, 1530, 24_920), i333),
        // 1/3 = 2.33 / 7, 24 920 / 30 000 = 58 146.67 / 70 000.
        ((373_373, 2, 1530, 58_146), i285),
        // 1000 × 2000/7 ns = 285 714 + 2/7 ns, plus 2/7; 1000 × 82 000 /
        // 70 000 counts = 1171 + 30 000 / 70 000, plus 58 146 / 70 000.
        ((659_087, 4, 2702, 18_146), i285),
    ];
    let (got, results, fake) = two_changes(FakeKs10::new(FILLS[0]));
    assert_eq!(got, want);
    assert_eq!(results, [want[1], want[3]]);
    assert_eq!(fake.time_differ, 0);
    let mut core = PlCore::new(fake);
    let t = core.time_base().unwrap();
    assert_eq!(t.inc.msec_parts(), (1, 12_000, 70_000));
    // Without the write of TIME_REM, the store takes the staged 0.
    let (got, results, w) = two_changes(Drop::new(&[rm::TIME_REM]));
    assert_eq!(w.dropped, 2);
    assert_eq!(results, [want[1], want[3]]);
    assert_eq!(got[..3], want[..3]);
    assert_eq!(got[3], ((373_373, 0, 1530, 58_146), i285));
}

// A fault of each counter gives DIFFER: in pass `fast` at the compare of
// the state at the halt, and in a lockstep session at the next LIMIT stop.
#[test]
fn a_fault_of_each_counter_is_found() {
    for (target, name) in [
        (Target::Time, "TIME"),
        (Target::TimeRem, "TIME_REM"),
        (Target::Msec, "MSEC"),
        (Target::MsecRem, "MSEC_REM"),
    ] {
        let fault = Fault {
            target,
            at: AT,
            bit: 0,
            persistent: true,
        };
        let (o, out) =
            session(FakeKs10::with_fault(FILLS[0], fault), &one_case(Pass::Fast)).unwrap();
        let p = o.first_problem.unwrap_or_default();
        assert_eq!(o.differ, 1, "{name}: not found:\n{out}");
        assert!(
            p.contains("the time base at the stop (microcycle")
                && p.contains(&format!(": {name} model ")),
            "{name}: {p}"
        );
        let fault = Fault { at: 2000, ..fault };
        let (o, out, _) = lockstep(
            FakeKs10::with_fault(FILLS[0], fault),
            &[LOOP],
            Some("1000/3"),
        );
        let p = o.first_problem.unwrap_or_default();
        assert_eq!(o.differ, 1, "{name}: not found:\n{out}");
        assert!(
            p.contains("the time base at the LIMIT stop (microcycle ")
                && p.contains(&format!(": {name} model ")),
            "{name}: {p}"
        );
    }
}

// The sessions read TICK_MODE, the increments and the counters back after
// the power on (decision 68): a core with another value differs before the
// power-up.
#[test]
fn the_time_base_is_read_back_at_power_on() {
    for (off, value, text) in [
        (rm::TICK_MODE.offset, 0, "TICK_MODE 0, not DEVICE"),
        (
            rm::INC_Q.offset,
            41,
            "not A 0 B 1681 M 10000 of Q 41 R 0 D 1",
        ),
        (
            rm::INC_B.offset,
            1641,
            "A 0 B 1641 M 10000, not A 0 B 1640 M 10000",
        ),
        (rm::INC_RD.offset, 0, "denominator 0"),
        (rm::TIME_LO.offset, 7, "TIME 7 ns"),
    ] {
        let o = run_override(off, value).unwrap();
        let p = o.first_problem.unwrap_or_default();
        assert_eq!((o.differ, o.equal), (1, 0), "{off:#x}: {p}");
        assert!(
            p.starts_with("DIFFER the time base at power on: ") && p.contains(text),
            "{off:#x}: {p}"
        );
        let w = Override {
            inner: FakeKs10::new(FILLS[0]),
            off,
            value,
            writes: Vec::new(),
        };
        let (o, out, _) = lockstep(w, &[LOOP], None);
        assert_eq!((o.differ, o.equal), (1, 0), "{off:#x}: {out}");
        assert!(
            out.contains("DIFFER the time base at power on: ") && !out.contains("power-up"),
            "{out}"
        );
    }
}

// The fake has the write rules of the block (decisions 62 and 63), and
// counts in `time_differ` what the model cannot take.
#[test]
fn the_fake_has_the_time_base_of_the_block() {
    use rm::status::{BAD_WRITE, FRESH};
    let status = |f: &mut FakeKs10| f.read32(rm::STATUS.offset);
    let counters = |f: &mut FakeKs10| {
        let mut core = PlCore::new(std::mem::replace(f, FakeKs10::new(FILLS[0])));
        let c = core.counters().unwrap();
        *f = core.regs;
        c
    };
    // The values after the configuration.
    let mut f = FakeKs10::new(FILLS[0]);
    for (reg, v) in [
        (rm::TICK_MODE, 1),
        (rm::INC_Q, 40),
        (rm::INC_RD, 0x0001_0000),
        (rm::INC_A, 0),
        (rm::INC_B, 1640),
        (rm::INC_M, 10_000),
        (rm::MSEC, 0),
        (rm::TIME_HI, 0),
    ] {
        assert_eq!(f.read32(reg.offset), v, "{reg:?}");
    }
    // A staging write keeps FRESH and changes no counter; the store of
    // TIME_HI takes the staged values and clears FRESH.
    for (reg, v) in [
        (rm::MSEC, 0o7777),
        (rm::MSEC_REM, 9999),
        (rm::TIME_REM, 5),
        (rm::TIME_LO, 3),
    ] {
        f.write32(reg.offset, v);
    }
    assert_eq!(FRESH.get(status(&mut f)), 1);
    assert_eq!(counters(&mut f), Counters::default());
    f.write32(rm::TIME_HI.offset, 2);
    assert_eq!(FRESH.get(status(&mut f)), 0);
    assert_eq!(f.time_differ, 1, "TIME_REM 5 is not below D 1");
    f.write32(rm::TIME_REM.offset, 0);
    f.write32(rm::TIME_HI.offset, 2);
    assert_eq!(f.time_differ, 1);
    let c = Counters {
        time: 2 << 32 | 3,
        time_rem: 0,
        msec: 0o7777,
        msec_rem: 9999,
    };
    assert_eq!(counters(&mut f), c);
    // A second store after TIME_LO and TIME_HI alone takes the old staged
    // values of the other three.
    f.write32(rm::TIME_LO.offset, 9);
    f.write32(rm::TIME_HI.offset, 0);
    assert_eq!(counters(&mut f), Counters { time: 9, ..c });
    // In WALL an increment write is lost with BAD_WRITE; a run in WALL
    // or OFF counts.
    f.write32(rm::TICK_MODE.offset, 2);
    f.write32(rm::INC_Q.offset, 41);
    assert_eq!(f.read32(rm::INC_Q.offset), 40);
    assert_eq!(BAD_WRITE.get(status(&mut f)), 1);
    f.write32(rm::CTRL.offset, rm::ctrl::STEP.mask());
    assert_eq!(f.time_differ, 2, "a step in WALL");
    f.write32(rm::TICK_MODE.offset, 1);
    // An increment that is not that of Increment::new counts at the next
    // step; the fake keeps the old one.
    f.write32(rm::INC_B.offset, 1641);
    f.write32(rm::CTRL.offset, rm::ctrl::STEP.mask());
    assert_eq!(f.time_differ, 3, "B 1641 at 40 ns");
    f.write32(rm::INC_B.offset, 1640);
    // A change of D without the counters: the remainder 9999 of 10 000 is
    // below 30 000, so the step takes it; a change back to D 1 with a
    // remainder of 2 of 3 counts.
    let inc = Increment::parse("1000/3").unwrap();
    let mut core = PlCore::new(f);
    core.set_increment(&inc);
    core.regs.write32(rm::CTRL.offset, rm::ctrl::STEP.mask());
    assert_eq!(core.regs.time_differ, 3);
    let t = core.time_base().unwrap();
    assert_eq!(t.inc, inc);
    let mut t2 = t;
    t2.set(t.ns(), 2, t.msec(), t.msec_rem()).unwrap();
    core.set_counters(&t2);
    core.set_increment(&Increment::default());
    core.regs.write32(rm::CTRL.offset, rm::ctrl::STEP.mask());
    assert_eq!(core.regs.time_differ, 4, "TIME_REM 2 of 1");
    // In a wait each write of the time base is lost with BAD_WRITE and
    // changes no value, also no staging register: one register in each
    // session, at its first I/O stop, from BAD_WRITE 0. After the session
    // a store of TIME_HI shows the staging registers: still 0.
    let opts = Options {
        passes: vec![Pass::Fast],
        only: Some("ITS I/O instructions".into()),
        ..Options::default()
    };
    for reg in [rm::TICK_MODE]
        .into_iter()
        .chain(INC_REGS)
        .chain(COUNTER_REGS)
    {
        let mut core = PlCore::new(InWait {
            inner: FakeKs10::new(FILLS[0]),
            reg,
            seen: None,
        });
        let _ = session::run(&mut core, &opts, &mut Vec::new(), &mut Vec::new());
        let seen = core.regs.seen.expect("no I/O stop");
        assert_eq!(seen, (false, true, true), "{reg:?}");
        let mut f = core.regs.inner;
        // The session ends at the stop after the answer; answer each wait
        // to the end of that run, so that a store is accepted.
        for _ in 0..1000 {
            let st = status(&mut f);
            if rm::status::IO_WAIT.get(st) == 1 {
                f.write32(rm::IO_REPLY_HI.offset, 0);
            } else if rm::status::DEV_WAIT.get(st) == 1 {
                f.write32(rm::DEV_REPLY.offset, 0);
            } else {
                break;
            }
        }
        let st = status(&mut f);
        assert_eq!(
            rm::status::IO_WAIT.get(st) | rm::status::DEV_WAIT.get(st),
            0,
            "{reg:?}"
        );
        let before = counters(&mut f);
        f.write32(rm::TIME_HI.offset, before.time as u32 >> 31);
        let after = counters(&mut f);
        assert_eq!(
            after,
            Counters {
                time: u64::from(before.time as u32 >> 31) << 32,
                ..Counters::default()
            },
            "{reg:?}"
        );
    }
}

/// A register window that, at the first I/O stop, writes 1 to `reg` and
/// records BAD_WRITE before and after the write, and whether the values of
/// the time base registers stayed.
struct InWait {
    inner: FakeKs10,
    reg: plio::Reg,
    seen: Option<(bool, bool, bool)>,
}

impl InWait {
    fn values(&mut self) -> Vec<u32> {
        [rm::TICK_MODE]
            .into_iter()
            .chain(INC_REGS)
            .chain(COUNTER_REGS)
            .map(|r| self.inner.read32(r.offset))
            .collect()
    }
    fn bad_write(&mut self) -> bool {
        rm::status::BAD_WRITE.get(self.inner.read32(rm::STATUS.offset)) == 1
    }
}

impl Regs for InWait {
    fn read32(&mut self, off: usize) -> u32 {
        self.inner.read32(off)
    }
    fn write32(&mut self, off: usize, value: u32) {
        if off == rm::IO_REPLY_HI.offset && self.seen.is_none() {
            let (b0, v0) = (self.bad_write(), self.values());
            self.inner.write32(self.reg.offset, 1);
            let (b1, v1) = (self.bad_write(), self.values());
            self.seen = Some((b0, b1, v0 == v1));
        }
        self.inner.write32(off, value)
    }
}
