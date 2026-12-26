//! The machine thread (docs/emulator.md, "Threads and determinism").
//!
//! One thread owns the `Machine`. The terminal, the control socket and
//! the scripts send requests through a channel; the thread does them
//! between two instructions. Each request that changes the guest is an
//! `Input`: it gets the instruction count at which the guest sees it, and
//! `--record` writes it. A replay feeds the recorded inputs at the same
//! counts, so it repeats the run without the terminal or the socket.

mod debug;
mod input;
mod lines;
mod run;
mod scripts;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, SyncSender};
use std::time::Instant;

use ks10_panel::Shares;
use ks10_panel::table::{CHAOS, IMP, LINES};
use serde_json::{Value, json};

use crate::cmd::{Command, Units};
use crate::cpu::{self, Cpu};
use crate::nat::Nat;
use crate::panel::Panel;
use crate::{chaos, checkpoint};

use debug::BUILT_IN;
pub use input::{Input, Kind, sha256_file};
use input::{Stamped, check_model_time, kind_index};
use lines::{Conn, DzLine};
use scripts::{Expect, ScriptRun, find};

/// The instructions between two looks at the requests.
const BATCH: u64 = 10_000;

/// The default limit of `expect`, in instructions.
pub const EXPECT_STEPS: u64 = 1_000_000_000;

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

    fn note_stop(&mut self, t: String) {
        self.running = false;
        self.notice(format!("neoks10: processor stopped: {t}"));
        self.stopped = Some(t);
        self.fail_expects("expect: the processor stopped");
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

    /// Send new CTY output to the subscribers.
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

    /// The instructions that the processor did in this run, and the idle passes
    /// of them that the engine did at once (`Machine::step_idle`).
    pub fn counts(&self) -> (u64, u64) {
        (self.m.count() - self.first_count, self.skipped)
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
