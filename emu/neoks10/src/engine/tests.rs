//! The tests of the engine.

use std::collections::BTreeMap;
use std::time::Duration;

use ks10_machine::imp::Address;
use ks10_machine::time::Increment;
use pdp10::W36;

use super::lines::{HOLD_HIGH, HOLD_LOW};
use super::run::{instructions_in, virtual_time};
use super::*;
use crate::cmd::Space;
use crate::dz;
use crate::script::Script;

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
    let mut b = loaded_with(&dir.join("a.ckpt"), Uop, Some(Input::UcycleNs(inc)), None).unwrap();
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
