//! The samples of the front panel (docs/front-panel.md, "On the host").
//!
//! The machine thread takes a sample between two instructions, about one
//! each millisecond, and only reads the machine for it. It sends the share
//! of time of each lamp to the connections about 60 times a second. A
//! connection that is too slow loses frames; the machine does not wait.
//! Without a connection there are no samples.

use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::{Duration, Instant};

use ks10_core_soft::flags::Flags;
use ks10_core_soft::pager;
use ks10_machine::memory::Memory;
use ks10_machine::state::ProcState;
use ks10_machine::unibus::Io;
use ks10_panel::table::{self, LAMPS};
use ks10_panel::{Meter, Sample, Shares, Signal};
use pdp10::{Half, W36};

use crate::cpu;
use crate::engine::Engine;

/// The time between two samples: a random one from the first to the second.
const SAMPLE_US: (u64, u64) = (700, 1300);
/// The time between two frames.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// A lamp of a device is on for this time after its last work, so that one
/// short command shows.
const DEVICE_ON: Duration = Duration::from_millis(40);
/// The longest chain of indirect words that a sample follows.
const INDIRECT_WORDS: usize = 8;

pub struct Panel {
    clients: Vec<SyncSender<Shares>>,
    meter: Meter,
    /// The last sample. The lamps have this state from `since` on.
    last: Sample,
    since: Instant,
    next_sample: Instant,
    next_frame: Instant,
    /// The state of the generator of the random times.
    random: u64,
    /// The last work of the device of each lamp.
    work: [Option<Instant>; LAMPS],
    /// The numbers of the last commands: 8 drives, the tape formatter.
    serials: [u32; 9],
}

impl Default for Panel {
    fn default() -> Self {
        let now = Instant::now();
        Panel {
            clients: Vec::new(),
            meter: Meter::default(),
            last: Sample::default(),
            since: now,
            next_sample: now,
            next_frame: now,
            random: 0x9e37_79b9_7f4a_7c15,
            work: [None; LAMPS],
            serials: [0; 9],
        }
    }
}

impl Panel {
    /// Send the frames to `s` from now on.
    pub fn connect(&mut self, s: SyncSender<Shares>) {
        if self.clients.is_empty() {
            *self = Panel::default();
        }
        self.clients.push(s);
    }

    /// Lamp `k` of a device signal: the device did something.
    pub fn note(&mut self, s: Signal, k: usize) {
        if !self.clients.is_empty() {
            self.work[s.first + k] = Some(Instant::now());
        }
    }

    /// The time to the next sample; the longest time without a connection.
    pub fn to_sample(&self) -> Duration {
        if self.clients.is_empty() {
            return Duration::MAX;
        }
        self.next_sample.saturating_duration_since(Instant::now())
    }

    /// The commands that the drives and the tape did since the last sample.
    fn note_commands(&mut self, io: &Io) {
        let drive = |k: usize| io.disk.drives[k].as_ref().map_or(0, |d| d.serial);
        for k in 0..9 {
            let n = if k < 8 { drive(k) } else { io.tape.serial };
            // The first sample has only the numbers.
            if std::mem::replace(&mut self.serials[k], n) != n && self.last != Sample::default() {
                match k {
                    8 => self.note(table::TAPE, 0),
                    _ => self.note(table::DISK, k),
                }
            }
        }
        if io.tape.slaves.iter().any(|s| s.rewinding) {
            self.note(table::TAPE, 1);
        }
    }

    /// The lamps have the state `s` from `now` on.
    fn sample(&mut self, mut s: Sample, now: Instant) {
        for d in [
            table::DISK,
            table::TAPE,
            table::LINES,
            table::CHAOS,
            table::IMP,
        ] {
            let on = (d.first..d.first + d.count).fold(0, |v, n| {
                let on = self.work[n].is_some_and(|t| now.duration_since(t) < DEVICE_ON);
                v << 1 | u64::from(on)
            });
            s.set(d, on);
        }
        self.meter.add(&self.last, now - self.since);
        (self.last, self.since) = (s, now);
        // xorshift64
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        let (a, b) = SAMPLE_US;
        self.next_sample = now + Duration::from_micros(a + self.random % (b - a + 1));
        if now >= self.next_frame {
            self.next_frame = (self.next_frame + FRAME).max(now);
            let f = self.meter.take();
            self.clients
                .retain(|c| !matches!(c.try_send(f), Err(TrySendError::Disconnected(_))));
        }
    }
}

impl Engine {
    /// Take a sample if it is due, or in any case with `force`.
    pub(crate) fn panel_tick(&mut self, force: bool) {
        if self.panel.clients.is_empty() {
            return;
        }
        let now = Instant::now();
        if !force && now < self.panel.next_sample {
            return;
        }
        self.m.look();
        let mut s = Sample::default();
        // The model has no complete state between two microinstructions of
        // an instruction, for example at a stop there: the lamps stay.
        match self.m.machine_state() {
            Ok((p, mem, _, io)) => {
                processor(&mut s, &p, mem, io.requests());
                self.panel.note_commands(io);
            }
            Err(_) => s = self.panel.last,
        }
        let halt = self.stopped.as_deref().map(cpu::is_halt);
        s.set(
            table::STOP,
            match halt {
                Some(true) if !self.running => 0b10,
                Some(false) if !self.running => 0b01,
                _ => 0,
            },
        );
        s.set(table::RUN, u64::from(self.running));
        s.set(table::POWER, 1);
        self.panel.sample(s, now);
    }
}

/// The lamps of the processor: its state before the instruction at the PC.
/// `bus` is the mask of the PI levels that the adapters request.
fn processor(s: &mut Sample, p: &ProcState, mem: &Memory, bus: u8) {
    let f = p.flags.get() as u32;
    let user = f & Flags::USER != 0;
    let flags = [
        Flags::AROV,
        Flags::CRY0,
        Flags::CRY1,
        Flags::FOV,
        Flags::FXU,
        Flags::NODIV,
        Flags::FPD,
        Flags::USERIO,
        Flags::TRAP2,
        Flags::TRAP1,
    ];
    let bits = flags.iter().fold(0, |v, b| v << 1 | u64::from(f & b != 0));
    let block = p.ubr.field(6, 8);
    s.set(table::FLAGS, bits);
    s.set(table::MODE, if user { 0b01 } else { 0b10 });
    s.set(table::APR_FLAGS, p.apr_flags.into());
    s.set(table::AC_BLOCK, block);
    s.set(table::PAGING, p.paging.into());
    s.set(table::PI_ON, p.pi_on.into());
    s.set(table::PI_ACTIVE, p.pi_active.into());
    s.set(table::PI_IN_PROGRESS, p.pi_in_progress.into());
    s.set(table::PI_REQUEST, p.pi_requested.into());
    s.set(table::BUS_PI_REQUEST, bus.into());
    s.set(
        table::PI_OK,
        u64::from(p.pi_in_progress | p.pi_requested | bus == 0),
    );
    s.set(table::PC, p.pc.get());

    let ac = |k: u64| p.ac.get((16 * block + k) as usize).copied();
    let read = |a: Half| -> Option<W36> {
        if a.get() < 16 {
            return ac(a.get());
        }
        let phys = if p.paging {
            pager::walk(&p.dbr, mem, a, user)?
        } else {
            a.get() as u32
        };
        mem.get(phys as usize)
    };
    let Some(word) = read(p.pc) else { return };
    s.set(table::INSTRUCTION, word.field(0, 8));
    s.set(table::ACCUMULATOR, word.field(9, 12));
    s.set(table::INDIRECT, word.field(13, 13));
    s.set(table::INDEX, word.field(14, 17));
    let address = |w: W36| {
        let x = w.field(14, 17);
        let x = if x == 0 {
            0
        } else {
            ac(x).map_or(0, |w| w.rh().get())
        };
        Half::wrap(w.rh().get() + x)
    };
    let (mut e, mut w) = (address(word), word);
    for _ in 0..INDIRECT_WORDS {
        if w.field(13, 13) == 0 {
            break;
        }
        let Some(next) = read(e) else { break };
        (w, e) = (next, address(next));
    }
    s.set(table::ADDRESS, e.get());
    s.set(table::MEMORY_DATA, read(e).map_or(0, W36::get));
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, sync_channel};

    use ks10_panel::table::*;

    use super::*;
    use crate::cmd::Space;
    use crate::engine::{Input, Options, Pace, Request};

    fn engine(kind: cpu::Kind, program: &[(u32, u64)]) -> Engine {
        let mut e = Engine::new(Options {
            pace: Pace::Fast,
            idle: true,
            record: None,
            replay: None,
            replay_on: None,
            pl_model: None,
        })
        .unwrap();
        e.input(Input::Cpu(kind)).unwrap();
        for &(addr, word) in program {
            let space = Space::Phys;
            e.input(Input::Deposit { space, addr, word }).unwrap();
        }
        let (space, addr) = (Space::Phys, 0o1000);
        e.input(Input::Start { space, addr }).unwrap();
        e
    }

    fn connect(e: &mut Engine) -> Receiver<Shares> {
        let (tx, rx) = sync_channel(4);
        e.panel.connect(tx);
        rx
    }

    /// MOVEI 2,5; MOVE 3,@100(2); JRST 4,1002 with 105/ 200 and
    /// 200/ 123456,,765432.
    const PROGRAM: [(u32, u64); 5] = [
        (0o1000, 0o201100_000005),
        (0o1001, 0o200162_000100),
        (0o1002, 0o254200_001002),
        (0o105, 0o200),
        (0o200, 0o123456_765432),
    ];

    // The values are those of the program, worked out by hand.
    #[test]
    fn a_sample_shows_the_instruction_at_the_pc() {
        for kind in [cpu::Kind::Soft, cpu::Kind::Uop] {
            let mut e = engine(kind, &PROGRAM);
            let _rx = connect(&mut e);
            e.m.step().unwrap();
            e.panel_tick(true);
            let s = e.panel.last;
            let got = [
                PC,
                INSTRUCTION,
                ACCUMULATOR,
                INDIRECT,
                INDEX,
                ADDRESS,
                MEMORY_DATA,
            ];
            assert_eq!(
                got.map(|x| s.get(x)),
                [0o1001, 0o200, 3, 1, 2, 0o200, 0o123456_765432],
                "{}",
                kind.name()
            );
            let got = [RUN, STOP, POWER, MODE, PAGING, PI_ON, PI_OK, DISK];
            assert_eq!(
                got.map(|x| s.get(x)),
                [1, 0, 1, 0b10, 0, 0, 1, 0],
                "{}",
                kind.name()
            );
        }
    }

    #[test]
    fn a_halt_instruction_lights_stop_prog() {
        let mut e = engine(cpu::Kind::Soft, &PROGRAM);
        let _rx = connect(&mut e);
        let (tx, requests) = std::sync::mpsc::channel::<Request>();
        drop(tx);
        // Returns at the halt: no sender is left.
        e.serve(&requests);
        e.panel_tick(true);
        assert_eq!((e.panel.last.get(STOP), e.panel.last.get(RUN)), (0b10, 0));
    }

    // The panel only reads: the state of the machine is the same with it.
    // Its lamps show work of a device, and a connection that does not read
    // does not hold the machine.
    #[test]
    fn the_panel_does_not_change_the_machine() {
        let program = [(0o1000, 0o350000_002000), (0o1001, 0o254000_001000)];
        for kind in [cpu::Kind::Soft, cpu::Kind::Uop] {
            let run = |panel: bool| {
                let mut e = engine(kind, &program);
                let rx = panel.then(|| connect(&mut e));
                for k in 0..200 {
                    for _ in 0..50 {
                        e.m.step().unwrap();
                    }
                    if k == 100 {
                        e.input(Input::Cty(b"x".to_vec())).unwrap();
                    }
                    e.panel.next_frame = Instant::now();
                    e.panel_tick(true);
                    if panel && k == 100 {
                        assert_ne!(e.panel.last.get(LINES) & 0o400, 0, "the CTY lamp");
                    }
                }
                if let Some(rx) = rx {
                    assert_eq!(rx.try_iter().count(), 4, "the frames that fit");
                    drop(rx);
                    e.panel.next_frame = Instant::now();
                    e.panel_tick(true);
                    assert!(e.panel.clients.is_empty(), "the connection ended");
                }
                e.report()
            };
            assert_eq!(run(false), run(true), "{}", kind.name());
        }
    }
}
