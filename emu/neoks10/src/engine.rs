//! The machine thread (docs/emulator.md, "Threads and determinism").
//!
//! One thread owns the `Machine`. The terminal, the control socket and
//! the scripts send requests through a channel; the thread does them
//! between two instructions. Each request that changes the guest is an
//! `Input`: it gets the instruction count at which the guest sees it, and
//! `--record` writes it. A replay feeds the recorded inputs at the same
//! counts, so it repeats the run without the terminal or the socket.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::time::{Duration, Instant};

use pdp10::W36;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chaos;
use crate::checkpoint;
use crate::cmd::{Command, Space, Units};
use crate::cpu::{self, Cpu};
use crate::dz;
use crate::nat::Nat;
use crate::panel::Panel;
use crate::script::Script;
use ks10_machine::debug::{Break, Mode, Watch};
use ks10_machine::imp::Address;
use ks10_machine::time::Increment;
use ks10_panel::Shares;
use ks10_panel::table::{CHAOS, IMP, LINES};

/// The instructions between two looks at the requests.
const BATCH: u64 = 10_000;

/// The default limit of `expect`, in instructions.
pub const EXPECT_STEPS: u64 = 1_000_000_000;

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
struct Stamped {
    count: u64,
    input: Input,
}

/// The reply to a command.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub ok: bool,
    /// For a person.
    pub text: String,
    /// For a program.
    pub result: Value,
}

impl Reply {
    pub fn ok(text: impl Into<String>, result: Value) -> Reply {
        Reply {
            ok: true,
            text: text.into(),
            result,
        }
    }

    pub fn err(text: impl Into<String>) -> Reply {
        Reply {
            ok: false,
            text: text.into(),
            result: Value::Null,
        }
    }

    /// The line of the control protocol.
    pub fn json(&self) -> String {
        let v = if self.ok {
            json!({"ok": true, "result": self.result, "text": self.text})
        } else {
            json!({"ok": false, "error": self.text})
        };
        v.to_string()
    }
}

/// What the machine thread sends to the terminal and the clients.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// CTY output, as the 8080 printed it.
    Cty(Vec<u8>),
    /// A message of the emulator (a halt, the end of a script).
    Notice(String),
    /// Show what waits (the terminal sends this to its own printer when
    /// the prompt closes).
    Flush,
}

pub enum Request {
    /// A command; `from` is the CTY output position of the client for
    /// `expect`. The reply has the new position for `expect`.
    Command {
        cmd: Command,
        from: usize,
        reply: Sender<(Reply, usize)>,
    },
    /// Keys from the terminal.
    Keys(Vec<u8>),
    /// Send the CTY output and the notices to this channel from now on.
    Subscribe(Sender<Out>),
    /// The units and their images, for the completion.
    Units(Sender<Units>),
    /// A connection to a DZ11 line (`dz.rs`). The reply is the number of
    /// the connection, or why the line does not take it.
    DzConnect {
        line: usize,
        peer: SocketAddr,
        out: Sender<Vec<u8>>,
        /// The writer subtracts what it has written.
        pending: Arc<AtomicUsize>,
        reply: Sender<Result<u64, String>>,
    },
    DzInput {
        line: usize,
        id: u64,
        data: Vec<u8>,
    },
    DzHangup {
        line: usize,
        id: u64,
    },
    /// A message from a host of the Chaosnet (`chaos.rs`).
    Chaos(Vec<u16>),
    /// An IP datagram for ITS (`nat.rs`).
    Ip(Vec<u8>),
    /// A front panel (`panel.rs`).
    /// The reply is true if the frames are the brightness, and false if they are
    /// the shares of time.
    Panel(SyncSender<Shares>, Sender<bool>),
}

/// The host side of one DZ11 line.
#[derive(Default)]
struct DzLine {
    listener: Option<dz::Listener>,
    /// The connection: its number, the address of the host, the channel
    /// to its writer.
    conn: Option<Conn>,
}

struct Conn {
    id: u64,
    peer: SocketAddr,
    out: Sender<Vec<u8>>,
    /// The bytes that the writer has not yet given to the socket.
    pending: Arc<AtomicUsize>,
}

/// The output that `neoks10` holds for a DZ11 client: above HOLD_HIGH
/// bytes the line is held (`Input::DzHold`), at HOLD_LOW or less it goes
/// on. The socket buffer of the host comes on top.
pub const HOLD_HIGH: usize = 64 * 1024;
pub const HOLD_LOW: usize = 32 * 1024;

/// A running script.
struct ScriptRun {
    s: Script,
    /// The CTY output position after the last match.
    from: usize,
    /// The instruction count of the last step.
    at: u64,
    /// An expect that waits: text, limit, line.
    wait: Option<(Vec<u8>, u64, usize)>,
    /// The script of `run --script`: its failure ends the run. A script
    /// of `script run` only stops, so that the other users go on.
    startup: bool,
}

struct Expect {
    text: Vec<u8>,
    from: usize,
    until: u64,
    reply: Sender<(Reply, usize)>,
}

/// How the run follows the wall clock (docs/emulator.md, "Time").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// No wait.
    Fast,
    /// Wait so that the virtual time does not run ahead of the wall
    /// clock.
    Realtime,
    /// The timer ticks come from the wall clock, as in SIMH: full speed
    /// while the guest works, a sleep to the next tick while it is idle.
    /// The run cannot be repeated, so it has no record.
    Normal,
}

/// The highest rate: instructions for each millisecond of virtual time
/// (1000 MIPS).
pub const MAX_PER_MS: u64 = 1_000_000;

/// The error of an input of a record of the model before its time.
const MODEL_TIME_FIRST: &str =
    "a record of the model (--cpu uop) has ucycle_ns after the processor, before the other inputs";

/// A record of the model has `Input::UcycleNs` after `Input::Cpu`, before
/// the other inputs (docs/time.md, "Records and checkpoints"). A record of
/// the model without it is older than the time base: its run cannot be
/// repeated. The processor is the first input; a later one is refused in
/// the run and in the replay.
fn check_model_time(replay: &VecDeque<Stamped>) -> Result<(), String> {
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

pub struct Options {
    pub pace: Pace,
    /// Do the passes of the idle loop at once (`Machine::step_idle`).
    pub idle: bool,
    pub record: Option<PathBuf>,
    pub replay: Option<PathBuf>,
    /// The processor of a replay, if it is not that of the record. The software
    /// processor and the core in the PL do the same at each instruction count.
    pub replay_on: Option<cpu::Kind>,
    /// The Verilator model in place of the board, for the core in the PL.
    pub pl_model: Option<PathBuf>,
}

pub struct Engine {
    pub(crate) m: Cpu,
    pub(crate) running: bool,
    /// Why the processor stopped last.
    pub(crate) stopped: Option<String>,
    pub(crate) panel: Panel,
    pub(crate) opts: Options,
    record: Option<BufWriter<File>>,
    replay: VecDeque<Stamped>,
    subscribers: Vec<Sender<Out>>,
    /// The CTY output that the subscribers have.
    sent: usize,
    expects: Vec<Expect>,
    images: [[Option<(PathBuf, bool)>; 8]; 2],
    /// The wall clock and the virtual time in ns (`Cpu::virtual_ns`) of
    /// the last start, for `--pace realtime` and `normal`.
    base: (Instant, u64),
    /// `--pace normal`: the ticks done since `base`.
    ticks: u64,
    dz: [DzLine; 8],
    chaos: Option<chaos::Net>,
    nat: Option<Nat>,
    dz_next: u64,
    /// A sender for the DZ11 listeners, if the run takes requests.
    requests: Option<Sender<Request>>,
    script: Option<ScriptRun>,
    /// The texts of `cty send --when-quiet` with their quiet times, in
    /// order (`answer_tick`). A `cty send` while texts wait comes after
    /// them, with no quiet time, so that the order stays.
    answers: VecDeque<(Vec<u8>, Option<u64>)>,
    /// The passes of the idle loop done at once.
    skipped: u64,
    /// An input other than `Input::Cpu` came: the processor stays.
    configured: bool,
    /// An input other than the processor and its time setting came: a
    /// checkpoint cannot load.
    started: bool,
    /// The record has `Input::Cpu` of the model as its last input: the
    /// next input must be `Input::UcycleNs`.
    ucycle_due: bool,
    /// Where the control RAM came from (`microcode show`).
    microcode: String,
    /// The instruction count at the start of the run: that of the
    /// checkpoint, if one was loaded.
    first_count: u64,
    pub quit: bool,
    /// The exit status of `run`: 1 after a script error.
    pub exit: i32,
}

fn kind_index(k: Kind) -> usize {
    match k {
        Kind::Disk => 0,
        Kind::Tape => 1,
    }
}

impl Engine {
    pub fn new(opts: Options) -> Result<Engine, String> {
        if opts.pace == Pace::Normal && (opts.record.is_some() || opts.replay.is_some()) {
            return Err(
                "--pace normal cannot be repeated: use --pace fast or realtime with --record or --replay"
                    .into(),
            );
        }
        let mut m = Cpu::new(cpu::Kind::Soft, None)?;
        m.set_wall_clock(opts.pace == Pace::Normal);
        let record = match &opts.record {
            Some(p) => Some(BufWriter::new(
                File::create(p).map_err(|e| format!("{}: {e}", p.display()))?,
            )),
            None => None,
        };
        let mut replay = VecDeque::new();
        if let Some(p) = &opts.replay {
            let f = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
            for (n, line) in BufReader::new(f).lines().enumerate() {
                let line = line.map_err(|e| format!("{}: {e}", p.display()))?;
                let mut s: Stamped = serde_json::from_str(&line)
                    .map_err(|e| format!("{}:{}: {e}", p.display(), n + 1))?;
                if let Input::Attach { path, .. }
                | Input::Load { path, .. }
                | Input::Microcode { path, .. } = &mut s.input
                    && path.is_relative()
                {
                    *path = p.parent().unwrap_or(Path::new("")).join(&*path);
                }
                if let (Input::Cpu(kind), Some(on)) = (&mut s.input, opts.replay_on) {
                    let same = |k| matches!(k, cpu::Kind::Soft | cpu::Kind::Pl);
                    if on != *kind && !(same(on) && same(*kind)) {
                        return Err(format!(
                            "--cpu {}: the record is of --cpu {}",
                            on.name(),
                            kind.name()
                        ));
                    }
                    *kind = on;
                }
                replay.push_back(s);
            }
            check_model_time(&replay).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        Ok(Engine {
            m,
            running: false,
            stopped: None,
            opts,
            record,
            replay,
            subscribers: Vec::new(),
            sent: 0,
            expects: Vec::new(),
            images: Default::default(),
            base: (Instant::now(), 0),
            ticks: 0,
            dz: Default::default(),
            chaos: None,
            nat: None,
            dz_next: 0,
            requests: None,
            script: None,
            answers: VecDeque::new(),
            panel: Panel::default(),
            skipped: 0,
            configured: false,
            started: false,
            ucycle_due: false,
            microcode: BUILT_IN.into(),
            first_count: 0,
            quit: false,
            exit: 0,
        })
    }

    pub fn replaying(&self) -> bool {
        self.opts.replay.is_some()
    }

    /// The units for the completion.
    pub fn units(&self) -> Units {
        let list = |k: usize| {
            (0..8)
                .map(|u| {
                    let d = match &self.images[k][u] {
                        Some((p, ro)) => {
                            let name = p.file_name().unwrap_or_default().to_string_lossy();
                            format!("{name}{}", if *ro { " (ro)" } else { "" })
                        }
                        None => "-".into(),
                    };
                    (u, d)
                })
                .collect()
        };
        let line = self
            .dz
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let l = d
                    .listener
                    .as_ref()
                    .map_or("no listener".to_string(), |l| l.addr.to_string());
                let c = if d.conn.is_some() { ", connected" } else { "" };
                (k, format!("{l}{c}"))
            })
            .collect();
        Units {
            disk: list(0),
            tape: list(1),
            line,
        }
    }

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

    fn open(path: &Path, read_only: bool) -> Result<File, String> {
        OpenOptions::new()
            .read(true)
            .write(!read_only)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    fn apply(&mut self, i: Input) -> Result<String, String> {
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

    /// Continue after a stop of the operator; with `steps`, stop again
    /// after that number of instructions.
    fn debug_resume(&mut self, steps: Option<u64>) -> Reply {
        let count = self.m.count();
        let d = self.m.debug();
        d.hit = None;
        if let Some(n) = steps {
            d.set_stop_at(Some(count.saturating_add(n)));
        }
        self.start_running();
        Reply::ok(format!("running from PC {}", self.m.pc()), Value::Null)
    }

    fn stop_at(&mut self, n: u64) -> Result<String, String> {
        let count = self.m.count();
        if n <= count {
            return Err(format!(
                "cpu stop-at: {count} instructions are done already"
            ));
        }
        self.m.debug().set_stop_at(Some(n));
        Ok(format!("stop before instruction {n}"))
    }

    fn break_set(&mut self, space: Space, addr: u32) -> Result<String, String> {
        let b = match space {
            Space::Phys => Break::Phys(addr),
            Space::Exec | Space::User if addr > 0o777777 => {
                return Err(format!("break set: {addr:o} is not an 18-bit PC"));
            }
            Space::Exec => Break::Pc {
                pc: addr,
                mode: Mode::Exec,
            },
            Space::User => Break::Pc {
                pc: addr,
                mode: Mode::User,
            },
        };
        self.m.debug().set_break(Some(b));
        Ok(format!("breakpoint: {}", break_text(b)))
    }

    fn watch_set(
        &mut self,
        space: Space,
        addr: u32,
        read: bool,
        write: bool,
    ) -> Result<String, String> {
        if space != Space::Phys {
            return Err("watch set: give a physical address".into());
        }
        if addr < 0o20 {
            return Err("watch set: an AC is not memory (docs/memory-word.md)".into());
        }
        self.m.debug().set_watch(Some(Watch { addr, read, write }));
        Ok(format!(
            "watch: {}",
            watch_text(Watch { addr, read, write })
        ))
    }

    /// `checkpoint save FILE`: the state at this instruction boundary.
    fn checkpoint_save(&mut self, file: &Path) -> Result<String, String> {
        self.m.settle();
        let (processor, mem, console, io) = self.m.machine_state()?;
        let mut images = Vec::new();
        for (k, kind) in [Kind::Disk, Kind::Tape].into_iter().enumerate() {
            for (unit, img) in self.images[k].iter().enumerate() {
                if let Some((path, ro)) = img {
                    images.push((kind, unit, path.as_path(), *ro));
                }
            }
        }
        let count = processor.count;
        let hash = checkpoint::save(
            file,
            &checkpoint::Save {
                cpu: self.m.kind(),
                running: self.running,
                processor,
                mem,
                console,
                io,
                images,
            },
        )?;
        Ok(format!(
            "{}: instruction {count}, state hash {}",
            file.display(),
            checkpoint::hash_text(hash)
        ))
    }

    /// `Input::Load`: set the state of the checkpoint `file`.
    fn load(&mut self, file: &Path) -> Result<String, String> {
        let c = checkpoint::read(file)?;
        let h = &c.header;
        let mut files = Vec::new();
        for m in &h.media {
            if m.unit >= 8 {
                return Err(format!("{}: unit {}: no such unit", file.display(), m.unit));
            }
            let present = match m.kind {
                Kind::Disk => c.io.disk.drives[m.unit].is_some(),
                Kind::Tape => true,
            };
            if !present {
                return Err(format!(
                    "{}: disk {}: an image without a drive",
                    file.display(),
                    m.unit
                ));
            }
            files.push((m.clone(), checkpoint::open_medium(file, m)?));
        }
        if c.io.disk.drives.iter().enumerate().any(|(u, d)| {
            d.is_some() && !h.media.iter().any(|m| m.kind == Kind::Disk && m.unit == u)
        }) {
            return Err(format!("{}: a disk drive without an image", file.display()));
        }
        self.m.set_machine_state(
            &h.processor,
            &c.mem,
            &c.controller,
            c.console,
            c.io,
            h.running,
        )?;
        self.images = Default::default();
        for (m, (path, f)) in files {
            match m.kind {
                Kind::Disk => {
                    if let Some(d) = &mut self.m.io().disk.drives[m.unit] {
                        d.file = Some(f);
                    }
                }
                Kind::Tape => self.m.io().tape.slaves[m.unit].file = Some(f),
            }
            self.images[kind_index(m.kind)][m.unit] = Some((path, m.read_only));
        }
        // The CTY output of the checkpoint goes to the subscribers as new
        // output: before the output of the run, also to a subscriber that
        // came before the load (a replay).
        self.sent = 0;
        self.first_count = self.m.count();
        if h.running {
            self.start_running();
        } else {
            self.running = false;
            self.stopped = Some("stopped in the checkpoint".into());
        }
        Ok(format!(
            "{}: instruction {}, state hash {}",
            file.display(),
            h.processor.count,
            h.state_hash
        ))
    }

    fn start_running(&mut self) {
        self.running = true;
        self.stopped = None;
        self.base = (Instant::now(), self.m.virtual_ns());
        self.ticks = 0;
    }

    /// The physical address of `a` in `space`; `None` if the page table
    /// gives no access.
    fn physical(&self, space: Space, a: u32) -> Result<Option<u32>, String> {
        match space {
            Space::Phys => Ok(Some(a)),
            Space::Exec | Space::User => self.m.peek(a, space == Space::User),
        }
    }

    fn note_stop(&mut self, t: String) {
        self.running = false;
        self.notice(format!("neoks10: processor stopped: {t}"));
        self.stopped = Some(t);
        self.fail_expects("expect: the processor stopped");
    }

    /// The expects of the clients cannot succeed while the processor
    /// stops: the instruction count does not move.
    fn fail_expects(&mut self, why: &str) {
        for e in std::mem::take(&mut self.expects) {
            let _ = e.reply.send((Reply::err(why), e.from));
        }
    }

    fn notice(&mut self, t: String) {
        self.subscribers
            .retain(|s| s.send(Out::Notice(t.clone())).is_ok());
    }

    /// A command of the console. The reply goes to `reply`, at once or,
    /// for `expect`, when the text appears.
    pub fn command(&mut self, cmd: Command, from: usize, reply: Sender<(Reply, usize)>) {
        // A command can change the state of the machine (a deposit, a boot).
        self.m.wake();
        if let Some(r) = self.command_now(cmd, from, &reply) {
            let _ = reply.send(r);
        }
    }

    fn command_now(
        &mut self,
        cmd: Command,
        from: usize,
        tx: &Sender<(Reply, usize)>,
    ) -> Option<(Reply, usize)> {
        // After a stop of the operator, the processor continues as if it
        // had not stopped: no input for the record, also in a replay.
        let debug_stop = !self.running && self.m.debug_ref().hit.is_some();
        match cmd {
            Command::CpuContinue if debug_stop => return Some((self.debug_resume(None), from)),
            Command::CpuStep(n) if debug_stop => return Some((self.debug_resume(Some(n)), from)),
            _ => {}
        }
        if cmd.needs_halt() && self.running {
            return Some((
                Reply::err("the processor runs: give \"cpu halt\" first"),
                from,
            ));
        }
        if self.replaying() && changes_guest(&cmd) {
            return Some((Reply::err("a replay takes no inputs"), from));
        }
        let r = |x: Result<String, String>| match x {
            Ok(t) => Reply::ok(t, Value::Null),
            Err(e) => Reply::err(e),
        };
        let reply = match cmd {
            Command::Help => Reply::ok(crate::cmd::help(), Value::Null),
            Command::Cty => Reply::ok("", Value::Null),
            Command::Panel => Reply::err("only on the control socket: start neoks10-panel"),
            Command::Quit => {
                // A replay ends at its recorded quit, not at a command.
                self.quit = true;
                if self.replaying() {
                    Reply::ok("quit", Value::Null)
                } else {
                    r(self.input(Input::Quit))
                }
            }
            Command::CpuShow => self.cpu_show(),
            Command::CpuHalt => r(self.input(Input::Halt)),
            Command::CpuContinue => r(self.input(Input::Continue)),
            Command::CpuStep(n) => r(self.input(Input::Step(n))),
            Command::CpuStart(space, addr) => r(self.input(Input::Start { space, addr })),
            Command::CpuStopAt(n) => r(self.stop_at(n)),
            Command::BreakSet(space, addr) => r(self.break_set(space, addr)),
            Command::BreakClear => {
                self.m.debug().set_break(None);
                Reply::ok("no breakpoint", Value::Null)
            }
            Command::WatchSet {
                space,
                addr,
                read,
                write,
            } => r(self.watch_set(space, addr, read, write)),
            Command::WatchClear => {
                self.m.debug().set_watch(None);
                Reply::ok("no watch address", Value::Null)
            }
            Command::BootDisk {
                unit,
                diag,
                keep_microcode,
            } => r(self.input(Input::Boot {
                kind: Kind::Disk,
                unit,
                diag,
                keep_microcode,
            })),
            Command::BootTape {
                unit,
                keep_microcode,
            } => r(self.input(Input::Boot {
                kind: Kind::Tape,
                unit,
                diag: false,
                keep_microcode,
            })),
            Command::MicrocodeLoad(p) => r(self.input(Input::Microcode {
                path: absolute(&p),
                sha256: None,
            })),
            Command::MicrocodeVerify(p) => self.microcode_verify(&absolute(&p)),
            Command::MicrocodeShow => self.microcode_show(),
            Command::DiskAttach {
                unit,
                path,
                read_only,
                create,
            } => r(self.input(Input::Attach {
                kind: Kind::Disk,
                unit,
                path: absolute(&path),
                read_only,
                create,
                sha256: None,
            })),
            Command::DiskDetach(u) => r(self.input(Input::Detach {
                kind: Kind::Disk,
                unit: u,
            })),
            Command::TapeMount {
                unit,
                path,
                read_only,
                create,
            } => r(self.input(Input::Attach {
                kind: Kind::Tape,
                unit,
                path: absolute(&path),
                read_only,
                create,
                sha256: None,
            })),
            Command::TapeUnmount(u) => r(self.input(Input::Detach {
                kind: Kind::Tape,
                unit: u,
            })),
            Command::MemExamine(space, a, b) => self.examine(space, a, b),
            Command::MemInject(space, addr, data, check) => r(self.input(Input::Inject {
                space,
                addr,
                data,
                check: check as u8,
            })),
            Command::MemDeposit(space, addr, word) => {
                r(self.input(Input::Deposit { space, addr, word }))
            }
            Command::CtyAnswer(b, quiet) => {
                let n = b.len();
                self.answers.push_back((b, Some(quiet)));
                Reply::ok("", json!({"bytes": n, "waiting": self.answers.len()}))
            }
            Command::CtySend(b) if !self.answers.is_empty() => {
                // After the texts that wait, in order.
                let n = b.len();
                self.answers.push_back((b, None));
                Reply::ok("", json!({"bytes": n, "waiting": self.answers.len()}))
            }
            Command::CtySend(b) => match self.input(Input::Cty(b.clone())) {
                Ok(_) => Reply::ok("", json!({"bytes": b.len()})),
                Err(e) => Reply::err(e),
            },
            Command::CtyRead(f) => {
                let out = &self.m.console().output;
                let start = f.map_or(0, |f| f as usize).min(out.len());
                let text: String = out[start..]
                    .iter()
                    .map(|&c| char::from(c & 0o177))
                    .collect();
                Reply::ok(text.clone(), json!({"text": text, "next": out.len()}))
            }
            Command::Expect { text, steps } => {
                let from = from.min(self.m.console().output.len());
                if let Some(end) = find(&self.m.console().output[from..], &text) {
                    let to = from + end;
                    return Some((Reply::ok("", json!({"next": to})), to));
                }
                if !self.running {
                    return Some((Reply::err("expect: the processor does not run"), from));
                }
                // The reply comes when the text appears (`check_expects`).
                self.expects.push(Expect {
                    text,
                    from,
                    until: self.m.count().saturating_add(steps.unwrap_or(EXPECT_STEPS)),
                    reply: tx.clone(),
                });
                return None;
            }
            Command::ShowDevices => self.show_devices(),
            Command::ChaosShow => self.chaos_show(),
            Command::ImpShow => self.imp_show(),
            Command::DzShow => self.dz_show(),
            Command::DzListen(l, a) => r(self.dz_listen(l, &a)),
            Command::DzClose(l) => match self.dz[l].listener.take() {
                Some(x) => Reply::ok(format!("dz line {l}: {} closed", x.addr), Value::Null),
                None => Reply::err(format!("dz line {l} does not listen")),
            },
            Command::DzDisconnect(l) => match self.dz[l].conn.take() {
                // Dropping the sender ends the writer, which closes the
                // socket.
                Some(_) => r(self.input(Input::DzHangup(l))),
                None => Reply::err(format!("dz line {l} has no connection")),
            },
            Command::RecordMark(t) => r(self.input(Input::Mark(t))),
            Command::ScriptRun(p) => r(self.load_script(&p)),
            Command::CheckpointSave(p) => r(self.checkpoint_save(Path::new(&p))),
            Command::ScriptStop => match self.script.take() {
                Some(s) => Reply::ok(format!("{}: stopped", s.s.name), Value::Null),
                None => Reply::err("no script runs"),
            },
            Command::ScriptShow => match &self.script {
                Some(s) => {
                    let next = s.s.steps.front().map(|x| x.0);
                    let state = match (&s.wait, next) {
                        (Some((t, _, l)), _) => format!(
                            "line {l}: waits for \"{}\"",
                            String::from_utf8_lossy(t).escape_debug()
                        ),
                        (None, Some(l)) => format!("next: line {l}"),
                        (None, None) => "at the end".into(),
                    };
                    Reply::ok(
                        format!("{}: {state}", s.s.name),
                        json!({"script": s.s.name, "steps": s.s.steps.len()}),
                    )
                }
                None => Reply::ok("no script runs", Value::Null),
            },
        };
        Some((reply, from))
    }
}

impl Engine {
    fn cpu_show(&self) -> Reply {
        let state = if self.running {
            "running".to_string()
        } else {
            format!(
                "stopped ({})",
                self.stopped.as_deref().unwrap_or("not started")
            )
        };
        let (more, fields) = self.m.show();
        let d = self.m.debug_ref();
        let stops = [
            d.brk.map(|b| format!("breakpoint {}", break_text(b))),
            d.watch.map(|w| format!("watch {}", watch_text(w))),
            d.stop_at.map(|n| format!("stop at instruction {n}")),
        ];
        let stops: Vec<String> = stops.into_iter().flatten().collect();
        let stops = if stops.is_empty() {
            "none".to_string()
        } else {
            stops.join(", ")
        };
        let text = format!(
            "PC {}  {state}  processor {}\ninstructions {} ({} idle passes at once)  {more}\nstops: {stops}",
            self.m.pc(),
            self.m.kind().name(),
            self.m.count(),
            self.skipped,
        );
        let mut result = json!({
            "pc": format!("{:06o}", self.m.pc().get()),
            "cpu": self.m.kind().name(),
            "running": self.running,
            "stopped": self.stopped,
            "instructions": self.m.count(),
            "idle_skipped": self.skipped,
            "stops": stops,
        });
        for (k, v) in fields {
            result[k] = v;
        }
        Reply::ok(text, result)
    }

    fn examine(&self, space: Space, a: u32, b: u32) -> Reply {
        let mut text = String::new();
        let mut words = Vec::new();
        for v in a..=b {
            let p = match self.physical(space, v) {
                Ok(p) => p,
                Err(e) => return Reply::err(e),
            };
            let (shown, w) = match p {
                // A virtual address below 20 is an AC.
                Some(_) if space != Space::Phys && v < 0o20 => {
                    ("ac".into(), Some(self.m.ac(v as usize)))
                }
                Some(p) => (format!("{p:o}"), self.m.phys_read(p)),
                None => ("-".into(), None),
            };
            let mut wt = w.map_or("no access".to_string(), |w| w.halves_text());
            // A word whose check bits are not those of its data.
            let code = p
                .filter(|&p| w.is_some() && (p as usize) < self.m.memory().len())
                .map(|p| self.m.memory().stored(p as usize).code())
                .filter(|&c| c != 0 && !(space != Space::Phys && v < 0o20));
            if let Some(c) = code {
                wt += &format!("  correction code {c:03o}");
            }
            if space == Space::Phys {
                text += &format!("{v:06o}/ {wt}\n");
            } else {
                text += &format!("{v:06o} ({shown})/ {wt}\n");
            }
            let mut j = json!({
                "addr": format!("{v:o}"),
                "phys": shown,
                "word": w.map(|w| format!("{:012o}", w.get())),
            });
            if let Some(c) = code {
                j["code"] = json!(format!("{c:03o}"));
            }
            words.push(j);
        }
        Reply::ok(text, json!({"words": words}))
    }

    /// `microcode show`: where the control RAM came from, the SHA-256 of
    /// its RAM file (8-byte little-endian words, as the test of the ITS
    /// microcode computes it), and whether it is the ITS microcode.
    fn microcode_show(&self) -> Reply {
        let Some(cram) = self.m.control_ram() else {
            return Reply::err("the software processor has no control RAM");
        };
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for w in ks10_core_uop::cram::ram_file_of(cram) {
            h.update(w.get().to_le_bytes());
        }
        let sha: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let its = self.m.its_microcode() == Some(true);
        Reply::ok(
            format!(
                "control RAM from {}\nSHA-256 of its RAM file: {sha}\nthe ITS microcode: {}\n",
                self.microcode,
                if its {
                    "yes"
                } else {
                    "no (no checkpoints, no idle passes at once)"
                }
            ),
            json!({"source": self.microcode, "sha256": sha, "its": its}),
        )
    }

    /// `microcode verify FILE`: the words of the control RAM that differ
    /// from those of the file (8080 VD and VT compare with a disk or a
    /// tape; this command compares with a file of the host).
    fn microcode_verify(&self, path: &Path) -> Reply {
        let Some(cram) = self.m.control_ram() else {
            return Reply::err("the software processor has no control RAM");
        };
        let result = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| ks10_core_uop::cram::cram_from_file(&b));
        let want = match result {
            Ok((c, _)) => c,
            Err(e) => return Reply::err(format!("{}: {e}", path.display())),
        };
        let differ: Vec<usize> = (0..cram.len()).filter(|&a| cram[a] != want[a]).collect();
        let mut text = format!(
            "{} of {} words differ from {}\n",
            differ.len(),
            cram.len(),
            path.display()
        );
        for a in differ.iter().take(8) {
            text += &format!(
                "  {a:04o}: {:036o}, the file has {:036o}\n",
                cram[*a].bits(),
                want[*a].bits()
            );
        }
        Reply {
            ok: differ.is_empty(),
            text,
            result: json!({"differ": differ}),
        }
    }

    fn show_devices(&self) -> Reply {
        let mut text = String::new();
        let mut list = Vec::new();
        for (k, name) in [(0, "disk"), (1, "tape")] {
            for u in 0..8 {
                if let Some((p, ro)) = &self.images[k][u] {
                    text += &format!(
                        "{name} {u}: {}{}\n",
                        p.display(),
                        if *ro { " (ro)" } else { "" }
                    );
                    list.push(json!({"kind": name, "unit": u, "image": p, "read_only": ro}));
                }
            }
        }
        if text.is_empty() {
            text = "no images\n".into();
        }
        Reply::ok(text, json!({"units": list}))
    }

    /// Answer the expects that have their text or their limit.
    fn check_expects(&mut self) {
        let out = &self.m.console().output;
        let count = self.m.count();
        self.expects.retain(|e| {
            let from = e.from.min(out.len());
            if let Some(end) = find(&out[from..], &e.text) {
                let _ = e
                    .reply
                    .send((Reply::ok("", json!({"next": from + end})), from + end));
                false
            } else if count >= e.until {
                let _ = e
                    .reply
                    .send((Reply::err("expect: the text did not come"), e.from));
                false
            } else {
                true
            }
        });
    }

    /// Send new CTY output to the subscribers.
    /// Hold or release the output of each DZ11 line by the bytes that
    /// its client has not taken.
    fn dz_flow(&mut self) {
        for k in 0..8 {
            let Some(c) = &self.dz[k].conn else { continue };
            let pending = c.pending.load(Ordering::SeqCst);
            let held = self.m.io_ref().dz.lines[k].hold;
            if !held && pending > HOLD_HIGH {
                let _ = self.input(Input::DzHold { line: k, on: true });
            } else if held && pending <= HOLD_LOW {
                let _ = self.input(Input::DzHold { line: k, on: false });
            }
        }
    }

    fn distribute(&mut self) {
        for (k, l) in self.m.io().dz.lines.iter_mut().enumerate() {
            if l.output.is_empty() {
                continue;
            }
            let b = std::mem::take(&mut l.output);
            self.panel.note(LINES, k + 1);
            if let Some(c) = &self.dz[k].conn {
                c.pending.fetch_add(b.len(), Ordering::SeqCst);
                if c.out.send(b).is_err() {
                    c.pending.store(0, Ordering::SeqCst);
                }
            }
        }
        self.dz_flow();
        for msg in std::mem::take(&mut self.m.io().chaos.output) {
            self.panel.note(CHAOS, 1);
            if let Some(answer) = self.chaos.as_ref().and_then(|net| net.send(&msg)) {
                let _ = self.input(Input::Chaos(answer));
            }
        }
        for d in std::mem::take(&mut self.m.io().imp.output) {
            self.panel.note(IMP, 1);
            if let Some(nat) = &self.nat {
                nat.send(d);
            }
        }
        let out = &self.m.console().output;
        if out.len() > self.sent {
            let b = out[self.sent..].to_vec();
            self.sent = out.len();
            self.panel.note(LINES, 0);
            self.subscribers
                .retain(|s| s.send(Out::Cty(b.clone())).is_ok());
        }
    }

    fn request(&mut self, r: Request) {
        match r {
            Request::Panel(s, reply) => {
                self.panel.connect(s);
                let _ = reply.send(self.m.pl().is_some());
            }
            Request::Command { cmd, from, reply } => self.command(cmd, from, reply),
            Request::Keys(k) => {
                if !self.replaying() {
                    let _ = self.input(Input::Cty(k));
                }
            }
            Request::Subscribe(s) => {
                // The output so far first: a subscriber that comes late
                // (the terminal) loses nothing.
                let old = &self.m.console().output[..self.sent];
                if old.is_empty() || s.send(Out::Cty(old.to_vec())).is_ok() {
                    self.subscribers.push(s);
                }
            }
            Request::Units(s) => {
                let _ = s.send(self.units());
            }
            Request::DzConnect {
                line,
                peer,
                out,
                pending,
                reply,
            } => {
                let r = if self.replaying() {
                    Err("the emulator replays a record".to_string())
                } else if self.dz[line].conn.is_some() {
                    Err(format!("line {line} is busy"))
                } else {
                    self.input(Input::DzConnect(line)).map(|_| {
                        self.dz_next += 1;
                        self.dz[line].conn = Some(Conn {
                            id: self.dz_next,
                            peer,
                            out,
                            pending,
                        });
                        self.dz_next
                    })
                };
                let _ = reply.send(r);
            }
            Request::DzInput { line, id, data } => {
                if self.dz[line].conn.as_ref().is_some_and(|c| c.id == id) {
                    let _ = self.input(Input::DzData { line, data });
                }
            }
            Request::DzHangup { line, id } => {
                if self.dz[line].conn.as_ref().is_some_and(|c| c.id == id) {
                    self.dz[line].conn = None;
                    let _ = self.input(Input::DzHangup(line));
                }
            }
            Request::Chaos(msg) => {
                if !self.replaying() {
                    let _ = self.input(Input::Chaos(msg));
                }
            }
            Request::Ip(d) => {
                if !self.replaying() {
                    let _ = self.input(Input::Ip(d));
                }
            }
        }
    }

    /// The sender for the DZ11 listeners. Without it, `dz line N listen`
    /// is not possible.
    pub fn set_requests(&mut self, tx: Sender<Request>) {
        self.requests = Some(tx);
    }

    /// Listen on `addr` for DZ11 line `line`.
    pub fn dz_listen(&mut self, line: usize, addr: &str) -> Result<String, String> {
        if self.replaying() {
            return Err("a replay takes no connections".into());
        }
        let Some(tx) = self.requests.clone() else {
            return Err("this run takes no requests".into());
        };
        // The old listener stops first, so that the same address works.
        self.dz[line].listener = None;
        let l = dz::listen(line, addr, tx)?;
        let t = format!("dz line {line}: listens on {}", l.addr);
        self.dz[line].listener = Some(l);
        Ok(t)
    }

    /// Connect the CH11 to the hosts of its cable. A replay has no
    /// connection: its record has the messages.
    pub fn chaos_open(
        &mut self,
        listen: Option<&str>,
        hosts: &BTreeMap<u16, String>,
        time: bool,
    ) -> Result<String, String> {
        let tx = self.requests.clone().ok_or("this run takes no requests")?;
        let net = chaos::open(listen, hosts, time, tx)?;
        let mut t = format!("chaosnet: {} hosts", net.hosts.len());
        if let Some(a) = net.addr {
            t += &format!(", on {a}");
        }
        if time {
            t += ", with a time server";
        }
        self.chaos = Some(net);
        Ok(t)
    }

    fn chaos_show(&self) -> Reply {
        let address = self.m.io_ref().chaos.address;
        let mut text = format!("chaosnet: address {address:o}\n");
        let Some(net) = &self.chaos else {
            text += "no connection\n";
            return Reply::ok(text, json!({"address": address}));
        };
        let n = |c: &AtomicU64| c.load(Ordering::SeqCst);
        let c = &net.counts;
        if let Some(a) = net.addr {
            text += &format!("listens on {a}\n");
        }
        for (k, a) in &net.hosts {
            text += &format!("host {k:o}: {a}\n");
        }
        text += &format!(
            "messages: {} sent, {} not sent, {} received, {} refused; {} answers to TIME\n",
            n(&c.sent),
            n(&c.not_sent),
            n(&c.received),
            n(&c.refused),
            n(&c.time)
        );
        Reply::ok(
            text,
            json!({
                "address": address,
                "listen": net.addr,
                "hosts": net.hosts,
                "sent": n(&c.sent),
                "not_sent": n(&c.not_sent),
                "received": n(&c.received),
                "refused": n(&c.refused),
                "time": n(&c.time),
            }),
        )
    }

    /// Connect the IMP to the sockets of the host. A replay has no connection:
    /// its record has the datagrams.
    pub fn imp_open(&mut self, forwards: &[(String, u16)]) -> Result<String, String> {
        let tx = self.requests.clone().ok_or("this run takes no requests")?;
        let address = self.m.io_ref().imp.address.ok_or("imp: no address")?;
        let nat = Nat::open(address, forwards, tx)?;
        let mut t = format!("imp: ITS is {}", Ipv4Addr::from(address.ip));
        for (a, port) in &nat.forwards {
            t += &format!(", {a} is its port {port}");
        }
        self.nat = Some(nat);
        Ok(t)
    }

    fn imp_show(&self) -> Reply {
        let Some(address) = self.m.io_ref().imp.address else {
            return Reply::ok("imp: not connected\n", Value::Null);
        };
        let (ip, gateway) = (
            Ipv4Addr::from(address.ip),
            Ipv4Addr::from(address.gateway()),
        );
        let mut text = format!(
            "imp: address {ip}/{}, the host is {gateway}\n",
            address.prefix
        );
        let Some(nat) = &self.nat else {
            text += "no connection\n";
            return Reply::ok(text, json!({"address": ip, "gateway": gateway}));
        };
        for (a, port) in &nat.forwards {
            text += &format!("{a}: port {port} of ITS\n");
        }
        let n = |c: &AtomicU64| c.load(Ordering::SeqCst);
        let c = &nat.counts;
        let connections = c.connections.load(Ordering::SeqCst);
        text += &format!(
            "datagrams: {} from ITS, {} refused, {} to ITS; {connections} TCP connections\n",
            n(&c.from_its),
            n(&c.refused),
            n(&c.to_its)
        );
        Reply::ok(
            text,
            json!({
                "address": ip,
                "gateway": gateway,
                "forwards": nat.forwards,
                "from_its": n(&c.from_its),
                "refused": n(&c.refused),
                "to_its": n(&c.to_its),
                "connections": connections,
            }),
        )
    }

    fn dz_show(&self) -> Reply {
        let mut text = String::new();
        let mut list = Vec::new();
        for (k, d) in self.dz.iter().enumerate() {
            let listen = d.listener.as_ref().map(|l| l.addr.to_string());
            let peer = d.conn.as_ref().map(|c| c.peer.to_string());
            text += &format!(
                "dz line {k}: {}, {}\n",
                listen
                    .as_ref()
                    .map_or("no listener".to_string(), |a| format!("listens on {a}")),
                peer.as_ref()
                    .map_or("no connection".to_string(), |p| format!(
                        "connected from {p}"
                    ))
            );
            list.push(json!({"line": k, "listen": listen, "peer": peer}));
        }
        Reply::ok(text, json!({"lines": list}))
    }

    /// The count of the next event that must stop a batch.
    /// Start a script. Its first `expect` looks at the CTY output that
    /// comes after this moment.
    pub fn set_script(&mut self, s: Script, startup: bool) {
        self.script = Some(ScriptRun {
            s,
            from: self.m.console().output.len(),
            at: self.m.count(),
            wait: None,
            startup,
        });
    }

    /// `script run FILE`: load a script while the machine runs.
    fn load_script(&mut self, path: &str) -> Result<String, String> {
        if let Some(r) = &self.script {
            return Err(format!("{} runs; give \"script stop\" first", r.s.name));
        }
        let s = Script::load(Path::new(path))?;
        if s.steps
            .iter()
            .any(|(_, c)| matches!(c, Command::ScriptRun(_)))
        {
            return Err(format!("{path}: a script cannot start a script"));
        }
        let t = format!("{}: {} steps", s.name, s.steps.len());
        self.set_script(s, false);
        Ok(t)
    }

    fn script_fail(&mut self, line: usize, e: &str) {
        let Some(r) = self.script.take() else { return };
        if r.startup {
            self.notice(format!("neoks10: {}:{line}: {e}", r.s.name));
            self.exit = 1;
            self.quit = true;
        } else {
            self.notice(format!(
                "neoks10: {}:{line}: {e}; the script stops",
                r.s.name
            ));
        }
    }

    /// Do the steps of the script that are due.
    fn script_tick(&mut self) {
        loop {
            let Some(r) = &mut self.script else { return };
            if let Some((_, until, line)) = r.wait {
                if self.m.count() >= until {
                    self.script_fail(line, "expect: the text did not come");
                } else if !self.running {
                    self.script_fail(line, "expect: the processor stopped");
                }
                return;
            }
            let Some((line, cmd)) = r.s.steps.front().cloned() else {
                let name = r.s.name.clone();
                self.script = None;
                self.notice(format!("neoks10: {name}: done"));
                return;
            };
            match cmd {
                Command::Expect { text, steps } => {
                    let from = r.from.min(self.m.console().output.len());
                    r.s.steps.pop_front();
                    if let Some(end) = find(&self.m.console().output[from..], &text) {
                        r.from = from + end;
                        r.at = self.m.count();
                    } else {
                        let until = self.m.count().saturating_add(steps.unwrap_or(EXPECT_STEPS));
                        r.wait = Some((text, until, line));
                    }
                }
                Command::CtySend(b) => {
                    // The answer comes when the CTY output is quiet
                    // (docs/emulator.md, "Input without loss").
                    let quiet = self.m.console().quiet_at();
                    if !quiet.is_some_and(|t| self.m.count() >= t.max(r.at)) {
                        if self.m.count() >= r.at.saturating_add(EXPECT_STEPS) {
                            self.script_fail(line, "send: the CTY output did not stop");
                        }
                        return;
                    }
                    r.s.steps.pop_front();
                    r.at = self.m.count();
                    if let Err(e) = self.input(Input::Cty(b)) {
                        self.script_fail(line, &e);
                        return;
                    }
                }
                cmd => {
                    r.s.steps.pop_front();
                    r.at = self.m.count();
                    let (tx, _rx) = std::sync::mpsc::channel();
                    if let Some((rep, _)) = self.command_now(cmd, 0, &tx)
                        && !rep.ok
                    {
                        self.script_fail(line, &rep.text);
                        return;
                    }
                    if self.quit {
                        return;
                    }
                }
            }
        }
    }

    /// Type the next text of `cty send --when-quiet` if it is due: by the
    /// rule of a script `send` (docs/emulator.md, "Input without loss"),
    /// it comes when the CTY output is quiet, here for the time of the
    /// text. It also waits until the guest took the text before it,
    /// which may have no echo.
    fn answer_tick(&mut self) {
        while let Some(&(_, quiet)) = self.answers.front() {
            if let Some(q) = quiet
                && (!self.m.console().input.is_empty()
                    || !self
                        .m
                        .console()
                        .quiet_for(q)
                        .is_some_and(|t| self.m.count() >= t))
            {
                return;
            }
            if let Some((b, _)) = self.answers.pop_front()
                && let Err(e) = self.input(Input::Cty(b))
            {
                self.notice(format!("neoks10: cty send: {e}"));
            }
        }
    }

    /// After an instruction that printed: does the waiting expect match?
    fn script_match(&mut self, before: usize) -> bool {
        let out = &self.m.console().output;
        let Some(r) = &mut self.script else {
            return false;
        };
        let Some((text, _, _)) = &r.wait else {
            return false;
        };
        let from = r.from.max(before.saturating_sub(text.len())).min(out.len());
        match find(&out[from..], text) {
            Some(end) => {
                r.from = from + end;
                r.at = self.m.count();
                r.wait = None;
                true
            }
            None => false,
        }
    }

    fn batch_end(&self) -> u64 {
        let mut end = self.m.count().saturating_add(BATCH);
        if let Some(r) = &self.script {
            match (&r.wait, r.s.steps.front()) {
                (Some((_, until, _)), _) => end = end.min(*until),
                (None, Some((_, Command::CtySend(_)))) => {
                    let limit = r.at.saturating_add(EXPECT_STEPS);
                    let bound = self.m.console().quiet_bound().max(r.at).min(limit);
                    // While a service of the 8080 is due, the bound can be
                    // in the past: the guest must go on to the service.
                    end = end.min(bound.max(self.m.count() + 1));
                }
                _ => {}
            }
        }
        if let Some(&(_, Some(quiet))) = self.answers.front() {
            end = end.min(
                self.m
                    .console()
                    .quiet_bound_for(quiet)
                    .max(self.m.count() + 1),
            );
        }
        if let Some(r) = self.replay.front() {
            end = end.min(r.count);
        }
        for e in &self.expects {
            end = end.min(e.until);
        }
        end
    }

    /// `--pace normal`: the ticks of the wall clock since the last call,
    /// up to the first one at which the interval expires. After a stop of
    /// the host (a sleep of the host, a long stop of the thread), the
    /// ticks thus come back one interval at a time, and the guest gets
    /// each interval interrupt.
    /// The model takes the events of the host time into its time base
    /// itself (docs/time.md, "Device time and the wall clock"); here it
    /// only takes them now.
    fn wall_ticks(&mut self) {
        let ms = self.base.0.elapsed().as_millis() as u64;
        if self.m.rate().is_none() {
            self.m.tick();
            self.ticks = self.ticks.max(ms);
            return;
        }
        while self.ticks < ms {
            self.ticks += 1;
            if self.m.tick() {
                break;
            }
        }
    }

    fn next_tick(&self) -> Instant {
        self.base.0 + Duration::from_millis(self.ticks + 1)
    }

    /// The main loop: requests, recorded inputs, instructions. Returns when
    /// a `quit` comes, when all senders are gone, or at the end of a replay
    /// with the processor stopped.
    /// The instructions that the processor did, and the idle passes of
    /// them that the engine did at once (`Machine::step_idle`).
    /// The instructions of this run and the idle passes done at once.
    /// The end of a run, for `--stats`: the hash of the state and of the memory,
    /// which a replay must give too, and what the core in the PL did.
    pub fn report(&mut self) -> Vec<String> {
        self.m.wake();
        let mut v = Vec::new();
        if let Ok((p, mem, _, _)) = self.m.machine_state() {
            let h = checkpoint::hash_text(p.hash(&mem.data()));
            v.push(format!("state {h} at {}", self.m.count()));
        }
        v.extend(self.m.pl_stats());
        v
    }

    pub fn counts(&self) -> (u64, u64) {
        (self.m.count() - self.first_count, self.skipped)
    }

    pub fn serve(&mut self, rx: &Receiver<Request>) {
        let mut connected = true;
        while !self.quit {
            // Requests.
            loop {
                let r = if self.running || !connected {
                    match rx.try_recv() {
                        Ok(r) => Some(r),
                        Err(TryRecvError::Empty) => None,
                        Err(TryRecvError::Disconnected) => {
                            connected = false;
                            None
                        }
                    }
                } else {
                    match rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(r) => Some(r),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => {
                            connected = false;
                            None
                        }
                    }
                };
                let Some(r) = r else { break };
                self.request(r);
                if self.quit {
                    return;
                }
            }
            // Recorded inputs that are due.
            while self
                .replay
                .front()
                .is_some_and(|r| r.count <= self.m.count())
            {
                let Some(s) = self.replay.pop_front() else {
                    break;
                };
                // An image that is not the recorded one gives another run:
                // the replay ends.
                if let Err(e) = check_image(&s.input) {
                    self.notice(format!("neoks10: replay: {e}"));
                    self.exit = 1;
                    self.quit = true;
                    return;
                }
                let load = matches!(s.input, Input::Load { .. });
                if let Err(e) = self.apply(s.input) {
                    self.notice(format!("neoks10: replay: {e}"));
                    if load {
                        self.exit = 1;
                        self.quit = true;
                        return;
                    }
                }
            }
            self.script_tick();
            self.answer_tick();
            if self.quit {
                return;
            }
            if !self.running {
                if self.script.is_some() {
                    // Commands of the script before a boot; a script that
                    // waits for a stopped processor has failed.
                    self.script_tick();
                    if self.quit {
                        return;
                    }
                }
                if !connected
                    && (self.replay.is_empty() || self.replaying() && self.stopped.is_some())
                {
                    return;
                }
                self.distribute();
                self.check_expects();
                self.panel_tick(false);
                continue;
            }
            let mut end = self.batch_end();
            if self.opts.pace == Pace::Normal {
                // The batch ends at the next tick, so that a tick comes
                // within one batch, and the idle passes count at the
                // rate of the time base.
                // If the ticks are behind the wall clock, a batch is 1 ms
                // of instructions. The model takes the host time at each
                // instruction boundary, and its batch has BATCH
                // instructions.
                self.wall_ticks();
                if let Some(per_ms) = self.m.rate() {
                    let mut left = self.next_tick().saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        left = Duration::from_millis(1);
                    }
                    // The panel needs its samples at times that do not
                    // follow the ticks.
                    left = left.min(self.panel_wait());
                    let n = instructions_in(left, per_ms);
                    end = end.min(self.m.count() + n.max(1));
                }
            }
            let skipped = self.skipped;
            let watch = self.script.as_ref().is_some_and(|r| r.wait.is_some());
            while self.m.count() < end {
                let before = self.m.console().output.len();
                let r = if self.opts.idle {
                    self.m.step_idle(end).map(|n| self.skipped += n)
                } else {
                    self.m.step()
                };
                if let Err(s) = r {
                    self.note_stop(s);
                    break;
                }
                if watch && self.m.console().output.len() != before && self.script_match(before) {
                    break;
                }
            }
            self.distribute();
            self.check_expects();
            self.panel_tick(false);
            let due = match self.opts.pace {
                Pace::Fast => continue,
                Pace::Realtime => {
                    let ns = self.m.virtual_ns().saturating_sub(self.base.1);
                    self.base.0 + Duration::from_nanos(ns)
                }
                Pace::Normal => {
                    if self.skipped == skipped || !self.m.idle() {
                        continue;
                    }
                    // The software processor counts the idle passes at its
                    // rate; on the model they take no time, and the host
                    // sleeps to the next tick.
                    match self.m.rate() {
                        Some(per_ms) => (Instant::now()
                            + virtual_time(self.skipped - skipped, per_ms))
                        .min(self.next_tick()),
                        None => self.next_tick(),
                    }
                }
            };
            // The panel shows the state of now during the wait.
            self.panel_tick(true);
            // Wait for the wall clock. Requests come in during the wait.
            while self.running {
                let now = Instant::now();
                if due <= now {
                    break;
                }
                if !connected {
                    std::thread::sleep(due - now);
                    break;
                }
                match rx.recv_timeout(due - now) {
                    Ok(r) => {
                        self.request(r);
                        if self.quit {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => connected = false,
                }
            }
        }
    }
}

/// The SHA-256 of a file, in hexadecimal.
/// The virtual time of `n` instructions at `per_ms` instructions for each
/// millisecond (`Timer::per_ms`).
fn virtual_time(n: u64, per_ms: u64) -> Duration {
    let ns = u128::from(n) * 1_000_000 / u128::from(per_ms);
    Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
}

/// The instructions in the virtual time `d` (the inverse of
/// [`virtual_time`]).
fn instructions_in(d: Duration, per_ms: u64) -> u64 {
    let n = d.as_nanos() * u128::from(per_ms) / 1_000_000;
    u64::try_from(n).unwrap_or(u64::MAX)
}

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

/// For an `Attach` of a replay: the image must have the SHA-256 of the
/// record, if the record has one.
fn check_image(i: &Input) -> Result<(), String> {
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

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Disk => "disk",
        Kind::Tape => "tape",
    }
}

/// `path` relative to the directory `base`, both absolute, by their
/// components (no access to the file system).
pub fn relative(path: &Path, base: &Path) -> PathBuf {
    let p: Vec<_> = path.components().collect();
    let b: Vec<_> = base.components().collect();
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut r = PathBuf::new();
    for _ in common..b.len() {
        r.push("..");
    }
    for c in &p[common..] {
        r.push(c);
    }
    r
}

fn absolute(p: &str) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p))
}

fn changes_guest(c: &Command) -> bool {
    !matches!(
        c,
        Command::Help
            | Command::Cty
            | Command::Panel
            | Command::Quit
            | Command::CpuShow
            | Command::MemExamine(..)
            | Command::CtyRead(_)
            | Command::Expect { .. }
            | Command::ShowDevices
            | Command::ScriptShow
            | Command::ChaosShow
            | Command::ImpShow
            | Command::DzShow
            | Command::DzListen(..)
            | Command::DzClose(_)
            | Command::CpuStopAt(_)
            | Command::BreakSet(..)
            | Command::BreakClear
            | Command::WatchSet { .. }
            | Command::WatchClear
            | Command::CheckpointSave(_)
            | Command::MicrocodeVerify(_)
            | Command::MicrocodeShow
    )
}

/// The source of the control RAM of a new model.
const BUILT_IN: &str = "the ITS microcode built into the program";

/// The note of a boot or a load of the control RAM.
fn microcode_note(its: Option<bool>) -> &'static str {
    match its {
        Some(false) => ", not the ITS microcode",
        _ => "",
    }
}

fn break_text(b: Break) -> String {
    match b {
        Break::Phys(a) => format!("the fetch from {a:o}"),
        Break::Pc { pc, mode } => {
            let m = match mode {
                Mode::Any => "",
                Mode::Exec => "exec:",
                Mode::User => "user:",
            };
            format!("PC {m}{pc:06o}")
        }
    }
}

fn watch_text(w: Watch) -> String {
    let kind = match (w.read, w.write) {
        (true, true) => "reads and writes",
        (true, false) => "reads",
        _ => "writes",
    };
    format!("{kind} of {:o}", w.addr)
}

/// The end of the first match of `pat` in `hay`.
fn find(hay: &[u8], pat: &[u8]) -> Option<usize> {
    if pat.is_empty() {
        return Some(0);
    }
    hay.windows(pat.len())
        .position(|w| w.iter().zip(pat).all(|(a, b)| a & 0o177 == *b))
        .map(|k| k + pat.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A subscriber that comes after the first CTY output gets it too
    // (the terminal subscribes after the control socket starts).
    #[test]
    fn late_subscriber_gets_old_output() {
        let mut e = Engine::new(options(None, None)).unwrap();
        e.m.soft().console.output.extend_from_slice(b"\r\n DSKDMP");
        e.distribute();
        let (tx, rx) = std::sync::mpsc::channel();
        e.request(Request::Subscribe(tx));
        assert_eq!(rx.try_recv(), Ok(Out::Cty(b"\r\n DSKDMP".to_vec())));
        e.m.soft().console.output.extend_from_slice(b"\r\n");
        e.distribute();
        assert_eq!(rx.try_recv(), Ok(Out::Cty(b"\r\n".to_vec())));
    }

    #[test]
    fn relative_paths() {
        let r = |a: &str, b: &str| relative(Path::new(a), Path::new(b));
        assert_eq!(r("/a/b/c.tape", "/a/b"), PathBuf::from("c.tape"));
        assert_eq!(r("/a/x/c.tape", "/a/b"), PathBuf::from("../x/c.tape"));
        assert_eq!(r("/c.tape", "/a/b"), PathBuf::from("../../c.tape"));
    }

    fn options(record: Option<PathBuf>, replay: Option<PathBuf>) -> Options {
        Options {
            pace: Pace::Fast,
            idle: true,
            record,
            replay,
            replay_on: None,
            pl_model: None,
        }
    }

    // A run records its inputs; a replay of the record ends at the same
    // instruction count with the same memory. The guest is a loop
    // (JRST 1000); the keys go into the CTY input word 32 through the
    // 8080 model.
    #[test]
    fn record_and_replay() {
        let dir = std::env::temp_dir().join(format!("neoks10-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        a.input(Input::Deposit {
            space: Space::Phys,
            addr: 0o1000,
            word: 0o254000_001000,
        })
        .unwrap();
        a.input(Input::Start {
            space: Space::Phys,
            addr: 0o1000,
        })
        .unwrap();
        for _ in 0..3 {
            for _ in 0..1777 {
                a.m.step().unwrap();
            }
            a.input(Input::Cty(b"x".to_vec())).unwrap();
        }
        for _ in 0..5000 {
            a.m.step().unwrap();
        }
        a.input(Input::Halt).unwrap();
        let (count, w32) = (a.m.soft().count, a.m.soft().mem[0o32]);
        assert_ne!(w32, W36::ZERO, "the 8080 gave a key");
        drop(a);
        let mut b = Engine::new(options(None, Some(rec))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        b.serve(&rx);
        assert_eq!(b.m.soft().count, count);
        assert_eq!(b.m.soft().mem[0o32], w32);
        assert!(!b.running);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The path of an image in a record is relative to the directory of the
    // record, also if the name of that directory has `..`.
    #[test]
    fn a_record_in_another_directory() {
        let dir = std::env::temp_dir().join(format!("neoks10-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("run")).unwrap();
        std::fs::write(dir.join("run/t.tape"), [1u8, 2, 3, 4]).unwrap();
        let rec = dir.join("run/../run.rec");
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        a.input(Input::Attach {
            kind: Kind::Tape,
            unit: 0,
            path: dir.join("run/t.tape"),
            read_only: true,
            create: false,
            sha256: None,
        })
        .unwrap();
        a.input(Input::Halt).unwrap();
        drop(a);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(text.contains(r#""path":"run/t.tape""#), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A replay takes the stops of the operator: it stops at a count and
    // at the device write of the first key into word 32 (the guest does
    // not clear the word, so the later keys do not change it), continues
    // after each stop, refuses an input, and ends with the state of the
    // run.
    #[test]
    fn a_replay_stops_and_continues() {
        let dir = std::env::temp_dir().join(format!("neoks10-dbgrep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        a.input(Input::Deposit {
            space: Space::Phys,
            addr: 0o1000,
            word: 0o254000_001000,
        })
        .unwrap();
        a.input(Input::Start {
            space: Space::Phys,
            addr: 0o1000,
        })
        .unwrap();
        for _ in 0..3 {
            for _ in 0..1777 {
                a.m.step().unwrap();
            }
            a.input(Input::Cty(b"x".to_vec())).unwrap();
        }
        for _ in 0..5000 {
            a.m.step().unwrap();
        }
        a.input(Input::Halt).unwrap();
        let (count, w32) = (a.m.count(), a.m.phys_read(0o32));
        drop(a);
        let mut b = Engine::new(options(None, Some(rec))).unwrap();
        assert!(cmd(&mut b, "cpu stop-at 1000").ok);
        run_to_stop(&mut b);
        assert_eq!(b.m.count(), 1000);
        assert!(
            !cmd(&mut b, "mem deposit 1000 0").ok,
            "an input in a replay"
        );
        assert!(cmd(&mut b, "cpu step 100").ok);
        run_to_stop(&mut b);
        assert_eq!(b.m.count(), 1100);
        assert!(cmd(&mut b, "watch set 32 --write").ok);
        assert!(cmd(&mut b, "cpu continue").ok);
        run_to_stop(&mut b);
        assert_eq!(b.stopped.as_deref(), Some("watch: a device wrote 32"));
        // The first key comes at count 1777; the 8080 writes it there.
        assert!((1777..1800).contains(&b.m.count()), "{}", b.m.count());
        assert!(cmd(&mut b, "watch clear").ok);
        assert!(cmd(&mut b, "cpu continue").ok);
        run_to_stop(&mut b);
        assert_eq!((b.m.count(), b.m.phys_read(0o32)), (count, w32));
        assert_eq!(b.stopped.as_deref(), Some("halted by the operator"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn state_hash(e: &Engine) -> u64 {
        let (p, mem, _, _) = e.m.machine_state().unwrap();
        p.hash(&mem.data())
    }

    /// A run of the program of `record_and_replay` with a read-only tape
    /// on unit 0 and a writable tape on unit 1, saved in `dir/a.ckpt`
    /// after 3000 instructions and two keys, on the processor `kind`, with
    /// the time setting `time` if given. Returns the engine.
    fn saved_run_on(dir: &Path, kind: cpu::Kind, time: Option<Input>) -> Engine {
        std::fs::write(dir.join("ro.tape"), [1u8, 2, 3, 4]).unwrap();
        std::fs::write(dir.join("rw.tape"), [5u8; 16]).unwrap();
        let mut a = Engine::new(options(None, None)).unwrap();
        a.input(Input::Cpu(kind)).unwrap();
        if let Some(t) = time {
            a.input(t).unwrap();
        }
        for (unit, name, read_only) in [(0, "ro.tape", true), (1, "rw.tape", false)] {
            a.input(Input::Attach {
                kind: Kind::Tape,
                unit,
                path: dir.join(name),
                read_only,
                create: false,
                sha256: None,
            })
            .unwrap();
        }
        a.m.io().tape.slaves[1].pos = 8;
        a.input(Input::Deposit {
            space: Space::Phys,
            addr: 0o1000,
            word: 0o254000_001000,
        })
        .unwrap();
        a.input(Input::Start {
            space: Space::Phys,
            addr: 0o1000,
        })
        .unwrap();
        for _ in 0..2 {
            for _ in 0..1500 {
                a.m.step().unwrap();
            }
            a.input(Input::Cty(b"x".to_vec())).unwrap();
        }
        // CTY output of the guest before the checkpoint.
        a.m.console_mut().output.extend_from_slice(b"old");
        let r = cmd(
            &mut a,
            &format!("checkpoint save {}", dir.join("a.ckpt").display()),
        );
        assert!(r.ok, "{}", r.text);
        a
    }

    fn saved_run(dir: &Path) -> Engine {
        saved_run_on(dir, cpu::Kind::Soft, None)
    }

    /// A new engine that loads `file`.
    fn loaded(file: &Path, record: Option<PathBuf>) -> Result<Engine, String> {
        loaded_on(file, cpu::Kind::Soft, record)
    }

    /// A new engine with the processor `kind` that loads `file`.
    fn loaded_on(file: &Path, kind: cpu::Kind, record: Option<PathBuf>) -> Result<Engine, String> {
        loaded_with(file, kind, None, record)
    }

    /// A new engine with the processor `kind` and the time setting `time`
    /// that loads `file`. A record of the model gets the default
    /// `ucycle_ns`.
    fn loaded_with(
        file: &Path,
        kind: cpu::Kind,
        time: Option<Input>,
        record: Option<PathBuf>,
    ) -> Result<Engine, String> {
        let record_model = record.is_some() && kind == cpu::Kind::Uop;
        let mut b = Engine::new(options(record, None)).unwrap();
        b.input(Input::Cpu(kind))?;
        match time {
            Some(t) => {
                b.input(t)?;
            }
            None if record_model => {
                b.input(Input::UcycleNs(Increment::default()))?;
            }
            None => {}
        }
        b.input(Input::Load {
            path: file.to_path_buf(),
            sha256: None,
        })?;
        Ok(b)
    }

    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neoks10-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // A machine that loads a checkpoint runs on as the machine that saved
    // it: the same state hash after 5000 more instructions and a key, the
    // images on the copies, a working copy for the writable tape, the
    // position of the tape, and the CTY output of the checkpoint first.
    #[test]
    fn a_loaded_checkpoint_runs_on_as_the_saved_run() {
        let dir = test_dir("ckpt");
        let mut a = saved_run(&dir);
        let mut b = loaded(&dir.join("a.ckpt"), None).unwrap();
        assert_eq!(b.m.count(), 3000);
        assert!(b.running);
        assert_eq!(state_hash(&a), state_hash(&b));
        for e in [&mut a, &mut b] {
            for _ in 0..2000 {
                e.m.step().unwrap();
            }
            e.input(Input::Cty(b"y".to_vec())).unwrap();
            for _ in 0..3000 {
                e.m.step().unwrap();
            }
        }
        assert_eq!(state_hash(&a), state_hash(&b));
        assert_ne!(b.m.soft().mem[0o32], W36::ZERO, "the 8080 gave a key");
        assert_eq!(b.m.io().tape.slaves[1].pos, 8);
        assert!(
            b.m.io()
                .tape
                .slaves
                .iter()
                .take(2)
                .all(|t| t.file.is_some())
        );
        assert_eq!(
            b.images[1][0],
            Some((dir.join("a.ckpt.tape0"), true)),
            "the copy of a read-only image"
        );
        assert_eq!(b.images[1][1], Some((dir.join("a.ckpt.tape1.run"), false)));
        assert_eq!(std::fs::read(dir.join("a.ckpt.tape1")).unwrap(), [5u8; 16]);
        assert_eq!(b.counts().0, 5000, "the statistics count from the load");
        // A subscriber of the saved run, one that comes after the load,
        // and one that came before it get the same output.
        let (tx, rx) = std::sync::mpsc::channel();
        a.request(Request::Subscribe(tx));
        let (tb, rb) = std::sync::mpsc::channel();
        b.request(Request::Subscribe(tb));
        for e in [&mut a, &mut b] {
            e.m.soft().console.output.extend_from_slice(b"new");
            e.distribute();
        }
        let mut c = Engine::new(options(None, None)).unwrap();
        let (tc, rc) = std::sync::mpsc::channel();
        c.request(Request::Subscribe(tc));
        c.input(Input::Cpu(cpu::Kind::Soft)).unwrap();
        c.input(Input::Load {
            path: dir.join("a.ckpt"),
            sha256: None,
        })
        .unwrap();
        for _ in 0..2000 {
            c.m.step().unwrap();
        }
        c.input(Input::Cty(b"y".to_vec())).unwrap();
        for _ in 0..3000 {
            c.m.step().unwrap();
        }
        c.m.soft().console.output.extend_from_slice(b"new");
        c.distribute();
        let all = |r: std::sync::mpsc::Receiver<Out>| {
            r.try_iter()
                .flat_map(|o| match o {
                    Out::Cty(b) => b,
                    _ => Vec::new(),
                })
                .collect::<Vec<u8>>()
        };
        assert_eq!(all(rx), b"oldnew");
        assert_eq!(all(rb), b"oldnew");
        assert_eq!(all(rc), b"oldnew");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A new model has the reset of the 8080 at power up (hcore.m80,
    // PWRUP: MRINT): its 1 ms clock runs, as that of the software
    // processor. 3000 instructions at the default rate of 1000 for each
    // ms give 2 or 3 ticks, and so do 3 ms of the time base of the model
    // (a tick each 999.024 µs, docs/time.md); TOCK adds 10000 (octal) to
    // TIME1 for each (inout, TOCK: "2^12 UNITS PER MS").
    #[test]
    fn a_new_model_has_the_1ms_clock() {
        for kind in [cpu::Kind::Soft, cpu::Kind::Uop] {
            let mut e = Engine::new(options(None, None)).unwrap();
            e.input(Input::Cpu(kind)).unwrap();
            e.input(Input::Deposit {
                space: Space::Phys,
                addr: 0o1000,
                word: 0o254000_001000,
            })
            .unwrap();
            e.input(Input::Start {
                space: Space::Phys,
                addr: 0o1000,
            })
            .unwrap();
            for _ in 0..3000 {
                e.m.step().unwrap();
            }
            while kind == cpu::Kind::Uop && e.m.machine_state().unwrap().0.time_ns < 3_000_000 {
                e.m.step().unwrap();
            }
            let time = e.m.machine_state().unwrap().0.time[1].get();
            assert!(
                [2, 3].contains(&(time / 0o10000)) && time.is_multiple_of(0o10000),
                "{}: TIME1 {time:o}",
                kind.name()
            );
        }
    }

    /// Run `e` for `n` instructions, a key, and `n` more.
    fn run_on(e: &mut Engine, n: u64) {
        for _ in 0..n {
            e.m.step().unwrap();
        }
        e.input(Input::Cty(b"y".to_vec())).unwrap();
        for _ in 0..n {
            e.m.step().unwrap();
        }
    }

    // A checkpoint of either processor loads into either processor with
    // the same state, and the run goes on as on the processor that saved
    // it: the same state hash after more instructions and a key. A
    // checkpoint of a halted processor loads halted, and continues with
    // `Input::Continue` as the halted processor does. The two processors
    // take a 1 ms tick at different instructions (docs/microcode-model.md,
    // "Time and the boot of ITS"), so a run from the other processor has
    // the highest rate, or a ucycle_ns of 1/25 ns: no tick comes in it.
    // A checkpoint of the other processor keeps the time setting of the
    // processor that loads it, so it gets the same. Their device times differ by
    // design: the model counts microcycles, the software processor 1000
    // ns for each instruction (docs/time.md, "The software processor").
    // From the other processor, the state and its hash are thus compared
    // without the counters of the time base, and without the state of the
    // model, which the software processor does not have.
    #[test]
    fn checkpoints_load_into_each_processor() {
        use cpu::Kind::{Soft, Uop};
        for (from, to) in [(Soft, Soft), (Soft, Uop), (Uop, Soft), (Uop, Uop)] {
            let what = format!("{} to {}", from.name(), to.name());
            let dir = test_dir(&format!("ckpt-{}-{}", from.name(), to.name()));
            let fast = |k: cpu::Kind| {
                (from != to).then(|| match k {
                    Uop => Input::UcycleNs(Increment::parse("1/25").unwrap()),
                    _ => Input::Rate { per_ms: MAX_PER_MS },
                })
            };
            // The state, without the time base and the state of the model
            // if the processors differ: the counters, the rate, the
            // ucycle_ns, the page table and the copy of the 1 ms flag.
            let state = |e: &Engine| {
                let (mut p, mem, _, _) = e.m.machine_state().unwrap();
                if from != to {
                    p = p.without_implementation();
                    (p.time_ns, p.time_rem, p.msec, p.msec_rem) = (0, 0, 0, 0);
                    (p.last_tick, p.per_ms) = (0, 0);
                    (p.ucycle_q, p.ucycle_r, p.ucycle_d) = (0, 0, 0);
                }
                let h = p.hash(&mem.data());
                (p, h)
            };
            let mut a = saved_run_on(&dir, from, fast(from));
            let mut b = loaded_with(&dir.join("a.ckpt"), to, fast(to), None).unwrap();
            assert_eq!(b.m.kind(), to);
            assert_eq!(state(&a), state(&b), "{what}: at the load");
            if from == to {
                assert_eq!(state_hash(&a), state_hash(&b), "{what}: at the load");
            }
            assert_eq!(
                b.m.console().output,
                a.m.console().output,
                "{what}: the CTY output"
            );
            run_on(&mut a, 2500);
            run_on(&mut b, 2500);
            assert_eq!(state(&a).1, state(&b).1, "{what}: after the run");
            if from == to {
                assert_eq!(state_hash(&a), state_hash(&b), "{what}: after the run");
            }
            assert_ne!(b.m.phys_read(0o32), Some(W36::ZERO), "{what}: a key");
            assert_eq!(b.m.io().tape.slaves[1].pos, 8, "{what}");
            // Halted.
            a.input(Input::Halt).unwrap();
            let h = dir.join("h.ckpt");
            let r = cmd(&mut a, &format!("checkpoint save {}", h.display()));
            assert!(r.ok, "{what}: {}", r.text);
            let mut c = loaded_with(&h, to, fast(to), None).unwrap();
            assert!(!c.running, "{what}: halted");
            if to == Uop {
                assert!(c.m.uop_ref().csl.halt_loop, "{what}: in the halt loop");
            }
            assert_eq!(state(&a).1, state(&c).1, "{what}: halted");
            for e in [&mut a, &mut c] {
                e.input(Input::Continue).unwrap();
                run_on(e, 1000);
            }
            assert_eq!(state(&a).1, state(&c).1, "{what}: after CO");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    // An injected memory error (docs/memory-word.md, "Injection of
    // errors"): `mem examine` shows its correction code (data bits 34
    // and 35: 065 XOR 066 = 003, EK-OKS10-TM-002 Table 5-5), and a
    // checkpoint keeps the word and the memory status register for each
    // processor.
    #[test]
    fn memory_errors_in_a_checkpoint() {
        use cpu::Kind::{Soft, Uop};
        for (from, to) in [(Soft, Soft), (Soft, Uop), (Uop, Soft), (Uop, Uop)] {
            let what = format!("{} to {}", from.name(), to.name());
            let dir = test_dir(&format!("ecc-{}-{}", from.name(), to.name()));
            let mut a = Engine::new(options(None, None)).unwrap();
            a.input(Input::Cpu(from)).unwrap();
            let r = a
                .input(Input::Inject {
                    space: Space::Phys,
                    addr: 0o1000,
                    data: 3,
                    check: 0,
                })
                .unwrap();
            assert!(r.ends_with("correction code 003"), "{what}: {r}");
            let r = cmd(&mut a, "mem examine 1000");
            assert!(r.text.contains("correction code 003"), "{what}: {}", r.text);
            assert_eq!(r.result["words"][0]["code"], "003", "{what}");
            let r = cmd(&mut a, "mem examine 1001");
            assert!(!r.text.contains("correction"), "{what}: {}", r.text);
            a.m.memory_mut().write_status(0o052 << 1 | 1);
            let file = dir.join("e.ckpt");
            let r = cmd(&mut a, &format!("checkpoint save {}", file.display()));
            assert!(r.ok, "{what}: {}", r.text);
            let b = loaded_on(&file, to, None).unwrap();
            assert_eq!(b.m.memory(), a.m.memory(), "{what}");
            assert_eq!(b.m.memory().stored(0o1000).code(), 0o003, "{what}");
            assert_eq!(b.m.memory().status().force, 0o052, "{what}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    // A save writes no file over; a load refuses a checkpoint after
    // another input, a damaged file and a changed copy of an image.
    #[test]
    fn checkpoints_refuse_what_they_cannot_repeat() {
        let dir = test_dir("ckpt-bad");
        let mut a = saved_run(&dir);
        let file = dir.join("a.ckpt");
        let before = std::fs::read(&file).unwrap();
        let again = cmd(&mut a, &format!("checkpoint save {}", file.display()));
        assert!(!again.ok && again.text.contains("exists"), "{}", again.text);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        // A copy of an image is not written over either.
        std::fs::write(dir.join("b.ckpt.tape1"), b"keep").unwrap();
        let copy = cmd(
            &mut a,
            &format!("checkpoint save {}", dir.join("b.ckpt").display()),
        );
        assert!(
            !copy.ok && copy.text.contains("b.ckpt.tape1"),
            "{}",
            copy.text
        );
        assert_eq!(std::fs::read(dir.join("b.ckpt.tape1")).unwrap(), b"keep");
        assert!(!dir.join("b.ckpt").exists() && !dir.join("b.ckpt.tape0").exists());
        let mut b = Engine::new(options(None, None)).unwrap();
        b.input(Input::Cpu(cpu::Kind::Soft)).unwrap();
        b.input(Input::Mark("x".into())).unwrap();
        let late = b.input(Input::Load {
            path: file.clone(),
            sha256: None,
        });
        assert!(late.unwrap_err().contains("before the other inputs"));
        // A changed bit of memory word 0 (after the two lines), and a
        // word of more than 36 bits (the high byte of the last word).
        let start = 1 + before
            .iter()
            .enumerate()
            .filter(|&(_, &c)| c == b'\n')
            .nth(1)
            .unwrap()
            .0;
        let damaged = dir.join("damaged.ckpt");
        let mut bad = before.clone();
        bad[start] ^= 1;
        std::fs::write(&damaged, &bad).unwrap();
        assert!(loaded(&damaged, None).err().unwrap().contains("state hash"));
        let mut big = before.clone();
        *big.last_mut().unwrap() = 0x10;
        std::fs::write(&damaged, &big).unwrap();
        assert!(loaded(&damaged, None).err().unwrap().contains("36 bits"));
        // A checkpoint of another list of the processor state: format 3
        // with the SHA-256 of spec/state.toml before step R2c, whose page
        // table entries had a written bit and a cacheable bit
        // (archive/ucode-core/docs/pl-core.md, decision 33).
        let text = String::from_utf8_lossy(&before[..start]).replace(
            ks10_machine::state::SOURCE_SHA256,
            "1c6fc684efab38ed1a16db532d4e6b302bc76d1d0c418fc8e38b4064bf117a4a",
        );
        let mut old = text.into_bytes();
        old.extend_from_slice(&before[start..]);
        std::fs::write(&damaged, &old).unwrap();
        assert!(
            loaded(&damaged, None)
                .err()
                .unwrap()
                .contains("spec/state.toml")
        );
        // A checkpoint of a halted machine loads halted.
        a.input(Input::Halt).unwrap();
        let halted = dir.join("h.ckpt");
        assert!(cmd(&mut a, &format!("checkpoint save {}", halted.display())).ok);
        assert!(!loaded(&halted, None).unwrap().running);
        std::fs::write(dir.join("a.ckpt.tape0"), [9u8; 4]).unwrap();
        assert!(loaded(&file, None).err().unwrap().contains("changed"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A record of a run from a checkpoint has the load as its first input
    // (with the SHA-256 of the file); its replay loads the checkpoint
    // again and ends with the state of the run.
    #[test]
    fn a_run_from_a_checkpoint_replays() {
        let dir = test_dir("ckpt-rec");
        drop(saved_run(&dir));
        let rec = dir.join("b.rec");
        let mut b = loaded(&dir.join("a.ckpt"), Some(rec.clone())).unwrap();
        for _ in 0..1000 {
            b.m.step().unwrap();
        }
        b.input(Input::Cty(b"z".to_vec())).unwrap();
        for _ in 0..4000 {
            b.m.step().unwrap();
        }
        b.input(Input::Halt).unwrap();
        let (count, hash) = (b.m.count(), state_hash(&b));
        drop(b);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(text.contains("\"path\":\"a.ckpt\""), "{text}");
        assert!(text.contains(&sha256_file(&dir.join("a.ckpt")).unwrap()));
        let mut c = Engine::new(options(None, Some(rec))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        c.serve(&rx);
        assert_eq!((c.m.count(), state_hash(&c)), (count, hash));
        // A load that fails ends the replay.
        let lost = dir.join("lost.rec");
        std::fs::write(
            &lost,
            "{\"count\":0,\"input\":{\"cpu\":\"soft\"}}\n{\"count\":0,\"input\":{\"load\":{\"path\":\"missing.ckpt\"}}}\n{\"count\":0,\"input\":{\"deposit\":{\"space\":\"phys\",\"addr\":512,\"word\":1}}}\n",
        )
        .unwrap();
        let mut d = Engine::new(options(None, Some(lost))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        d.serve(&rx);
        assert_eq!(d.exit, 1);
        assert_eq!(d.m.phys_read(0o1000), Some(W36::ZERO), "no input after it");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // FIPS 180-2, appendix B.1: SHA-256 of "abc".
    #[test]
    fn sha256_of_abc() {
        let dir = std::env::temp_dir().join(format!("neoks10-sha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("abc");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha256_file(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // `cty send --when-quiet` types its text when the CTY output is quiet
    // (QUIET instructions after the last character), and the next text
    // only after the guest took the one before it.
    #[test]
    fn an_answer_waits_for_quiet_output() {
        use ks10_machine::console::QUIET;
        let mut e = Engine::new(options(None, None)).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        e.command(Command::CtyAnswer(b"ab".to_vec(), QUIET), 0, tx.clone());
        e.command(Command::CtyAnswer(b"c".to_vec(), QUIET), 0, tx.clone());
        // A plain send while texts wait comes after them, at once after
        // the one before it.
        e.command(Command::CtySend(b"z".to_vec()), 0, tx.clone());
        assert!(e.m.soft().console.input.is_empty());
        // The batch ends where the output can be quiet, not BATCH later.
        e.m.soft().count = QUIET / 2;
        assert_eq!(e.batch_end(), QUIET);
        e.m.soft().count = QUIET - 1;
        e.answer_tick();
        assert!(e.m.soft().console.input.is_empty());
        e.m.soft().count = QUIET;
        e.answer_tick();
        assert_eq!(
            e.m.soft()
                .console
                .input
                .iter()
                .copied()
                .collect::<Vec<u8>>(),
            b"ab"
        );
        e.answer_tick();
        assert_eq!(e.m.soft().console.input.len(), 2, "c waits for the guest");
        e.m.soft().console.input.clear();
        e.answer_tick();
        assert_eq!(
            e.m.soft()
                .console
                .input
                .iter()
                .copied()
                .collect::<Vec<u8>>(),
            b"cz"
        );
        assert!(e.answers.is_empty());
        // With nothing waiting, a plain send goes at once.
        e.command(Command::CtySend(b"y".to_vec()), 0, tx.clone());
        assert_eq!(
            e.m.soft()
                .console
                .input
                .iter()
                .copied()
                .collect::<Vec<u8>>(),
            b"czy"
        );
        // `--quiet N` waits for N instructions of quiet output.
        e.m.soft().console.input.clear();
        e.command(Command::CtyAnswer(b"d".to_vec(), 3 * QUIET), 0, tx);
        e.m.soft().count = 2 * QUIET + QUIET / 2;
        assert_eq!(e.batch_end(), 3 * QUIET);
        e.m.soft().count = 3 * QUIET - 1;
        e.answer_tick();
        assert!(e.m.soft().console.input.is_empty());
        e.m.soft().count = 3 * QUIET;
        e.answer_tick();
        assert_eq!(
            e.m.soft()
                .console
                .input
                .iter()
                .copied()
                .collect::<Vec<u8>>(),
            b"d"
        );
    }

    // The guest rings the doorbell when the CTY output was quiet for long. A
    // script `send` then waits for the service of the 8080, and the guest
    // must go on in this time.
    #[test]
    fn a_script_send_waits_for_a_late_service() {
        use ks10_machine::console::QUIET;
        let mut e = Engine::new(options(None, None)).unwrap();
        e.script = Some(ScriptRun {
            s: Script::parse("test", "send \"a\"\n").unwrap(),
            from: 0,
            at: 0,
            wait: None,
            startup: false,
        });
        e.m.soft().count = 2 * QUIET;
        let now = e.m.virtual_ns();
        e.m.soft().console.doorbell(now);
        e.script_tick();
        assert!(e.m.soft().console.input.is_empty());
        assert_eq!(e.batch_end(), 2 * QUIET + 1);
    }

    // `--create` makes the image before the attach. The record keeps the
    // flag and no SHA-256, so that a replay on a fresh directory makes
    // the image again. An image that exists, or `--ro`, is refused.
    #[test]
    fn attach_with_create_makes_a_new_image() {
        let dir = std::env::temp_dir().join(format!("neoks10-new-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let tape = dir.join("out.tape");
        let attach = |path: &Path, read_only| Input::Attach {
            kind: Kind::Tape,
            unit: 0,
            path: path.to_path_buf(),
            read_only,
            create: true,
            sha256: None,
        };
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        assert!(a.input(attach(&dir.join("ro.tape"), true)).is_err());
        assert!(!dir.join("ro.tape").exists());
        a.input(attach(&tape, false)).unwrap();
        assert_eq!(std::fs::metadata(&tape).unwrap().len(), 0);
        assert!(a.images[kind_index(Kind::Tape)][0].is_some());
        assert!(
            a.input(attach(&tape, false))
                .unwrap_err()
                .contains("exists")
        );
        a.input(Input::Quit).unwrap();
        drop(a);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(text.contains("\"create\":true"), "{text}");
        assert!(!text.contains("sha256"), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The record has the SHA-256 of a mounted tape. A replay with the same
    // image mounts it; a replay after a change of one byte ends with exit
    // status 1 and does not mount it.
    #[test]
    fn replay_checks_the_image() {
        let dir = std::env::temp_dir().join(format!("neoks10-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let tape = dir.join("t.tape");
        std::fs::write(&tape, [4, 0, 0, 0, 1, 2, 3, 4, 4, 0, 0, 0]).unwrap();
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        a.input(Input::Attach {
            kind: Kind::Tape,
            unit: 0,
            path: tape.clone(),
            read_only: true,
            create: false,
            sha256: None,
        })
        .unwrap();
        a.input(Input::Quit).unwrap();
        drop(a);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(text.contains(&sha256_file(&tape).unwrap()), "{text}");
        let replay = || {
            let mut b = Engine::new(options(None, Some(rec.clone()))).unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<Request>();
            drop(tx);
            b.serve(&rx);
            (b.exit, b.images[1][0].is_some())
        };
        assert_eq!(replay(), (0, true));
        std::fs::write(&tape, [4, 0, 0, 0, 1, 2, 3, 5, 4, 0, 0, 0]).unwrap();
        assert_eq!(replay(), (1, false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The processor and its time setting are the first inputs of the
    // record, and a replay takes them from it. The rate of the software
    // processor is refused after the first instruction and outside 1 to
    // MAX_PER_MS; the processor is refused after another input. Each
    // processor refuses the setting of the other.
    #[test]
    fn the_processor_and_the_rate_are_in_the_record() {
        let dir = test_dir("rate");
        let rec = dir.join("run.rec");
        let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
        a.input(Input::Cpu(cpu::Kind::Soft)).unwrap();
        assert!(a.input(Input::Rate { per_ms: 0 }).is_err());
        assert!(
            a.input(Input::Rate {
                per_ms: MAX_PER_MS + 1
            })
            .is_err()
        );
        assert!(a.input(Input::UcycleNs(Increment::default())).is_err());
        a.input(Input::Rate { per_ms: 300 }).unwrap();
        assert!(a.input(Input::Cpu(cpu::Kind::Uop)).is_err());
        assert_eq!((a.m.kind(), a.m.rate()), (cpu::Kind::Soft, Some(300)));
        a.input(Input::Quit).unwrap();
        drop(a);
        let mut b = Engine::new(options(None, Some(rec.clone()))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        b.serve(&rx);
        assert_eq!(
            (b.exit, b.m.kind(), b.m.rate()),
            (0, cpu::Kind::Soft, Some(300))
        );
        let mut c = Engine::new(options(None, None)).unwrap();
        c.m.step().unwrap();
        assert!(c.input(Input::Rate { per_ms: 2000 }).is_err());
        assert_eq!(c.m.rate(), Some(ks10_machine::INSTRUCTIONS_PER_MS));
        // The model.
        let mut d = Engine::new(options(None, None)).unwrap();
        d.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
        assert!(d.input(Input::Rate { per_ms: 300 }).is_err());
        let inc = Increment::parse("250").unwrap();
        d.input(Input::UcycleNs(inc)).unwrap();
        assert!(d.input(Input::Cpu(cpu::Kind::Soft)).is_err());
        assert_eq!((d.m.ucycle_ns(), d.m.rate()), (Some(inc), None));
        d.m.step().unwrap();
        assert!(d.input(Input::UcycleNs(Increment::default())).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A record of the model has ucycle_ns after the processor
    // (docs/time.md, "Records and checkpoints"). A record of the model
    // without it is refused with a message: it is older than the time
    // base, and its run cannot be repeated. While a run records, the
    // input after the model must be ucycle_ns. A record of the software
    // processor needs none.
    #[test]
    fn a_record_of_the_model_without_ucycle_ns_is_refused() {
        let dir = test_dir("no-ucycle");
        let old = dir.join("old.rec");
        std::fs::write(
            &old,
            "{\"count\":0,\"input\":{\"cpu\":\"uop\"}}\n{\"count\":0,\"input\":\"quit\"}\n",
        )
        .unwrap();
        match Engine::new(options(None, Some(old))) {
            Ok(_) => panic!("a record of the model without ucycle_ns was taken"),
            Err(e) => assert!(e.contains("ucycle_ns") && e.contains("old.rec"), "{e}"),
        }
        let soft = dir.join("soft.rec");
        std::fs::write(
            &soft,
            "{\"count\":0,\"input\":{\"cpu\":\"soft\"}}\n{\"count\":0,\"input\":\"quit\"}\n",
        )
        .unwrap();
        assert!(Engine::new(options(None, Some(soft))).is_ok());
        let new = dir.join("new.rec");
        let mut a = Engine::new(options(Some(new.clone()), None)).unwrap();
        a.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
        assert!(a.input(Input::Quit).is_err());
        a.input(Input::UcycleNs(Increment::default())).unwrap();
        a.input(Input::Quit).unwrap();
        drop(a);
        assert!(Engine::new(options(None, Some(new))).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A run of the model at 250 ns and at 10/3 ns for each microcycle,
    // with keys of the CTY and 1 ms ticks, and its replay: the replay
    // takes the ucycle_ns of the record and ends with the same
    // instruction count, time base and state.
    #[test]
    fn a_record_of_the_model_replays_at_its_ucycle_ns() {
        for t in ["250", "10/3"] {
            let dir = test_dir(&format!("ucycle-{}", t.replace('/', "-")));
            let rec = dir.join("run.rec");
            let inc = Increment::parse(t).unwrap();
            let mut a = Engine::new(options(Some(rec.clone()), None)).unwrap();
            a.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
            a.input(Input::UcycleNs(inc)).unwrap();
            a.input(Input::Deposit {
                space: Space::Phys,
                addr: 0o1000,
                word: 0o254000_001000,
            })
            .unwrap();
            a.input(Input::Start {
                space: Space::Phys,
                addr: 0o1000,
            })
            .unwrap();
            let time1 = |e: &Engine| e.m.machine_state().unwrap().0.time[1].get();
            let ticks_before = time1(&a);
            for _ in 0..3 {
                for _ in 0..4000 {
                    a.m.step().unwrap();
                }
                a.input(Input::Cty(b"x".to_vec())).unwrap();
            }
            for _ in 0..4000 {
                a.m.step().unwrap();
            }
            a.input(Input::Halt).unwrap();
            let (p, _, _, _) = a.m.machine_state().unwrap();
            if t == "250" {
                assert!(time1(&a) > ticks_before, "{t}: no tick");
            }
            assert_ne!(a.m.phys_read(0o32), Some(W36::ZERO), "{t}: a key");
            let hash = state_hash(&a);
            drop(a);
            let text = std::fs::read_to_string(&rec).unwrap();
            let second = text.lines().nth(1).unwrap_or_default();
            assert!(second.contains("ucycle_ns"), "{t}: {text}");
            let mut b = Engine::new(options(None, Some(rec))).unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<Request>();
            drop(tx);
            b.serve(&rx);
            let (q, _, _, _) = b.m.machine_state().unwrap();
            assert_eq!(b.m.ucycle_ns(), Some(inc), "{t}");
            assert_eq!(
                (q.count, q.time_ns, q.time_rem, q.msec, q.msec_rem),
                (p.count, p.time_ns, p.time_rem, p.msec, p.msec_rem),
                "{t}"
            );
            assert_eq!((q.ucycle_q, q.ucycle_r, q.ucycle_d), inc.ns_parts(), "{t}");
            assert_eq!(state_hash(&b), hash, "{t}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    // A checkpoint of the software processor at a rate that does not
    // divide 1 000 000 ns (7000 instructions for each ms, 142 6/7 ns
    // each) loads on the model with a rounded time (docs/time.md,
    // "Records and checkpoints"): `time_ns` is the device time of the
    // software processor, 1000 ns for each instruction; the MSEC counter
    // is the part of the millisecond since its last tick, rounded down to
    // a count of 4.1 MHz; the remainders are 0; the model keeps its
    // ucycle_ns. Its next tick comes when that counter carries.
    #[test]
    fn a_soft_checkpoint_at_any_rate_loads_on_the_model_with_a_rounded_time() {
        use cpu::Kind::{Soft, Uop};
        let dir = test_dir("ckpt-7000");
        let a = saved_run_on(&dir, Soft, Some(Input::Rate { per_ms: 7000 }));
        assert_eq!(a.m.count(), 3000);
        let inc = Increment::parse("250").unwrap();
        let mut b =
            loaded_with(&dir.join("a.ckpt"), Uop, Some(Input::UcycleNs(inc)), None).unwrap();
        let (p, _, _, _) = b.m.machine_state().unwrap();
        // 3000 instructions after the last tick at 0: 3000 × 4096 / 7000 =
        // 1755.4 counts.
        assert_eq!(
            (p.count, p.time_ns, p.time_rem, p.msec, p.msec_rem),
            (3000, 3_000_000, 0, 1755, 0)
        );
        assert_eq!(b.m.ucycle_ns(), Some(inc));
        // 4096 − 1755 = 2341 counts to the tick, 1.025 counts for each event
        // of 250 ns: the tick is in event 2284 (2341 / 1.025 = 2283.9).
        assert_eq!(b.m.uop_ref().time.events_to_tick(), 2284);
        let time1 = |e: &Engine| e.m.machine_state().unwrap().0.time[1].get();
        let before = time1(&b);
        while b.m.uop_ref().time.ns() < 3_000_000 + 2284 * 250 + 20_000 {
            b.m.step().unwrap();
        }
        assert_eq!(time1(&b), before + 0o10000, "one tick");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The model through the engine **[its]**: HALT (simple.42, HALT) puts
    // halt code 1 (ks10.47, HALT/HALT) in location 0 and E as the PC in
    // location 1 (inout.50, HALTED, STOPC). CO (cmds.m80, COCMD) leaves
    // the halt loop, HA (HACMD) halts with code 2 (HALT/CSL), and SI
    // (SICMD) does one instruction.
    #[test]
    fn the_model_halts_and_continues_with_8080_commands() {
        use pdp10::instructions::{AC_OPS, OPS};
        let op = |n: &str| u64::from(OPS.iter().find(|o| o.name == n).unwrap().code) << 27;
        let halt = AC_OPS.iter().find(|o| o.name == "HALT").unwrap();
        let halt = u64::from(halt.code) << 27 | u64::from(halt.ac) << 23;
        let mut e = Engine::new(options(None, None)).unwrap();
        e.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
        for (addr, word) in [
            (0o1000, op("MOVEI") | 1 << 23 | 0o123),
            (0o1001, halt | 0o1002),
            (0o1002, op("JRST") | 0o1002),
        ] {
            e.input(Input::Deposit {
                space: Space::Phys,
                addr,
                word,
            })
            .unwrap();
        }
        e.input(Input::Start {
            space: Space::Phys,
            addr: 0o1000,
        })
        .unwrap();
        e.input(Input::Step(10)).unwrap();
        assert_eq!(e.stopped.as_deref(), Some("halt code 1 at PC 001002"));
        assert_eq!(e.m.ac(1).get(), 0o123);
        assert_eq!(e.m.phys_read(1).map(|w| w.rh().get()), Some(0o1002));
        e.input(Input::Continue).unwrap();
        e.stopped = None;
        e.input(Input::Step(5)).unwrap();
        assert_eq!(e.stopped, None, "JRST 1002 runs");
        assert_eq!(e.m.phys_read(0).map(|w| w.get()), Some(1), "no new halt");
        e.input(Input::Halt).unwrap();
        assert_eq!(e.m.phys_read(0).map(|w| w.get()), Some(2));
        let n = e.m.count();
        e.input(Input::Step(1)).unwrap();
        assert_eq!(e.m.count(), n + 1);
        assert_eq!(e.m.pc().get(), 0o1002);
    }

    // `microcode load` puts a file into the control RAM of the model;
    // `microcode show` and `verify` see it; the record has the file with
    // its SHA-256, and a replay loads it again. The software processor
    // has no control RAM.
    #[test]
    fn the_control_ram_loads_from_a_file_and_replays() {
        use ks10_core_uop::cram::{self, Microword};
        let dir = std::env::temp_dir().join(format!("neoks10-ucode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Engine::new(options(Some(dir.join("run.rec")), None)).unwrap();
        a.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
        a.input(Input::UcycleNs(Increment::default())).unwrap();
        let built_in = cmd(&mut a, "microcode show");
        assert!(
            built_in.ok && built_in.result["its"] == true,
            "{}",
            built_in.text
        );
        // The ITS microcode with a mark at an address that it does not use.
        let mut c = a.m.control_ram().unwrap().to_vec();
        let unused = (0..c.len())
            .find(|k| {
                ks10_core_uop::ucode::CRAM
                    .iter()
                    .all(|w| usize::from(w.0) != *k)
            })
            .unwrap();
        c[unused] = Microword::from_bits(0o7777 << 96);
        let bytes: Vec<u8> = cram::ram_file_of(&c)
            .iter()
            .flat_map(|w| w.get().to_le_bytes())
            .collect();
        let file = dir.join("marked.ram");
        std::fs::write(&file, &bytes).unwrap();
        let r = cmd(&mut a, &format!("microcode load {}", file.display()));
        assert!(r.ok, "{}", r.text);
        assert_eq!(a.m.control_ram().unwrap()[unused], c[unused]);
        let shown = cmd(&mut a, "microcode show");
        assert_eq!(shown.result["source"], file.display().to_string());
        assert_ne!(shown.result["sha256"], built_in.result["sha256"]);
        assert!(cmd(&mut a, &format!("microcode verify {}", file.display())).ok);
        let other = dir.join("its.ram");
        let its: Vec<u8> = cram::ram_file_of(
            Cpu::new(cpu::Kind::Uop, None)
                .unwrap()
                .control_ram()
                .unwrap(),
        )
        .iter()
        .flat_map(|w| w.get().to_le_bytes())
        .collect();
        std::fs::write(&other, its).unwrap();
        let v = cmd(&mut a, &format!("microcode verify {}", other.display()));
        assert!(!v.ok);
        assert_eq!(v.result["differ"], json!([unused]));
        a.input(Input::Quit).unwrap();
        drop(a);
        let text = std::fs::read_to_string(dir.join("run.rec")).unwrap();
        assert!(
            text.contains("\"microcode\"") && text.contains("sha256"),
            "{text}"
        );

        let mut b = Engine::new(options(None, Some(dir.join("run.rec")))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        b.serve(&rx);
        assert_eq!(b.exit, 0);
        assert_eq!(b.m.control_ram().unwrap()[unused], c[unused]);

        let mut s = Engine::new(options(None, None)).unwrap();
        assert!(!cmd(&mut s, &format!("microcode load {}", file.display())).ok);
        assert!(!cmd(&mut s, "microcode show").ok);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The engine with `kind` at PC 1000 of: MOVEI 1,5; MOVEM 1,2000;
    /// MOVE 2,2000; JRST 1003.
    fn debug_program(kind: cpu::Kind) -> Engine {
        use pdp10::instructions::OPS;
        let op = |n: &str| u64::from(OPS.iter().find(|o| o.name == n).unwrap().code) << 27;
        let mut e = Engine::new(options(None, None)).unwrap();
        e.input(Input::Cpu(kind)).unwrap();
        for (addr, word) in [
            (0o1000, op("MOVEI") | 1 << 23 | 5),
            (0o1001, op("MOVEM") | 1 << 23 | 0o2000),
            (0o1002, op("MOVE") | 2 << 23 | 0o2000),
            (0o1003, op("JRST") | 0o1003),
        ] {
            e.input(Input::Deposit {
                space: Space::Phys,
                addr,
                word,
            })
            .unwrap();
        }
        e
    }

    /// A console command, with its reply.
    fn cmd(e: &mut Engine, line: &str) -> Reply {
        let c = crate::cmd::parse(line).unwrap().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        e.command(c, 0, tx);
        rx.try_recv().unwrap().0
    }

    /// Run until the processor stops (no requests can come). A test that
    /// expects another stop sets a stop count as a limit, so that a stop
    /// that does not come fails the test and does not hang it.
    fn run_to_stop(e: &mut Engine) {
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        e.serve(&rx);
    }

    // The stops of the operator on both processors. The expected state
    // follows from the instructions: before MOVE 2,2000 (PC 1002), AC 1
    // and location 2000 are 5 and AC 2 is 0; after it, AC 2 is 5. A watch
    // stops after the instruction that makes the reference; the CTY
    // input word 32 is written by the 8080, a device.
    #[test]
    fn breakpoints_and_watches_stop_both_processors() {
        for kind in [cpu::Kind::Soft, cpu::Kind::Uop] {
            for brk in ["break set exec:1002", "break set phys:1002"] {
                let mut e = debug_program(kind);
                assert!(cmd(&mut e, brk).ok, "{kind:?} {brk}");
                assert!(cmd(&mut e, "cpu stop-at 1000000").ok);
                e.input(Input::Start {
                    space: Space::Phys,
                    addr: 0o1000,
                })
                .unwrap();
                run_to_stop(&mut e);
                assert_eq!(
                    e.stopped.as_deref(),
                    Some("breakpoint at PC 001002"),
                    "{kind:?} {brk}"
                );
                assert_eq!(e.m.pc().get(), 0o1002, "{kind:?} {brk}");
                assert_eq!((e.m.ac(1).get(), e.m.ac(2).get()), (5, 0), "{kind:?} {brk}");
                assert_eq!(e.m.phys_read(0o2000).map(|w| w.get()), Some(5));
                // The step after the stop does MOVE and stops again; the
                // breakpoint does not stop it at once.
                let n = e.m.count();
                assert!(cmd(&mut e, "cpu step 1").ok);
                run_to_stop(&mut e);
                assert_eq!(e.m.count(), n + 1, "{kind:?} {brk}");
                assert_eq!(e.m.ac(2).get(), 5, "{kind:?} {brk}");
                assert_eq!(e.m.pc().get(), 0o1003, "{kind:?} {brk}");
            }
            for (watch, pc, text) in [
                (
                    "watch set 2000 --write",
                    0o1002,
                    "watch: write of 2000 by the instruction at PC 001001",
                ),
                (
                    "watch set 2000 --read",
                    0o1003,
                    "watch: read of 2000 by the instruction at PC 001002",
                ),
            ] {
                let mut e = debug_program(kind);
                assert!(cmd(&mut e, watch).ok);
                assert!(cmd(&mut e, "cpu stop-at 1000000").ok);
                e.input(Input::Start {
                    space: Space::Phys,
                    addr: 0o1000,
                })
                .unwrap();
                run_to_stop(&mut e);
                assert_eq!(e.stopped.as_deref(), Some(text), "{kind:?} {watch}");
                assert_eq!(e.m.pc().get(), pc, "{kind:?} {watch}");
            }
            let mut e = debug_program(kind);
            assert!(cmd(&mut e, "watch set 32 --write").ok);
            assert!(cmd(&mut e, "cpu stop-at 1000000").ok);
            assert!(!cmd(&mut e, "watch set 17").ok, "an AC");
            assert!(!cmd(&mut e, "watch set exec:2000").ok, "a virtual address");
            e.input(Input::Start {
                space: Space::Phys,
                addr: 0o1000,
            })
            .unwrap();
            e.input(Input::Cty(b"x".to_vec())).unwrap();
            run_to_stop(&mut e);
            assert_eq!(
                e.stopped.as_deref(),
                Some("watch: a device wrote 32"),
                "{kind:?}"
            );
            assert_ne!(e.m.phys_read(0o32).map(|w| w.get()), Some(0));
        }
    }

    // A stop count stops before the instruction with that count, and a
    // stop of the operator is not an input of the record.
    #[test]
    fn a_stop_count_stops_and_is_not_recorded() {
        let dir = std::env::temp_dir().join(format!("neoks10-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let mut e = Engine::new(options(Some(rec.clone()), None)).unwrap();
        e.input(Input::Cpu(cpu::Kind::Soft)).unwrap();
        e.input(Input::Start {
            space: Space::Phys,
            addr: 0o1003,
        })
        .unwrap();
        e.m.phys_write(0o1003, W36::wrap(0o254000_001003)).unwrap();
        assert!(cmd(&mut e, "cpu stop-at 100").ok);
        run_to_stop(&mut e);
        assert_eq!(e.stopped.as_deref(), Some("stop at instruction 100"));
        assert_eq!(e.m.count(), 100);
        assert!(!cmd(&mut e, "cpu stop-at 50").ok, "a count that is done");
        assert!(cmd(&mut e, "cpu step 20").ok);
        run_to_stop(&mut e);
        assert_eq!(e.m.count(), 120);
        drop(e);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(
            !text.contains("step") && !text.contains("continue"),
            "{text}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // At 30 instructions for each µs, 30 instructions are 1 µs, and 1 ms
    // is 30000 instructions.
    #[test]
    fn virtual_time_follows_the_rate() {
        assert_eq!(virtual_time(30, 30_000), Duration::from_micros(1));
        assert_eq!(virtual_time(1, 1000), Duration::from_micros(1));
        assert_eq!(instructions_in(Duration::from_millis(1), 30_000), 30_000);
        assert_eq!(instructions_in(Duration::from_micros(3), 1000), 3);
    }

    // A run with the wall clock cannot be repeated: no record, no replay.
    #[test]
    fn normal_has_no_record() {
        let mut o = options(Some(std::env::temp_dir().join("neoks10-never.rec")), None);
        o.pace = Pace::Normal;
        assert!(Engine::new(o).is_err());
        let mut o = options(None, None);
        o.pace = Pace::Normal;
        assert!(Engine::new(o).unwrap().m.soft().wall_clock);
    }

    // In `normal` the model takes the events of the host time into its
    // time base (docs/time.md, "Device time and the wall clock"): no
    // microcycle runs, and the virtual time follows the host.
    #[test]
    fn the_model_takes_the_host_time_in_normal() {
        let mut o = options(None, None);
        o.pace = Pace::Normal;
        let mut e = Engine::new(o).unwrap();
        e.input(Input::Cpu(cpu::Kind::Uop)).unwrap();
        e.input(Input::UcycleNs(Increment::parse("250").unwrap()))
            .unwrap();
        assert!(e.m.uop_ref().wall_clock);
        e.wall_ticks();
        let (ns, cycles) = (e.m.virtual_ns(), e.m.uop_ref().cycles);
        std::thread::sleep(Duration::from_millis(3));
        e.wall_ticks();
        let later = e.m.virtual_ns();
        assert!(later >= ns + 3_000_000 - 250, "{ns} {later}");
        assert_eq!((later - ns) % 250, 0, "whole events of 250 ns");
        assert_eq!(e.m.uop_ref().cycles, cycles);
        assert_eq!(later, e.m.uop_ref().time.ns());
    }

    // After 5 s without ticks (a sleep of the host), the ticks come back
    // one interval at a time: with an interval of 10 ms, 10 ticks for
    // each call, and all 5000 ticks in the end.
    #[test]
    fn normal_catches_up() {
        let mut o = options(None, None);
        o.pace = Pace::Normal;
        let mut e = Engine::new(o).unwrap();
        e.m.soft().timer.period = W36::wrap(10 << 12);
        e.m.soft().timer.ttg = e.m.soft().timer.period;
        e.base.0 = Instant::now() - Duration::from_secs(5);
        e.wall_ticks();
        assert_eq!(e.ticks, 10);
        let mut calls = 1;
        while e.ticks < 5000 {
            e.m.soft().apr.flags = 0;
            e.wall_ticks();
            calls += 1;
        }
        assert_eq!(calls, 500);
        assert_eq!(e.m.soft().timer.time1.get(), 5000 << 12);
    }

    // A Telnet client on line 3 (loopback): the line gets carrier and
    // the data bytes, a second client gets "busy", and the record has the
    // connection and the input.
    #[test]
    fn dz_connection() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("neoks10-dz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let mut e = Engine::new(options(Some(rec.clone()), None)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        e.set_requests(tx.clone());
        e.dz_listen(3, "127.0.0.1:0").unwrap();
        let addr = e.dz[3].listener.as_ref().unwrap().addr;
        let machine = std::thread::spawn(move || {
            e.serve(&rx);
            e
        });
        let mut c = std::net::TcpStream::connect(addr).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 256];
        while !String::from_utf8_lossy(&got).contains("line 3") {
            let n = c.read(&mut buf).unwrap();
            assert!(n > 0);
            got.extend_from_slice(&buf[..n]);
        }
        assert!(got.starts_with(&dz::GREETING));
        c.write_all(&[b'a', 255, 251, 3, b'b', b'\r', b'\n'])
            .unwrap();
        let mut second = std::net::TcpStream::connect(addr).unwrap();
        let mut s = String::new();
        second.read_to_string(&mut s).unwrap();
        assert!(s.contains("line 3 is busy"), "{s}");
        // Wait until the machine thread has the input.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let (rtx, rrx) = std::sync::mpsc::channel();
            tx.send(Request::Command {
                cmd: Command::DzShow,
                from: 0,
                reply: rtx,
            })
            .unwrap();
            let _ = rrx.recv().unwrap();
            let text = std::fs::read_to_string(&rec).unwrap();
            if text.contains("dz_data") || Instant::now() > deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let (rtx, _rrx) = std::sync::mpsc::channel();
        tx.send(Request::Command {
            cmd: Command::Quit,
            from: 0,
            reply: rtx,
        })
        .unwrap();
        let e = machine.join().unwrap();
        let l = &e.m.soft_ref().io.dz.lines[3];
        assert!(l.carrier);
        assert_eq!(l.input.iter().copied().collect::<Vec<u8>>(), b"ab\r");
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(text.contains("{\"dz_connect\":3}"), "{text}");
        assert!(
            text.contains("\"dz_data\":{\"line\":3,\"data\":[97,98,13]}"),
            "{text}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The end of a hold makes the line free for the transmit scanner at
    // the next step, as when the devices ran before each step: the input
    // wakes the devices of the machine (`Machine::wake`).
    #[test]
    fn the_end_of_a_hold_frees_the_line_at_the_next_step() {
        use ks10_machine::devregs::dz11 as d;
        let mut e = Engine::new(options(None, None)).unwrap();
        e.m.soft().mem.set(0o1000, W36::wrap(0o254000_001000)); // JRST 1000
        e.m.soft().pc = pdp10::Half::wrap(0o1000);
        let z = &mut e.m.soft().io.dz;
        z.csr = (d::csr::MSE | d::csr::TIE) as u16;
        z.tcr = 1 << 2;
        z.lines[2].hold = true;
        e.m.step().unwrap();
        let trdy = |e: &Engine| e.m.soft_ref().io.dz.csr & d::csr::TRDY as u16 != 0;
        assert!(!trdy(&e));
        e.input(Input::DzHold { line: 2, on: false }).unwrap();
        e.m.step().unwrap();
        assert!(trdy(&e));
        assert!(e.m.soft().io.dz.tx_irq);
    }

    // Input for a line of the DZ11 comes at the same count, and a checkpoint has the
    // same devices, as in a machine that does each receive poll.
    #[test]
    fn dz_input_without_polls() {
        use ks10_machine::devregs::dz11 as d;
        let dir = test_dir("dz-polls");
        let run = |each_step: bool| {
            let mut e = Engine::new(options(None, None)).unwrap();
            let m = e.m.soft();
            m.devices_each_step = each_step;
            m.wall_clock = true;
            m.mem.set(0o1000, W36::wrap(0o254000_001000)); // JRST 1000
            m.pc = pdp10::Half::wrap(0o1000);
            m.io.dz.csr = d::csr::MSE as u16;
            m.io.dz.lines[2].lpr = d::rbuf::LPR_RXON as u16;
            let mut came = vec![];
            for step in 1..=20_300 {
                if step == 7_400 || step == 12_001 {
                    let data = b"ab".to_vec();
                    e.input(Input::DzData { line: 2, data }).unwrap();
                }
                e.m.step().unwrap();
                if e.m.soft().io.dz.silo.len() > came.len() {
                    came.push(e.m.count());
                }
            }
            let file = dir.join(format!("{each_step}.ckpt"));
            let r = cmd(&mut e, &format!("checkpoint save {}", file.display()));
            assert!(r.ok, "{}", r.text);
            let bytes = std::fs::read(&file).unwrap();
            let header = bytes.split(|&b| b == b'\n').nth(1).unwrap();
            let header: serde_json::Value = serde_json::from_slice(header).unwrap();
            (came, header["devices"]["io"].to_string())
        };
        let (a, b) = (run(true), run(false));
        assert_eq!(a.0.len(), 4, "{:?}", a.0);
        assert_eq!(a, b);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A guest sends a message on the Chaosnet and waits for the answer. The host
    // is a UDP socket. A replay has no socket: the answer comes from the record.
    #[test]
    fn chaosnet_message_and_answer() {
        use ks10_machine::ch11::check_word;
        let dir = test_dir("chaosnet");
        let rec = dir.join("run.rec");
        let host = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        host.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut e = Engine::new(options(Some(rec.clone()), None)).unwrap();
        e.input(Input::ChaosAddress(0o177001)).unwrap();
        // ch11.defs1: CAICSR 764140, CAIWBF +2, CAIRBF +4, CAIXMT +12.
        let program = [
            0o201040_001234, // MOVEI 1,1234
            0o714040_764142, // IOWRI 1,CAIWBF
            0o201040_177003, // MOVEI 1,177003
            0o714040_764142, // IOWRI 1,CAIWBF
            0o710040_764152, // IORDI 1,CAIXMT
            0o710100_764140, // IORDI 2,CAICSR
            0o606100_100000, // TRNN 2,%CARDN
            0o254000_001005, // JRST .-2
            0o710140_764144, // IORDI 3,CAIRBF
            0o254000_001011, // JRST .
        ];
        for (addr, word) in (0o1000..).zip(program) {
            let space = Space::Phys;
            e.input(Input::Deposit { space, addr, word }).unwrap();
        }
        let hosts = BTreeMap::from([(0o177003, host.local_addr().unwrap().to_string())]);
        let refused = e.chaos_open(Some("127.0.0.1:0"), &hosts, false);
        assert!(refused.is_err(), "a run without requests");
        let (tx, rx) = std::sync::mpsc::channel();
        e.set_requests(tx);
        e.chaos_open(Some("127.0.0.1:0"), &hosts, false).unwrap();
        e.input(Input::Start {
            space: Space::Phys,
            addr: 0o1000,
        })
        .unwrap();
        // The transmission takes 1 ms of device time.
        for _ in 0..3000 {
            e.m.step().unwrap();
        }
        e.distribute();
        let mut buf = [0; 100];
        let (n, from) = host.recv_from(&mut buf).unwrap();
        let mut msg = vec![0o1234, 0o177003, 0o177001];
        msg.push(check_word(&msg));
        assert_eq!(chaos::decode(&buf[..n]).unwrap(), msg);
        let mut answer = vec![0o4321, 0o177001, 0o177003];
        answer.push(check_word(&answer));
        host.send_to(&chaos::encode(&answer), from).unwrap();
        let r = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        e.request(r);
        for _ in 0..100 {
            e.m.step().unwrap();
        }
        let r = cmd(&mut e, "chaos show");
        assert!(r.text.contains("address 177001"), "{}", r.text);
        assert!(r.text.contains("1 sent, 0 not sent, 1 received"));
        e.input(Input::Halt).unwrap();
        let end = |e: &mut Engine| (e.m.soft().count, e.m.soft().ac[3].get());
        let want = end(&mut e);
        assert_eq!(want.1, 0o4321);
        drop(e);
        let mut b = Engine::new(options(None, Some(rec))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        b.serve(&rx);
        assert_eq!(end(&mut b), want);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The address of the IMP and the datagrams are in the record: the replay
    // gives the same input to the interface, and opens no socket.
    #[test]
    fn a_datagram_replays() {
        use ks10_machine::devregs::lhdh as l;
        let dir = test_dir("imp");
        let rec = dir.join("run.rec");
        let mut e = Engine::new(options(Some(rec.clone()), None)).unwrap();
        assert_eq!(cmd(&mut e, "imp show").text, "imp: not connected\n");
        let (ip, prefix) = ([10, 0, 2, 15], 24);
        e.input(Input::ImpAddress(Address { ip, prefix })).unwrap();
        // The guest closes the relay and starts an input of 4 words to 400.
        let go = l::ics::HRC | l::ics::SE | l::ics::GO;
        let program = [
            0o201040_040000,      // MOVEI 1,40000: the page 0, valid
            0o714040_763000,      // IOWRI 1,763000
            0o201040_177770,      // MOVEI 1,-10
            0o714040_767606,      // IOWRI 1,%LHIWC
            0o201040_002000,      // MOVEI 1,4*400
            0o714040_767604,      // IOWRI 1,%LHICA
            0o201040_000000 | go, // MOVEI 1,HRC+SE+GO
            0o714040_767600,      // IOWRI 1,%LHICS
            0o254000_001010,      // JRST .
        ];
        for (addr, word) in (0o1000..).zip(program) {
            let space = Space::Phys;
            e.input(Input::Deposit { space, addr, word }).unwrap();
        }
        let (space, addr) = (Space::Phys, 0o1000);
        e.input(Input::Start { space, addr }).unwrap();
        for _ in 0..50 {
            e.m.step().unwrap();
        }
        e.request(Request::Ip(vec![0x45, 1, 2, 3]));
        for _ in 0..50 {
            e.m.step().unwrap();
        }
        let r = cmd(&mut e, "imp show");
        assert!(r.text.contains("the host is 10.0.2.2"), "{}", r.text);
        e.input(Input::Halt).unwrap();
        let end = |e: &mut Engine| (e.m.soft().count, e.m.soft().mem[0o403].get());
        let want = end(&mut e);
        assert_eq!(want.1, 0x4501_0203 << 4);
        drop(e);
        let mut b = Engine::new(options(None, Some(rec))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        b.serve(&rx);
        assert_eq!(end(&mut b), want);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A client that does not read: above HOLD_HIGH bytes the line holds
    // its output, at HOLD_LOW or less it goes on; the record has both.
    #[test]
    fn dz_hold() {
        let dir = std::env::temp_dir().join(format!("neoks10-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("run.rec");
        let mut e = Engine::new(options(Some(rec.clone()), None)).unwrap();
        let (out, orx) = std::sync::mpsc::channel();
        let (reply, rrx) = std::sync::mpsc::channel();
        let pending = Arc::new(AtomicUsize::new(0));
        e.request(Request::DzConnect {
            line: 2,
            peer: "127.0.0.1:1".parse().unwrap(),
            out,
            pending: pending.clone(),
            reply,
        });
        assert!(rrx.recv().unwrap().is_ok());
        e.m.soft().io.dz.lines[2].output = vec![b'x'; HOLD_HIGH];
        e.distribute();
        assert!(
            !e.m.soft().io.dz.lines[2].hold,
            "at HOLD_HIGH the line goes on"
        );
        e.m.soft().io.dz.lines[2].output = vec![b'y'; 10];
        e.distribute();
        assert!(e.m.soft().io.dz.lines[2].hold);
        // The writer has written all but HOLD_LOW + 1 bytes.
        pending.store(HOLD_LOW + 1, Ordering::SeqCst);
        e.distribute();
        assert!(e.m.soft().io.dz.lines[2].hold);
        pending.store(HOLD_LOW, Ordering::SeqCst);
        e.distribute();
        assert!(!e.m.soft().io.dz.lines[2].hold);
        assert_eq!(
            orx.try_iter().map(|b| b.len()).sum::<usize>(),
            HOLD_HIGH + 10
        );
        drop(e);
        let text = std::fs::read_to_string(&rec).unwrap();
        assert!(
            text.contains("{\"dz_hold\":{\"line\":2,\"on\":true}}"),
            "{text}"
        );
        assert!(
            text.contains("{\"dz_hold\":{\"line\":2,\"on\":false}}"),
            "{text}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
