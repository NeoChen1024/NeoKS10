//! The main loop, and the time of the instructions.

use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use super::input::{Input, check_image};
use super::{BATCH, EXPECT_STEPS, Engine, Pace, Request};
use crate::cmd::Command;

/// The virtual time of `n` instructions at `per_ms` instructions for each
/// millisecond (`Timer::per_ms`).
pub(super) fn virtual_time(n: u64, per_ms: u64) -> Duration {
    let ns = u128::from(n) * 1_000_000 / u128::from(per_ms);
    Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
}

/// The instructions in the virtual time `d` (the inverse of
/// [`virtual_time`]).
pub(super) fn instructions_in(d: Duration, per_ms: u64) -> u64 {
    let n = d.as_nanos() * u128::from(per_ms) / 1_000_000;
    u64::try_from(n).unwrap_or(u64::MAX)
}

impl Engine {
    pub(super) fn batch_end(&self) -> u64 {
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
    pub(super) fn wall_ticks(&mut self) {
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

    pub(super) fn next_tick(&self) -> Instant {
        self.base.0 + Duration::from_millis(self.ticks + 1)
    }

    /// The main loop: requests, recorded inputs, instructions. Returns when
    /// a `quit` comes, when all senders are gone, or at the end of a replay
    /// with the processor stopped.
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
