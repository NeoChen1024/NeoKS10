//! The DEC KS10 diagnostics on the microcode-level model: recorded data
//! of the machine (AGENTS.md, "Sources of truth", rank 2). The programs,
//! the run file and the pass criteria are those of
//! `emu/ks10-core-soft/tests/diag.rs` (SMCPU.CMD, `ks10_machine::diag`;
//! docs/verification.md, "Diagnostics"):
//!
//! - DSKAA to DSKAH run alone and pass if they do not halt and their pass
//!   count (location 30047, PASCNT) reaches the iterations.
//! - The others run under SUBSM and pass if they do not halt, print "END
//!   PASS n." and print no error message.
//!
//! The model starts a program with the console command ST 30000. A halt
//! is the halt loop of the microcode. A program that reaches a function
//! that the model does not have is PENDING: the test prints it and does
//! not count it as a pass or a failure. A halt, an error message or a
//! wrong pass count fails the test. The test needs `KS10_DIAG_DIR` (the
//! .SAV files, `make diag`).
//!
//! The same programs also run on DEC microcode in the control RAM
//! (docs/microcode-model.md, "DEC microcode"): V117 from the RAM file of
//! the diagnostic tape, and V130 from its listing (`KS10_UCODE_V130`).
//! With the DEC microcode, SUBSM gets the left half switches 0: paging
//! and traps are on, as on a DEC system, and DSKCG, DSKEA and DSKEC run
//! to the end of a pass.

mod common;

use std::path::{Path, PathBuf};

use common::{FILLS, label, machine, symbol};
use ks10_core_uop::alu;
use ks10_core_uop::cram::{self, Microword};
use ks10_core_uop::machine::Machine;
use ks10_machine::boot::Processor;
use ks10_machine::console::Script;
use ks10_machine::diag::{DSKCG_END_PC, DSKCG_FIXTURE, DSKCG_LH, How, dir, how, load, run_file};
use ks10_machine::time::{DEFAULT_UCYCLE_NS, Increment};

// DSKEB tells cache hits from misses by time: RDTIME before and after a
// page of JFCLs (DSKEBM.MAC, PHYCHK, CACCHK). The processor has no cache
// of the KS10 (archive/ucode-core/docs/pl-core.md, decision 29).
const DSKEB: &str = "cache hits by time, and the processor has no cache (decision 29)";

/// The most microcycles without an instruction: no instruction of the
/// diagnostics takes so long, and the halt loop counts none.
const STALL_CYCLES: u64 = 10_000_000;

/// Why a run ended.
#[derive(Debug, PartialEq)]
enum End {
    /// The condition of the caller.
    Done,
    Limit,
    Halt {
        code: u64,
        pc: u64,
    },
    Stop(String),
}

/// Step the model until `done` is true, it halts, it stops, or `limit`
/// instructions. The console script runs between instructions.
fn run(
    m: &mut Machine,
    haltlp: Option<u16>,
    limit: u64,
    script: &mut Script,
    mut done: impl FnMut(&Machine) -> bool,
) -> End {
    let mut last = (u64::MAX, m.cycles);
    loop {
        if m.instructions != last.0 {
            last = (m.instructions, m.cycles);
            if done(m) {
                return End::Done;
            }
            if m.instructions >= limit {
                return End::Limit;
            }
            script.tick(m.instructions, &mut m.cty);
        } else if m.csl.halt_loop && haltlp.map_or(!m.csl.cont, |h| m.upc == h) {
            return End::Halt {
                code: m.memory[0].get(),
                pc: m.memory[1].get() & 0o777777,
            };
        } else if m.cycles - last.1 > STALL_CYCLES {
            return End::Stop(format!("no instruction at {:04o}", m.upc));
        }
        if let Err(e) = m.step() {
            return End::Stop(e.to_string());
        }
    }
}

/// The microcode in the control RAM.
#[derive(Clone, Copy)]
enum Ucode<'a> {
    /// The ITS microcode of `ucode`.
    Its,
    /// A DEC microcode.
    Dec(&'a [Microword]),
}

/// A model with `ucycle_ns` ns for each microcycle, after the power-up
/// sequence and the master reset, with the programs loaded and started at
/// 30000.
fn started(u: Ucode, ucycle_ns: u64, d: &Path, programs: &[&str]) -> Machine {
    let mut m = match u {
        Ucode::Its => machine(FILLS[0]),
        Ucode::Dec(c) => Machine::with_microcode(c.to_vec(), FILLS[0]),
    };
    m.set_ucycle_ns(Increment::ns(ucycle_ns).expect("ucycle_ns"));
    m.master_reset();
    for p in programs {
        load(&mut m, d, p);
    }
    m.start_at(0o30000);
    m
}

fn one(
    u: Ucode,
    ucycle_ns: u64,
    d: &Path,
    name: &str,
    how: &How,
    rh: &str,
    iterations: u64,
) -> Result<String, String> {
    // The halt loop of the ITS microcode. With another microcode: HALT
    // LOOP, which the microcode sets in its halt loop, after it cleared
    // CONTINUE: just after CO, HALT LOOP is still set.
    let haltlp = match u {
        Ucode::Its => Some(label("HALTLP")),
        Ucode::Dec(_) => None,
    };
    let lower = name.to_lowercase();
    match how {
        How::Skip(why) => Ok(format!("{name}: not run, it tests {why}")),
        How::Alone => {
            let mut m = started(u, ucycle_ns, d, &[&lower]);
            let pascnt = |m: &Machine| m.memory[0o30047];
            let end = run(&mut m, haltlp, 200_000_000, &mut Script::default(), |m| {
                pascnt(m).get() >= iterations && !pascnt(m).bit(0)
            });
            match end {
                End::Done => Ok(format!(
                    "{name}: PASCNT {:o} after {} instructions",
                    pascnt(&m).get(),
                    m.instructions
                )),
                e => Err(format!("{name}: {e:?}, PASCNT {:o}", pascnt(&m).get())),
            }
        }
        How::Dskcg => {
            // The fixture and the end of `ks10_machine::diag` (DSKCG_LH,
            // DSKCG_FIXTURE, DSKCG_END_PC): the ITS form of the UBR of
            // SUBSM, and the run ends at the first PAGSET, after tests 1 to
            // 8.
            let mut m = started(u, ucycle_ns, d, &["subsm", &lower]);
            let (a, w) = DSKCG_FIXTURE;
            m.memory.set(a, pdp10::W36::wrap(w));
            let pc = symbol("A", "PC");
            let mut script = subsm_script(DSKCG_LH, rh);
            let end = run(&mut m, haltlp, 50_000_000, &mut script, |m| {
                alu::word(m.alu.reg[pc]).get() & 0o777777 == DSKCG_END_PC
            });
            let out = String::from_utf8_lossy(&m.cty.output).replace('\r', "");
            if end != End::Done {
                return Err(format!("{name}: {end:?}, not at test 9\n{out}"));
            }
            if has_error(&out) {
                return Err(format!("{name}: an error message\n{out}"));
            }
            Ok(format!(
                "{name}: tests 1 to 8 without an error, {} instructions",
                m.instructions
            ))
        }
        How::Subsm(lh) => {
            let want = format!("END PASS {iterations}.");
            let mut m = started(u, ucycle_ns, d, &["subsm", &lower]);
            let mut script = subsm_script(lh, rh);
            // The text comes one character at a time: look at the end.
            let end = run(&mut m, haltlp, 1_000_000_000, &mut script, |m| {
                let o = &m.cty.output;
                o[o.len().saturating_sub(2 * want.len())..]
                    .windows(want.len())
                    .any(|w| w == want.as_bytes())
            });
            let out = String::from_utf8_lossy(&m.cty.output).replace('\r', "");
            if end != End::Done {
                return Err(format!("{name}: {end:?}\n{out}"));
            }
            if has_error(&out) {
                return Err(format!("{name}: an error message\n{out}"));
            }
            Ok(format!(
                "{name}: \"{want}\" after {} instructions",
                m.instructions
            ))
        }
    }
}

/// An error message in the CTY output. The help text of DSKDA has the
/// word too: "^E PRINT ERROR PC AND TOTAL ERRORS" (DSKDAM.MAC).
fn has_error(out: &str) -> bool {
    out.replace("PRINT ERROR PC AND TOTAL ERRORS", "")
        .contains("ERROR")
}

/// The answers to the questions of SUBSM.
fn subsm_script(lh: &str, rh: &str) -> Script {
    let mut script = Script::default();
    script.answer("TTY SWITCH CONTROL", "Y\r");
    script.answer("LH SWITCHES", &format!("{lh}\r"));
    script.answer("RH SWITCHES", &format!("{rh}\r"));
    script
}

/// A stop of the model at a function that it does not have.
fn pending(name: &str, r: &Result<String, String>) -> Option<String> {
    let e = r.as_ref().err()?;
    e.contains("not modelled")
        .then(|| format!("{name}: PENDING, {}", e.lines().next().unwrap_or("")))
}

#[test]
fn smcpu_run_file() {
    let Some(d) = dir() else {
        println!("SKIPPED: diagnostics: KS10_DIAG_DIR is not set");
        return;
    };
    let jobs: Vec<(String, How, String, u64)> = run_file(&d)
        .into_iter()
        .map(|(n, rh, i)| {
            let h = how(&n, DSKEB)
                .unwrap_or_else(|| panic!("{n}: a program of SMCPU.CMD without a decision"));
            (n, h, rh, i)
        })
        .collect();
    run_jobs(Ucode::Its, &d, &jobs);
}

/// Run the jobs, each in its own thread, print the results, and fail if
/// a program failed.
fn run_jobs(u: Ucode, d: &Path, jobs: &[(String, How, String, u64)]) {
    run_jobs_at(u, DEFAULT_UCYCLE_NS, d, jobs);
}

/// [`run_jobs`] with `ucycle_ns` ns for each microcycle.
fn run_jobs_at(u: Ucode, ucycle_ns: u64, d: &Path, jobs: &[(String, How, String, u64)]) {
    let results: Vec<Result<String, String>> = std::thread::scope(|s| {
        let hs: Vec<_> = jobs
            .iter()
            .map(|(n, h, rh, i)| s.spawn(move || one(u, ucycle_ns, d, n, h, rh, *i)))
            .collect();
        hs.into_iter()
            .map(|h| h.join().expect("a thread"))
            .collect()
    });
    let mut failed = Vec::new();
    for ((n, ..), r) in jobs.iter().zip(results) {
        if let Some(p) = pending(n, &r) {
            println!("{p}");
            continue;
        }
        match r {
            Ok(t) => println!("{t}"),
            Err(e) => {
                println!("FAILED {e}");
                failed.push(e);
            }
        }
    }
    assert!(failed.is_empty(), "{} programs failed", failed.len());
}

/// How a program of SMCPU.CMD runs on a DEC microcode: the first eight
/// alone, the others under SUBSM with the left half switches 0 (paging
/// and traps on). DSKEB tells cache hits from misses by time, as on the
/// ITS microcode.
fn how_dec(name: &str) -> Option<How> {
    Some(match ks10_machine::diag::how(name, DSKEB)? {
        How::Alone => How::Alone,
        How::Skip(why) if name == "DSKEB" => How::Skip(why),
        _ => How::Subsm("000000"),
    })
}

/// SMCPU.CMD on a DEC microcode.
fn smcpu_dec(what: &str, cram: Result<Vec<Microword>, String>) {
    let Some(d) = dir() else {
        println!("SKIPPED: diagnostics on {what}: KS10_DIAG_DIR is not set");
        return;
    };
    let cram = match cram {
        Ok(c) => c,
        Err(e) => {
            println!("SKIPPED: diagnostics on {what}: {e}");
            return;
        }
    };
    let jobs: Vec<(String, How, String, u64)> = run_file(&d)
        .into_iter()
        .map(|(n, rh, i)| {
            let h = how_dec(&n)
                .unwrap_or_else(|| panic!("{n}: a program of SMCPU.CMD without a decision"));
            (n, h, rh, i)
        })
        .collect();
    println!("{what}:");
    run_jobs(Ucode::Dec(&cram), &d, &jobs);
}

/// A DEC microcode from `file` (a RAM file or a listing,
/// `cram::cram_from_file`; a RAM file must have good parity bits). If
/// `uld` exists, the MICRO load file of the same assembly, its words must
/// be the same: two files of one assembly, written by different programs.
fn dec_cram(file: &Path, uld: &Path) -> Result<Vec<Microword>, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (c, form) = cram::cram_from_file(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    match std::fs::read(uld) {
        Ok(b) => {
            let u = cram::cram_from_uld(&String::from_utf8_lossy(&b))
                .unwrap_or_else(|e| panic!("{}: {e}", uld.display()));
            let differ: Vec<usize> = (0..c.len()).filter(|&a| c[a] != u[a]).collect();
            assert!(
                differ.is_empty(),
                "{} ({form}) and {}: words {} differ",
                file.display(),
                uld.display(),
                differ
                    .iter()
                    .map(|a| format!("{a:04o}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            println!("{} ({form}) agrees with {}", file.display(), uld.display());
        }
        Err(_) => println!("{} ({form}); no {}", file.display(), uld.display()),
    }
    Ok(c)
}

/// A file that an environment variable names, and a file next to it.
fn env_file(var: &str, next: &str) -> Result<(PathBuf, PathBuf), String> {
    let p = PathBuf::from(std::env::var_os(var).ok_or_else(|| format!("{var} is not set"))?);
    let n = p.with_file_name(next);
    Ok((p, n))
}

/// The DEC microcode V117: KS10.RAM of the diagnostic tape, checked with
/// KS10.ULD of the same tape.
#[test]
fn smcpu_dec_v117() {
    let cram = dir()
        .ok_or_else(|| "KS10_DIAG_DIR is not set".to_string())
        .and_then(|d| {
            dec_cram(
                &d.join("diagnostics..ks10.ram"),
                &d.join("diagnostics..ks10.uld"),
            )
        });
    smcpu_dec("DEC microcode V117", cram);
}

/// The DEC microcode V123: KS10.RAM of the microcode tape BB-M917A-BK,
/// which `KS10_UCODE_V123` names (`make diag` extracts it), checked with
/// KS10.ULD next to it.
#[test]
fn smcpu_dec_v123() {
    let cram = env_file("KS10_UCODE_V123", "ks10.uld").and_then(|(p, u)| dec_cram(&p, &u));
    smcpu_dec("DEC microcode V123", cram);
}

/// The DEC microcode V130 from its listing KS10.MCR, which
/// `KS10_UCODE_V130` names (KS10FPGA, `microcode/V130/ks10.mcr`), checked
/// with KS10.ULD next to it. The RAM file next to it lost bit 35 of each
/// word (docs/discrepancies.md).
#[test]
fn smcpu_dec_v130() {
    let cram = env_file("KS10_UCODE_V130", "ks10.uld").and_then(|(p, u)| dec_cram(&p, &u));
    smcpu_dec("DEC microcode V130", cram);
}

/// The check of a control RAM before the PS loads it (`cram::warnings`,
/// archive/ucode-core/docs/pl-core.md, decision 40) gives no warning for the DEC microcodes
/// V117, V123 and V130: each class is a word that no supported microcode
/// has. A microcode whose file is missing is SKIPPED.
#[test]
fn dec_microcodes_give_no_warning() {
    let v117 = dir()
        .ok_or_else(|| "KS10_DIAG_DIR is not set".to_string())
        .map(|d| {
            (
                d.join("diagnostics..ks10.ram"),
                d.join("diagnostics..ks10.uld"),
            )
        });
    let files = [
        ("V117", v117),
        ("V123", env_file("KS10_UCODE_V123", "ks10.uld")),
        ("V130", env_file("KS10_UCODE_V130", "ks10.uld")),
    ];
    for (what, f) in files {
        let cram = match f.and_then(|(p, u)| dec_cram(&p, &u)) {
            Ok(c) => c,
            Err(e) => {
                println!("SKIPPED: warnings of {what}: {e}");
                continue;
            }
        };
        let w = cram::warnings(&cram);
        println!("{what}: {} warnings", w.len());
        assert_eq!(w, [], "{what}");
    }
}

/// DSKDA, the processor and memory reliability test, on the DEC
/// microcode V117: under SUBSM, to the end of the first pass (DSKDA.TXT
/// of the KLAD sources, 3.2 and 3.3). It is not in SMCPU.CMD. The right
/// half switches are INHBLT (010000, DSKDAT.MAC): the BLT test waits for
/// a tick of the 1 ms clock, then expects the next tick in a BLT of 2001
/// (octal) words (DSKDAM.MAC, BLTTST). At the default ucycle_ns of 40 ns
/// the BLT is shorter than a tick (docs/time.md, "DSKDA").
#[test]
fn dskda_dec_v117() {
    let cram = dir()
        .ok_or_else(|| "KS10_DIAG_DIR is not set".to_string())
        .and_then(|d| {
            dec_cram(
                &d.join("diagnostics..ks10.ram"),
                &d.join("diagnostics..ks10.uld"),
            )
        });
    let (Some(d), Ok(cram)) = (dir(), cram) else {
        println!("SKIPPED: DSKDA: KS10_DIAG_DIR is not set");
        return;
    };
    let jobs = [(
        "DSKDA".to_string(),
        How::Subsm("000000"),
        "010000".to_string(),
        1,
    )];
    run_jobs(Ucode::Dec(&cram), &d, &jobs);
}

/// DSMMB (BLT and floating 1-0 memory exerciser) and DSMMC (fast AC
/// diagnostic) of the diagnostic tape, on the DEC microcode V117: under
/// SUBSM with all switches 0, to the end of the first pass. The tape has
/// no documents of these programs; they ask no question with these
/// switches **[measured]** (2026-11-29).
#[test]
fn dsmmb_dsmmc_dec_v117() {
    let cram = dir()
        .ok_or_else(|| "KS10_DIAG_DIR is not set".to_string())
        .and_then(|d| {
            dec_cram(
                &d.join("diagnostics..ks10.ram"),
                &d.join("diagnostics..ks10.uld"),
            )
        });
    let (Some(d), Ok(cram)) = (dir(), cram) else {
        println!("SKIPPED: DSMMB, DSMMC: KS10_DIAG_DIR is not set");
        return;
    };
    let jobs =
        ["DSMMB", "DSMMC"].map(|n| (n.to_string(), How::Subsm("000000"), "0".to_string(), 1));
    run_jobs(Ucode::Dec(&cram), &d, &jobs);
}

/// V117 from the diagnostic tape, or `None` (SKIPPED) without
/// `KS10_DIAG_DIR`.
fn v117() -> Option<(PathBuf, Vec<Microword>)> {
    let d = dir()?;
    let cram = dec_cram(
        &d.join("diagnostics..ks10.ram"),
        &d.join("diagnostics..ks10.uld"),
    )
    .ok()?;
    Some((d, cram))
}

/// DSKDA as [`dskda_dec_v117`], with all switches 0: the BLT test runs
/// (DSKDAM.MAC, BLTTST). At 250 ns for each microcycle, the BLT of 2001
/// (octal) words takes longer than a tick, and the tick comes inside it:
/// the 1 ms tick does not wait for an instruction boundary (docs/time.md,
/// "DSKDA"). The regression test of the time base in microcycles: the
/// model with the time base in instructions fails it with "INTERRUPT DID
/// NOT OCCUR DURING BLT". A model that holds the tick until the NICOND
/// word passes it; the unit tests of `Machine` test the tick inside an
/// instruction.
#[test]
fn dskda_all_switches_0_at_250_ns() {
    let Some((d, cram)) = v117() else {
        println!("SKIPPED: DSKDA at 250 ns: KS10_DIAG_DIR is not set");
        return;
    };
    let jobs = [(
        "DSKDA".to_string(),
        How::Subsm("000000"),
        "0".to_string(),
        1,
    )];
    run_jobs_at(Ucode::Dec(&cram), 250, &d, &jobs);
}

/// The limit of ucycle_ns for DSKDA with all switches 0 (docs/time.md,
/// "DSKDA"): each value in its own thread; the result of each is printed,
/// and none fails the test. Run it with `--ignored`.
#[test]
#[ignore]
fn dskda_limit_of_ucycle_ns() {
    let Some((d, cram)) = v117() else {
        println!("SKIPPED: DSKDA limit: KS10_DIAG_DIR is not set");
        return;
    };
    let values: Vec<u64> = std::env::var("KS10_DSKDA_UCYCLE_NS")
        .ok()
        .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![150, 155, 159, 160, 162, 165, 170, 250]);
    let results: Vec<(u64, Result<String, String>)> = std::thread::scope(|s| {
        let hs: Vec<_> = values
            .iter()
            .map(|&ns| {
                let (d, cram) = (&d, &cram);
                s.spawn(move || {
                    let r = one(
                        Ucode::Dec(cram),
                        ns,
                        d,
                        "DSKDA",
                        &How::Subsm("000000"),
                        "0",
                        1,
                    );
                    (ns, r)
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().expect("a thread"))
            .collect()
    });
    for (ns, r) in results {
        match r {
            Ok(t) => println!("{ns} ns: PASS {t}"),
            Err(e) => println!(
                "{ns} ns: FAIL {}",
                e.lines()
                    .filter(|l| l.contains("ERROR") || l.contains("DID NOT"))
                    .collect::<Vec<_>>()
                    .join(" / ")
            ),
        }
    }
}

/// DSKEC on the DEC microcodes reaches the path of the 1 ms tick in a page
/// fail at the default ucycle_ns of 40 ns (docs/time.md, "DSKDA"): the
/// refill of an indirect pointer tests the tick (`PTRIND`, `SKIP/-1 MS`)
/// and goes to `PFTICK` (`SPEC/CLRCLK`, `CALL [TOCK]`) **[microcode]**
/// (KS10.MCR of V117 and V130, PAGEF, `PTRIND`, `PFTICK`). The test counts
/// the microcycles at `PFTICK`: the target of the skip of `PTRIND` (1133),
/// 2574 in V117 and 2600 in V130 (the listings). A microcode whose file
/// is missing is SKIPPED.
#[test]
fn dskec_takes_the_tick_in_a_page_fail() {
    let Some(d) = dir() else {
        println!("SKIPPED: DSKEC and PFTICK: KS10_DIAG_DIR is not set");
        return;
    };
    let rh = run_file(&d)
        .into_iter()
        .find(|(n, ..)| n == "DSKEC")
        .map(|(_, rh, _)| rh)
        .expect("DSKEC in SMCPU.CMD");
    let files = [
        (
            "V117",
            Ok((
                d.join("diagnostics..ks10.ram"),
                d.join("diagnostics..ks10.uld"),
            )),
            Some(0o2574),
        ),
        ("V123", env_file("KS10_UCODE_V123", "ks10.uld"), None),
        (
            "V130",
            env_file("KS10_UCODE_V130", "ks10.uld"),
            Some(0o2600),
        ),
    ];
    for (what, f, listed) in files {
        let cram = match f.and_then(|(p, u)| dec_cram(&p, &u)) {
            Ok(c) => c,
            Err(e) => {
                println!("SKIPPED: DSKEC on {what}: {e}");
                continue;
            }
        };
        let j = |a: usize| cram[a].get(ks10_core_uop::fields::u::J) as usize;
        let pftick = j(j(0o1133) & !1);
        if let Some(l) = listed {
            assert_eq!(pftick, l, "{what}: PFTICK");
        }
        let want = "END PASS 1.";
        let mut m = started(
            Ucode::Dec(&cram),
            DEFAULT_UCYCLE_NS,
            &d,
            &["subsm", "dskec"],
        );
        let mut script = subsm_script("000000", &rh);
        let mut at_pftick = 0u64;
        let mut last = u64::MAX;
        while m.instructions < 50_000_000 {
            if m.instructions != last {
                last = m.instructions;
                script.tick(m.instructions, &mut m.cty);
                let o = &m.cty.output;
                if o[o.len().saturating_sub(2 * want.len())..]
                    .windows(want.len())
                    .any(|w| w == want.as_bytes())
                {
                    break;
                }
            }
            at_pftick += u64::from(usize::from(m.upc) == pftick);
            m.step().expect("a step");
        }
        let out = String::from_utf8_lossy(&m.cty.output).replace('\r', "");
        assert!(
            out.contains(want) && !has_error(&out),
            "{what}: DSKEC\n{out}"
        );
        println!(
            "DSKEC on {what}: \"{want}\" after {} instructions, {at_pftick} microcycles at PFTICK ({pftick:04o})",
            m.instructions
        );
        assert!(at_pftick > 0, "{what}: no tick in a page fail");
    }
}
