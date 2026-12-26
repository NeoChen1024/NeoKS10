//! The inputs that change the guest: their form in a record, and what each one does.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use ks10_machine::imp::Address;
use ks10_machine::time::Increment;
use ks10_panel::table::{CHAOS, IMP, LINES};
use pdp10::W36;
use serde::{Deserialize, Serialize};

use super::debug::{BUILT_IN, microcode_note};
use super::{Engine, MAX_PER_MS, Pace, relative};
use crate::cmd::Space;
use crate::cpu::{self, Cpu};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Disk,
    Tape,
}

/// An input that changes the guest, as the record file has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Cty(Vec<u8>),
    Attach {
        kind: Kind,
        unit: usize,
        path: PathBuf,
        read_only: bool,
        /// Make a new empty image first (`image::create`); the file must
        /// not exist.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        create: bool,
        /// The SHA-256 of the image when the record was made: a replay
        /// checks that its image is the same. A new image has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    Detach {
        kind: Kind,
        unit: usize,
    },
    /// A boot command: `BT` or `MT`, or with `keep_microcode` `LB` or
    /// `MB`; `diag` selects the diagnostic pre-boot of a disk (`BT 1`).
    Boot {
        kind: Kind,
        unit: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        diag: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keep_microcode: bool,
    },
    /// Load the control RAM from a file of the host (`microcode load`,
    /// `run --microcode`), then start the microcode.
    Microcode {
        path: PathBuf,
        /// The SHA-256 of the file; a record has it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    Halt,
    Continue,
    Step(u64),
    Start {
        space: Space,
        addr: u32,
    },
    Deposit {
        space: Space,
        addr: u32,
        word: u64,
    },
    /// Complement bits of a stored word (docs/memory-word.md, "Injection
    /// of errors").
    Inject {
        space: Space,
        addr: u32,
        data: u64,
        check: u8,
    },
    Mark(String),
    /// A host connects to a DZ11 line (carrier on).
    DzConnect(usize),
    /// Characters from the host of a DZ11 line.
    DzData {
        line: usize,
        data: Vec<u8>,
    },
    /// The host of a DZ11 line is gone (carrier off).
    DzHangup(usize),
    /// The client of a DZ11 line does not take the output fast enough
    /// (`on`), or takes it again: the line holds its output.
    DzHold {
        line: usize,
        on: bool,
    },
    /// The address of the CH11 (`[chaosnet] address`), before the boot.
    ChaosAddress(u16),
    /// A message for the CH11, with its 3 last words: destination, source,
    /// check word.
    Chaos(Vec<u16>),
    /// The IP address that the IMP gives to ITS (`[imp] address`), before the
    /// boot. Without it, no IMP is connected.
    ImpAddress(Address),
    /// An IP datagram for ITS.
    Ip(Vec<u8>),
    /// The end of the run (`quit`); a replay ends here.
    Quit,
    /// The processor of the run (`[machine] cpu`, `run --cpu`), before
    /// the first instruction and the other inputs.
    Cpu(cpu::Kind),
    /// The rate of the software processor: instructions for each
    /// millisecond of virtual time (`[machine] instructions_per_ms`,
    /// `run --mips`), before the first instruction.
    Rate {
        per_ms: u64,
    },
    /// The time of one microcycle of the model in device time
    /// (`[machine] ucycle_ns`, `run --ucycle-ns`; docs/time.md), before
    /// the first instruction. A record of the model has it after
    /// `Input::Cpu`, before the other inputs.
    UcycleNs(Increment),
    /// Load a checkpoint (`run --checkpoint`), after `Input::Cpu` and the
    /// time setting, before the other inputs. It sets the images and the
    /// state of the run, with the time setting of a checkpoint of the
    /// same processor (docs/emulator.md, "Checkpoints").
    Load {
        path: PathBuf,
        /// The SHA-256 of the checkpoint file; a record has it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Stamped {
    pub(super) count: u64,
    pub(super) input: Input,
}

/// The error of an input of a record of the model before its time.
pub(super) const MODEL_TIME_FIRST: &str =
    "a record of the model (--cpu uop) has ucycle_ns after the processor, before the other inputs";

/// A record of the model has `Input::UcycleNs` after `Input::Cpu`, before
/// the other inputs (docs/time.md, "Records and checkpoints"). A record of
/// the model without it is older than the time base: its run cannot be
/// repeated. The processor is the first input; a later one is refused in
/// the run and in the replay.
pub(super) fn check_model_time(replay: &VecDeque<Stamped>) -> Result<(), String> {
    let mut it = replay.iter().map(|s| &s.input);
    if it.next() == Some(&Input::Cpu(cpu::Kind::Uop))
        && !matches!(it.next(), Some(Input::UcycleNs(_)))
    {
        return Err(format!(
            "{MODEL_TIME_FIRST}; this record has none, so it is not a record of this \
             neoks10: make it again"
        ));
    }
    Ok(())
}

pub(super) fn kind_index(k: Kind) -> usize {
    match k {
        Kind::Disk => 0,
        Kind::Tape => 1,
    }
}

pub(super) fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Disk => "disk",
        Kind::Tape => "tape",
    }
}

/// For an `Attach` of a replay: the image must have the SHA-256 of the
/// record, if the record has one.
pub(super) fn check_image(i: &Input) -> Result<(), String> {
    let (Input::Attach {
        path,
        sha256: Some(want),
        ..
    }
    | Input::Load {
        path,
        sha256: Some(want),
    }
    | Input::Microcode {
        path,
        sha256: Some(want),
    }) = i
    else {
        return Ok(());
    };
    let have = sha256_file(path)?;
    if &have != want {
        return Err(format!(
            "{}: the image is not the recorded one (SHA-256 {have}, the record has {want}); a replay needs a copy of the images as at the start of the recorded run",
            path.display()
        ));
    }
    Ok(())
}

/// The SHA-256 of a file, in hexadecimal.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut f = File::open(path).map_err(err)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl Engine {
    /// Do an input now: record it, then apply it. The record has image
    /// paths relative to its own directory, so that it has no directory
    /// of the host and works at another place.
    pub fn input(&mut self, i: Input) -> Result<String, String> {
        if self.record.is_some() && self.ucycle_due && !matches!(i, Input::UcycleNs(_)) {
            return Err(MODEL_TIME_FIRST.into());
        }
        let model = i == Input::Cpu(cpu::Kind::Uop);
        if let Some(w) = &mut self.record {
            let mut input = i.clone();
            let target = match &mut input {
                Input::Attach {
                    path,
                    sha256,
                    create,
                    ..
                } => Some((path, sha256, *create)),
                Input::Load { path, sha256 } | Input::Microcode { path, sha256 } => {
                    Some((path, sha256, false))
                }
                _ => None,
            };
            if let Some((path, sha256, create)) = target {
                if !create {
                    *sha256 = Some(sha256_file(path)?);
                }
                let base = self.opts.record.as_deref().and_then(Path::parent);
                let base = base
                    .filter(|b| !b.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                // `relative` cannot go up from a `..` in the directory.
                let base = base.canonicalize().map_err(|x| x.to_string())?;
                *path = relative(path, &base);
            }
            let s = Stamped {
                count: self.m.count(),
                input,
            };
            let line = serde_json::to_string(&s).map_err(|e| e.to_string())?;
            writeln!(w, "{line}")
                .and_then(|()| w.flush())
                .map_err(|e| format!("record: {e}"))?;
        }
        let r = self.apply(i)?;
        if self.record.is_some() {
            self.ucycle_due = model;
        }
        Ok(r)
    }

    pub(super) fn open(path: &Path, read_only: bool) -> Result<File, String> {
        OpenOptions::new()
            .read(true)
            .write(!read_only)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(super) fn apply(&mut self, i: Input) -> Result<String, String> {
        // An input can change the state of the devices or of the 8080.
        self.m.wake();
        let first = !self.started;
        self.configured |= !matches!(i, Input::Cpu(_));
        self.started |= !matches!(i, Input::Cpu(_) | Input::Rate { .. } | Input::UcycleNs(_));
        // An input that starts or stops the processor ends a stop of the
        // operator: `cpu continue` after it is the 8080 CO again.
        if matches!(
            i,
            Input::Halt
                | Input::Continue
                | Input::Step(_)
                | Input::Start { .. }
                | Input::Boot { .. }
        ) {
            self.m.debug().hit = None;
        }
        match i {
            Input::Cty(b) => {
                self.panel.note(LINES, 0);
                self.m.console_mut().input.extend(b);
                Ok(String::new())
            }
            Input::Attach {
                kind,
                unit,
                path,
                read_only,
                create,
                ..
            } => {
                if create {
                    if read_only {
                        return Err("--create makes an image to write; it cannot be --ro".into());
                    }
                    crate::image::create(kind, &path)?;
                }
                let f = Self::open(&path, read_only)?;
                match kind {
                    Kind::Disk => self.m.io().disk.attach(unit, f, read_only),
                    Kind::Tape => self.m.io().tape.mount(unit, f, read_only),
                }
                let t = format!("{} {unit}: {}", kind_name(kind), path.display());
                self.images[kind_index(kind)][unit] = Some((path, read_only));
                Ok(t)
            }
            Input::Detach { kind, unit } => {
                match kind {
                    Kind::Disk => self.m.io().disk.drives[unit] = None,
                    Kind::Tape => self.m.io().tape.unmount(unit),
                }
                self.images[kind_index(kind)][unit] = None;
                Ok(format!("{} {unit}: no image", kind_name(kind)))
            }
            Input::Boot {
                kind,
                unit,
                diag,
                keep_microcode,
            } => {
                if diag && kind == Kind::Tape {
                    return Err("boot: --diag is for a disk".into());
                }
                self.m
                    .boot(kind == Kind::Disk, unit as u16, !keep_microcode, diag)
                    .map_err(|e| format!("boot: {e}"))?;
                let loaded = !keep_microcode && self.m.control_ram().is_some();
                if loaded {
                    self.microcode = format!("{} {unit}", kind_name(kind));
                }
                self.start_running();
                Ok(format!(
                    "booted from {} {unit}{}",
                    kind_name(kind),
                    if loaded {
                        microcode_note(self.m.its_microcode())
                    } else {
                        ""
                    }
                ))
            }
            Input::Microcode { path, .. } => {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let (cram, form) = ks10_core_uop::cram::cram_from_file(&bytes)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                self.m.load_microcode(&cram)?;
                self.running = false;
                self.microcode = path.display().to_string();
                Ok(format!(
                    "microcode: {} ({form}){}; the processor is halted",
                    path.display(),
                    microcode_note(self.m.its_microcode())
                ))
            }
            Input::Halt => {
                self.running = false;
                self.stopped = Some("halted by the operator".into());
                self.fail_expects("expect: the processor was halted");
                self.m.halt()?;
                Ok(format!("halted at PC {}", self.m.pc()))
            }
            Input::Continue => {
                self.m.resume();
                self.start_running();
                Ok(format!("running from PC {}", self.m.pc()))
            }
            Input::Step(n) => {
                for _ in 0..n {
                    if let Err(s) = self.m.step() {
                        self.note_stop(s);
                        break;
                    }
                }
                Ok(format!(
                    "PC {} after {} instructions",
                    self.m.pc(),
                    self.m.count()
                ))
            }
            Input::Start { space, addr } => {
                if space != Space::Phys && self.m.paging() != Some(false) {
                    return Err("cpu start: give a physical address, or one without paging".into());
                }
                self.m.start_at(addr)?;
                self.start_running();
                Ok(format!("running from PC {}", self.m.pc()))
            }
            Input::Deposit { space, addr, word } => {
                let p = self
                    .physical(space, addr)?
                    .ok_or("no access to this address")?;
                self.m.phys_write(p, W36::wrap(word))?;
                Ok(format!("{p:o}/ {}", W36::wrap(word).halves_text()))
            }
            Input::Inject {
                space,
                addr,
                data,
                check,
            } => {
                let p = self
                    .physical(space, addr)?
                    .ok_or("no access to this address")?;
                let data = W36::new(data).ok_or("more than 36 data bits")?;
                if !self.m.memory_mut().inject(p as usize, data, check) {
                    return Err(format!("{p:o}: no such memory word"));
                }
                let s = self.m.memory().stored(p as usize);
                Ok(format!(
                    "{p:o}/ {}, correction code {:03o}",
                    s.data.halves_text(),
                    s.code()
                ))
            }
            Input::Mark(t) => Ok(format!("mark at {}: {t}", self.m.count())),
            Input::Cpu(kind) => {
                if self.configured {
                    return Err("the processor is set before the other inputs".into());
                }
                self.m = Cpu::new(kind, self.opts.pl_model.as_deref())?;
                self.m.set_wall_clock(self.opts.pace == Pace::Normal);
                self.microcode = BUILT_IN.into();
                Ok(format!("processor {}", kind.name()))
            }
            Input::Rate { per_ms } => {
                if self.m.count() != 0 {
                    return Err("the rate is set before the first instruction".into());
                }
                if !(1..=MAX_PER_MS).contains(&per_ms) {
                    return Err(format!(
                        "rate {per_ms}: 1 to {MAX_PER_MS} instructions for each ms"
                    ));
                }
                self.m.set_rate(per_ms)?;
                Ok(format!("{per_ms} instructions for each ms"))
            }
            Input::UcycleNs(inc) => {
                if self.m.count() != 0 {
                    return Err("ucycle_ns is set before the first instruction".into());
                }
                self.m.set_ucycle_ns(inc)?;
                Ok(format!("{inc} ns for each microcycle"))
            }
            Input::Load { path, .. } => {
                if !first {
                    return Err(
                        "a checkpoint is loaded before the other inputs, after the processor and its time"
                            .into(),
                    );
                }
                self.load(&path)
            }
            Input::DzConnect(l) | Input::DzHangup(l) if l >= 8 => {
                Err(format!("dz line {l}: no such line"))
            }
            // The notices come from the inputs, so that a replay prints
            // them too.
            Input::DzConnect(l) => {
                self.m.io().dz.lines[l].carrier = true;
                self.notice(format!("neoks10: dz line {l}: connected"));
                Ok(format!("dz line {l}: connected"))
            }
            Input::DzHangup(l) => {
                self.m.io().dz.lines[l].carrier = false;
                self.m.io().dz.lines[l].hold = false;
                self.notice(format!("neoks10: dz line {l}: disconnected"));
                Ok(format!("dz line {l}: disconnected"))
            }
            Input::DzHold { line, on } => match self.m.io().dz.lines.get_mut(line) {
                Some(l) => {
                    l.hold = on;
                    Ok(String::new())
                }
                None => Err(format!("dz line {line}: no such line")),
            },
            Input::DzData { line, data } => match self.m.io().dz.lines.get_mut(line) {
                Some(l) => {
                    self.panel.note(LINES, line + 1);
                    l.input.extend(data);
                    Ok(String::new())
                }
                None => Err(format!("dz line {line}: no such line")),
            },
            Input::ChaosAddress(a) => {
                self.m.io().chaos.address = a;
                Ok(format!("chaosnet: address {a:o}"))
            }
            Input::Chaos(msg) => {
                self.panel.note(CHAOS, 0);
                self.m.io().chaos.arrive(msg);
                Ok(String::new())
            }
            Input::ImpAddress(a) => {
                self.m.io().imp.address = Some(a);
                let ip = Ipv4Addr::from(a.ip);
                Ok(format!("imp: address {ip}/{}", a.prefix))
            }
            Input::Ip(d) => {
                self.panel.note(IMP, 0);
                self.m.io().imp_arrive(&d);
                Ok(String::new())
            }
            Input::Quit => {
                self.quit = true;
                Ok("quit".into())
            }
        }
    }
}
