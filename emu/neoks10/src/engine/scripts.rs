//! The scripts and the texts that a client waits for.

use std::path::Path;
use std::sync::mpsc::Sender;

use serde_json::json;

use super::input::Input;
use super::{EXPECT_STEPS, Engine, Reply};
use crate::cmd::Command;
use crate::script::Script;

/// A running script.
pub(super) struct ScriptRun {
    pub(super) s: Script,
    /// The CTY output position after the last match.
    pub(super) from: usize,
    /// The instruction count of the last step.
    pub(super) at: u64,
    /// An expect that waits: text, limit, line.
    pub(super) wait: Option<(Vec<u8>, u64, usize)>,
    /// The script of `run --script`: its failure ends the run. A script
    /// of `script run` only stops, so that the other users go on.
    pub(super) startup: bool,
}

pub(super) struct Expect {
    pub(super) text: Vec<u8>,
    pub(super) from: usize,
    pub(super) until: u64,
    pub(super) reply: Sender<(Reply, usize)>,
}

/// The end of the first match of `pat` in `hay`.
pub(super) fn find(hay: &[u8], pat: &[u8]) -> Option<usize> {
    if pat.is_empty() {
        return Some(0);
    }
    hay.windows(pat.len())
        .position(|w| w.iter().zip(pat).all(|(a, b)| a & 0o177 == *b))
        .map(|k| k + pat.len())
}

impl Engine {
    /// The expects of the clients cannot succeed while the processor
    /// stops: the instruction count does not move.
    pub(super) fn fail_expects(&mut self, why: &str) {
        for e in std::mem::take(&mut self.expects) {
            let _ = e.reply.send((Reply::err(why), e.from));
        }
    }

    /// Answer the expects that have their text or their limit.
    pub(super) fn check_expects(&mut self) {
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
    pub(super) fn load_script(&mut self, path: &str) -> Result<String, String> {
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

    pub(super) fn script_fail(&mut self, line: usize, e: &str) {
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
    pub(super) fn script_tick(&mut self) {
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
    pub(super) fn answer_tick(&mut self) {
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
    pub(super) fn script_match(&mut self, before: usize) -> bool {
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
}
