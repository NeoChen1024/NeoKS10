//! ks10-pl: the check of the first core in the PL against the
//! microcode-level model (docs/pl-core.md, steps R1c to R2f). On the board
//! it runs as root, with a bitstream of fpga/ks10 in the PL; with `--sim
//! TB` it drives the Verilator model of the same design
//! (tb/ks10/tb_ks10_sys.cpp) instead.
//!
//!   ks10-pl info [--build HEX] [--sim TB]
//!   ks10-pl rom [--sim TB]
//!   ks10-pl cases [--passes step,fast] [--quick] [--case TEXT] [--first N] [--count N]
//!                 [--load-cram] [--mem-wait W] [--no-programs] [--not-run-case]
//!                 [--build HEX] [--sim TB]
//!   ks10-pl lockstep IMAGE... [--load-cram FILE] [--period N] [--switches LH,RH]
//!                 [--ucycle-ns X] [--build HEX] [--sim TB]
//!   ks10-pl dry-run [CASES OPTIONS] [--fill 0|a5a5a5a5a5]
//!   ks10-pl dry-run lockstep IMAGE... [LOCKSTEP OPTIONS]
//!
//! `cases` runs the program cases of `cases::programs` and
//! `cases::device_programs` after the cases of each pass, each after a
//! master reset (CTRL.MASTER_RESET); --no-programs leaves them out, and so
//! does --count. The doorbell case runs after a master reset at the end of
//! the cases.
//!
//! --not-run-case runs the case of `cases::not_run_cases` after the other
//! cases: it must end the session as NOT RUN (the check that NOT RUN
//! fails).
//!
//! `lockstep` runs DEC diagnostics in sequence from one power on
//! (decision 56): each IMAGE is the text of
//! `ks10-core-uop/examples/diag_image.rs`. --load-cram loads the control
//! RAM file FILE (the form of `examples/cram_mem.rs`) through the port
//! before the power-up, and the model gets the same words. --period gives
//! RUN_LIMIT of the runs between the stops (1000). --switches gives the
//! switches of SUBSM in octal, in place of those of the images.
//! --ucycle-ns gives the increment of the time base in ns, a whole number
//! (`250`) or a fraction (`1000/3`): after the power-up, the core and the
//! model change to it (docs/pl-core.md, decisions 64 and 68).
//!
//! `info` also prints TICK_MODE, the increment and the counters of the
//! time base.
//!
//! --build gives the expected value of the register BUILD in hexadecimal:
//! the first 8 digits of the commit of the bitstream, or 5eed0001 for the
//! Verilator model. `info` then fails, and `cases` and `lockstep` refuse to
//! start, if the core has another value. They write BUILD and the times to
//! standard error, so that their standard output is the same on the board
//! and on the Verilator model.
//!
//! `cases` and `lockstep` need a core at its power on: load the bitstream
//! again before each session. The exit status is 0 only if each case or
//! image passes and none is NOT RUN.

use std::io::{self, Write};
use std::process::ExitCode;

use ks10_core_uop::cases::FILLS;
use ks10_machine::time::Increment;
use ks10_pl::core::{PlCore, time_text};
use ks10_pl::diag::{self, PERIOD, parse_cram, parse_image};
use ks10_pl::fake::FakeKs10;
use ks10_pl::regs::cause_name;
use ks10_pl::session::{self, Options, Pass};
use plio::Regs;
use plio::board::{RegWindow, check_pl_ready};
use plio::regmap::ks10 as rm;
use plio::sim::PipeRegs;

const USAGE: &str = "usage:
  ks10-pl info [--build HEX] [--sim TB]
  ks10-pl rom [--sim TB]
  ks10-pl cases [--passes step,fast] [--quick] [--case TEXT] [--first N] [--count N]
                [--load-cram] [--mem-wait W] [--no-programs] [--not-run-case]
                [--build HEX] [--sim TB]
  ks10-pl lockstep IMAGE... [--load-cram FILE] [--period N] [--switches LH,RH]
                [--ucycle-ns X] [--build HEX] [--sim TB]
  ks10-pl dry-run [CASES OPTIONS] [--fill 0|a5a5a5a5a5]
  ks10-pl dry-run lockstep IMAGE... [LOCKSTEP OPTIONS]";

struct Args {
    command: String,
    sim: Option<String>,
    fill: u64,
    opts: Options,
    lock: diag::Options,
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut it = argv.iter().peekable();
    let mut command = it.next().ok_or("no command")?.clone();
    if command == "dry-run" && it.peek().is_some_and(|a| *a == "lockstep") {
        it.next();
        command = "dry-run lockstep".into();
    }
    let lockstep = command.ends_with("lockstep");
    let mut a = Args {
        command,
        sim: None,
        fill: 0,
        opts: Options::default(),
        lock: diag::Options {
            images: Vec::new(),
            cram: None,
            period: PERIOD,
            switches: None,
            build: None,
            ucycle_ns: None,
        },
    };
    let num = |s: Option<&String>| -> Result<u64, String> {
        let s = s.ok_or("a number is missing")?;
        match s.strip_prefix("0x") {
            Some(h) => u64::from_str_radix(h, 16),
            None => s.parse(),
        }
        .map_err(|_| format!("not a number: {s}"))
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--sim" => a.sim = Some(it.next().ok_or("--sim needs a path")?.clone()),
            "--build" => {
                let b = it.next().ok_or("--build needs a value")?;
                let b = u32::from_str_radix(b, 16).map_err(|_| format!("not a BUILD: {b}"))?;
                a.opts.build = Some(b);
                a.lock.build = Some(b);
            }
            "--fill" => {
                let f = it.next().ok_or("--fill needs a value")?;
                a.fill = u64::from_str_radix(f, 16).map_err(|_| format!("not a fill: {f}"))?;
            }
            "--load-cram" if lockstep => {
                let f = it.next().ok_or("--load-cram needs a file")?;
                let words = parse_cram(&read(f)?).map_err(|e| format!("{f}: {e}"))?;
                let name = std::path::Path::new(f)
                    .file_stem()
                    .map_or(f.clone(), |s| s.to_string_lossy().into_owned());
                a.lock.cram = Some((name, words));
            }
            "--period" if lockstep => {
                let n = num(it.next())?;
                if n == 0 || n > u64::from(u32::MAX) {
                    return Err("--period is 1 to 2^32 - 1".into());
                }
                a.lock.period = n as u32;
            }
            "--switches" if lockstep => {
                let v = it.next().ok_or("--switches needs LH,RH")?;
                let (l, r) = v.split_once(',').ok_or("--switches needs LH,RH")?;
                for h in [l, r] {
                    if h.is_empty() || u64::from_str_radix(h, 8).is_err() {
                        return Err(format!("--switches: not octal: {h}"));
                    }
                }
                a.lock.switches = Some((l.to_string(), r.to_string()));
            }
            "--ucycle-ns" if lockstep => {
                let v = it.next().ok_or("--ucycle-ns needs a value")?;
                a.lock.ucycle_ns =
                    Some(Increment::parse(v).map_err(|e| format!("--ucycle-ns: {e}"))?);
            }
            f if lockstep && !f.starts_with("--") => {
                let im = parse_image(&read(f)?).map_err(|e| format!("{f}: {e}"))?;
                a.lock.images.push(im);
            }
            "--passes" => {
                let v = it.next().ok_or("--passes needs a list")?;
                a.opts.passes = v
                    .split(',')
                    .map(|p| match p {
                        "step" => Ok(Pass::Step),
                        "fast" => Ok(Pass::Fast),
                        _ => Err(format!("unknown pass {p}")),
                    })
                    .collect::<Result<_, _>>()?;
            }
            "--quick" => a.opts.quick = true,
            "--case" => a.opts.only = Some(it.next().ok_or("--case needs a text")?.clone()),
            "--first" => a.opts.first = num(it.next())? as usize,
            "--count" => a.opts.count = Some(num(it.next())? as usize),
            "--load-cram" => a.opts.load_cram = true,
            "--no-programs" => a.opts.programs = false,
            "--not-run-case" => a.opts.not_run_case = true,
            "--mem-wait" => {
                let w = num(it.next())?;
                if w > 15 {
                    return Err("--mem-wait is 0 to 15".into());
                }
                a.opts.mem_wait = w as u32;
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    if lockstep && a.lock.images.is_empty() {
        return Err("lockstep needs an IMAGE".into());
    }
    Ok(a)
}

fn info<R: Regs>(
    core: &mut PlCore<R>,
    build: Option<u32>,
    out: &mut dyn Write,
) -> Result<bool, String> {
    let i = core.info()?;
    let st = core.status();
    let (mc, ins) = core.counts();
    let _ = writeln!(
        out,
        "ID {:08x} VERSION {} BUILD {:08x} CAPS {:08x} (CYCLE_CLOCKS {}) FILL {:o} MEM_WORDS {:o}",
        i.id,
        i.version,
        i.build,
        i.caps,
        i.cycle_clocks(),
        i.fill,
        i.mem_words
    );
    let _ = writeln!(
        out,
        "STATUS: RUNNING {} FRESH {} HALT_LOOP {} IO_WAIT {} DEV_WAIT {} CAUSE {} ({}); MICROCYCLES {mc} INSTRUCTIONS {ins} SIGNATURE {:08x}",
        u8::from(st.running),
        u8::from(st.fresh),
        u8::from(st.halt_loop),
        u8::from(st.io_wait),
        u8::from(st.dev_wait),
        st.cause,
        cause_name(st.cause),
        core.signature()
    );
    let mode = core.tick_mode();
    let name = match mode {
        rm::tick_mode::mode::DEVICE => "DEVICE",
        rm::tick_mode::mode::WALL => "WALL",
        _ => "OFF",
    };
    let time = match core.time_base() {
        Ok(t) => time_text(&t),
        Err(e) => e,
    };
    let _ = writeln!(out, "TIME BASE: TICK_MODE {mode} ({name}); {time}");
    if let Some(b) = build
        && b != i.build
    {
        let _ = writeln!(out, "BUILD {:08x} differs from --build {b:08x}", i.build);
        return Ok(false);
    }
    Ok(true)
}

fn command<R: Regs>(a: &Args, core: &mut PlCore<R>) -> Result<bool, String> {
    let mut out = io::stdout().lock();
    let mut err = io::stderr();
    let ok = match a.command.as_str() {
        "info" => info(core, a.opts.build, &mut out)?,
        "rom" => {
            core.info()?;
            session::check_rom(core, &mut out)?
        }
        "cases" | "dry-run" => session::run(core, &a.opts, &mut out, &mut err)?.passed(),
        "lockstep" | "dry-run lockstep" => diag::run(core, &a.lock, &mut out, &mut err)?.passed(),
        _ => return Err(format!("unknown command {}", a.command)),
    };
    if let Some(f) = core.regs.fault() {
        return Err(f);
    }
    Ok(ok)
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ks10-pl: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let r = if a.command.starts_with("dry-run") {
        match FILLS.into_iter().find(|f| f.get() == a.fill) {
            Some(fill) => command(&a, &mut PlCore::new(FakeKs10::new(fill))),
            None => Err(format!("--fill {:x} is not a fill of the tests", a.fill)),
        }
    } else if let Some(tb) = &a.sim {
        match PipeRegs::spawn(tb, &["--serve"]) {
            Ok(p) => command(&a, &mut PlCore::new(p)),
            Err(e) => Err(format!("{tb}: {e}")),
        }
    } else {
        check_pl_ready()
            .and_then(|()| RegWindow::open("pl", rm::WINDOW_BYTES))
            .map_err(|e| e.to_string())
            .and_then(|w| command(&a, &mut PlCore::new(w)))
    };
    match r {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("ks10-pl: {e}");
            ExitCode::from(1)
        }
    }
}
