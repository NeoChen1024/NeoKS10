//! `ks10-perf`: the clocks for each instruction of candidate pipelines, on
//! a workload of ITS (docs/perf-model.md).
//!
//! Usage: `ks10-perf DISK COPY`. The program copies the disk image DISK of
//! the ITS build to COPY and does the workload of `make mips` on
//! `ks10-core-soft`: it boots ITS, logs in and assembles STINK with MIDAS.
//! Then MacLisp adds sines of square roots, and the FORTRAN programs of
//! `tests/perf/` run, which the compiler F40 of the image compiles. It
//! prints one report for each part. The passes of the idle loop are not in
//! the counts.

mod cache;
mod operands;
mod pipe;
mod trace;

use std::collections::{BTreeMap, VecDeque};

use ks10_core_soft::Machine;
use ks10_machine::boot;
use ks10_machine::console::Script;
use pdp10::instructions as ins;

use cache::Cache;
use operands::{Class, Kind};
use pipe::{
    ALONE, Branch, CAUSES, COSTS, Config, EIGHT, FIVE, Lane, Misses, Pairs, Pipe, SEVEN, SIX,
    on_the_ps,
};
use trace::{Fetch, Insn, Tracer};

const LIMIT: u64 = 400_000_000;

/// The instructions between two characters of the script. ITS echoes a character
/// before the program reads it, and drops the next ones if its buffer is full. So at
/// the full speed of the CTY, a program that is busy loses a part of the text.
const TYPE_GAP: u64 = 5000;

const fn config(name: &'static str, shape: pipe::Shape, branch: Branch) -> Config {
    Config {
        name,
        shape,
        bypass: true,
        early: false,
        branch,
        shared_port: true,
        pairs: Pairs::None,
    }
}

/// `c` with the early results.
const fn early(c: Config) -> Config {
    Config { early: true, ..c }
}

/// `c` with the early results and two instructions in each clock. With two
/// ports, a write does not stop a read.
const fn two(ports: usize, aligned: bool, c: Config) -> Config {
    Config {
        early: true,
        shared_port: ports == 1,
        pairs: Pairs::Two {
            ports,
            aligned,
            over_skip: false,
            lane: Lane::Full,
        },
        ..c
    }
}

/// `c`, a candidate with pairs and a table, with pairs over a skip.
const fn over_skip(c: Config) -> Config {
    Config {
        pairs: Pairs::Two {
            ports: 2,
            aligned: false,
            over_skip: true,
            lane: Lane::Full,
        },
        ..c
    }
}

/// The core of step P7 ([docs/core.md]): the table, no early results, and a
/// write that does not stop a read. `pairs` gives its second lane.
const fn core(name: &'static str, pairs: Pairs) -> Config {
    Config {
        shared_port: false,
        pairs,
        ..config(name, SIX, Branch::Table)
    }
}

const fn lane(ports: usize, over_skip: bool, lane: Lane) -> Pairs {
    Pairs::Two {
        ports,
        aligned: false,
        over_skip,
        lane,
    }
}

/// The candidates: first one function after the other on the shape of 7
/// stages, then the shapes.
const CONFIGS: [Config; 34] = [
    Config {
        bypass: false,
        ..config("a no bypass, wait at a branch", SEVEN, Branch::Wait)
    },
    config("b = a + bypass", SEVEN, Branch::Wait),
    config("c = b + fetch of PC+1", SEVEN, Branch::Static),
    config("d = c + past a skipped jump", SEVEN, Branch::Past),
    config("e = d + backward, return stack", SEVEN, Branch::Stack),
    config("f = e + target table", SEVEN, Branch::Table),
    early(config("g = e + early results", SEVEN, Branch::Stack)),
    early(config("h = f + early results", SEVEN, Branch::Table)),
    Config {
        shared_port: false,
        ..early(config("i = h + write port", SEVEN, Branch::Table))
    },
    early(config("g, 5 stages", FIVE, Branch::Stack)),
    early(config("h, 5 stages", FIVE, Branch::Table)),
    early(config("form 2, 6 stages", SIX, Branch::Static)),
    early(config("form 3, 6 stages", SIX, Branch::Past)),
    early(config("g, 6 stages", SIX, Branch::Stack)),
    early(config("h, 6 stages", SIX, Branch::Table)),
    early(config("h, 8 stages", EIGHT, Branch::Table)),
    two(
        1,
        true,
        config("g, pairs, 1 port, even", SIX, Branch::Stack),
    ),
    two(1, false, config("g, pairs, 1 port", SIX, Branch::Stack)),
    two(
        1,
        true,
        config("h, pairs, 1 port, even", SIX, Branch::Table),
    ),
    two(1, false, config("h, pairs, 1 port", SIX, Branch::Table)),
    two(
        2,
        true,
        config("h, pairs, 2 ports, even", SIX, Branch::Table),
    ),
    two(2, false, config("h, pairs, 2 ports", SIX, Branch::Table)),
    two(2, false, config("h, pairs, 2 ports", FIVE, Branch::Table)),
    two(2, false, config("h, pairs, 2 ports", SEVEN, Branch::Table)),
    Config {
        shared_port: false,
        ..early(config("h, write port", SIX, Branch::Table))
    },
    over_skip(two(
        2,
        false,
        config("h, pairs over a skip", FIVE, Branch::Table),
    )),
    over_skip(two(
        2,
        false,
        config("h, pairs over a skip", SIX, Branch::Table),
    )),
    core("core", Pairs::None),
    Config {
        early: true,
        ..core("core, early results", Pairs::None)
    },
    core("core, test second", lane(1, false, Lane::TestsSecond)),
    core("core, one test", lane(1, false, Lane::Tests)),
    core("core, one test, over a skip", lane(1, true, Lane::Tests)),
    core("core, any, 1 reference", lane(1, true, Lane::Full)),
    core("core, any, 2 references", lane(2, true, Lane::Full)),
];

#[derive(Default)]
struct Counts {
    instructions: u64,
    names: BTreeMap<u16, u64>,
    classes: BTreeMap<Class, u64>,
    fetch_ac: u64,
    fetch_memory: u64,
    reads: u64,
    writes: u64,
    fetch_misses: u64,
    read_misses: u64,
    refills: u64,
    indexed: u64,
    indirect: u64,
    skips: [u64; 2],
    skip_jumps: [u64; 2],
    jumps: [u64; 2],
    direct: u64,
    indirect_jumps: u64,
    returns: u64,
    /// The distance to the writer of an address register: 1 to 4.
    distance: [u64; 4],
    ps: u64,
}

struct Model {
    cache: Cache,
    pipes: Vec<Pipe>,
    counts: Counts,
    /// The number of the last instruction that wrote each AC.
    writer: [u64; 16],
}

impl Model {
    fn insn(&mut self, i: &Insn) {
        let n = &mut self.counts;
        let mut m = Misses::default();
        n.instructions += 1;
        *n.names.entry(i.op).or_default() += 1;
        *n.classes.entry(i.ops.class).or_default() += 1;
        match i.fetch {
            Fetch::Memory(a) => {
                n.fetch_memory += 1;
                m.fetch = self.cache.read(a);
                n.fetch_misses += u64::from(m.fetch);
            }
            Fetch::Ac(_) => n.fetch_ac += 1,
            Fetch::Execute => {}
        }
        for &(a, write) in &i.refs {
            if write {
                n.writes += 1;
            } else {
                n.reads += 1;
                m.data += u32::from(self.cache.read(a));
            }
        }
        n.read_misses += u64::from(m.data);
        n.refills += u64::from(i.refills);
        n.indexed += u64::from(i.index != 0);
        n.indirect += u64::from(i.passes > 0 && i.ops.class != Class::Byte);
        match i.ops.kind {
            Kind::Skip => {
                n.skips[usize::from(i.taken)] += 1;
                n.skip_jumps[usize::from(i.taken)] += u64::from(i.jump_after);
            }
            Kind::CondJump => n.jumps[usize::from(i.taken)] += 1,
            Kind::Jump if i.direct => n.direct += 1,
            Kind::Jump => n.indirect_jumps += 1,
            Kind::Return => n.returns += 1,
            _ => {}
        }
        n.ps += u64::from(on_the_ps(i));
        let needs = i.index | i.ops.address;
        let near = (0..16)
            .filter(|k| needs >> k & 1 != 0)
            .map(|k| n.instructions - self.writer[k])
            .min();
        if let Some(d @ 1..=4) = near {
            n.distance[d as usize - 1] += 1;
        }
        for k in 0..16 {
            if i.ops.write >> k & 1 != 0 {
                self.writer[k] = n.instructions;
            }
        }
        for p in &mut self.pipes {
            p.insn(i, m);
        }
    }

    fn clear(&mut self) {
        self.counts = Counts::default();
        self.writer = [0; 16];
        self.pipes.iter_mut().for_each(Pipe::clear);
    }

    fn report(&self, title: &str) {
        let n = &self.counts;
        let all = n.instructions as f64;
        let of = |x: u64| 100.0 * x as f64 / all;
        println!("\n== {title}: {} instructions\n", n.instructions);
        let mut names: Vec<_> = n.names.iter().collect();
        names.sort_by_key(|x| std::cmp::Reverse(*x.1));
        print!("Opcodes:");
        for (op, k) in names.iter().take(40) {
            let name = match (**op, ins::OPS[usize::from(**op)].name) {
                (0, _) => "(exception)".to_string(),
                (x, "") => format!("{x:03o}"),
                (_, s) => s.to_string(),
            };
            print!(" {name} {:.2}", of(**k));
        }
        print!("\nClasses:");
        for c in Class::ALL {
            let k = n.classes.get(&c).copied().unwrap_or(0);
            print!(" {c:?} {:.3}", of(k));
        }
        println!(
            "\nFor each instruction: fetches {:.3} (in the ACs {:.3}), reads {:.3}, writes {:.3}",
            (n.fetch_memory + n.fetch_ac) as f64 / all,
            n.fetch_ac as f64 / all,
            n.reads as f64 / all,
            n.writes as f64 / all
        );
        println!(
            "Misses: fetch {}, read {}: {:.3} % of the reads, {:.5} for each instruction; refills {}",
            n.fetch_misses,
            n.read_misses,
            100.0 * (n.fetch_misses + n.read_misses) as f64 / (n.fetch_memory + n.reads) as f64,
            (n.fetch_misses + n.read_misses) as f64 / all,
            n.refills
        );
        println!(
            "Address: indexed {:.2} %, indirect {:.2} %; writer of an address AC at 1..4: {:.2} {:.2} {:.2} {:.2} %",
            of(n.indexed),
            of(n.indirect),
            of(n.distance[0]),
            of(n.distance[1]),
            of(n.distance[2]),
            of(n.distance[3])
        );
        println!(
            "PC: skip no {:.2} yes {:.2} % (a jump after it: {:.2} {:.2}); conditional jump no {:.2} yes {:.2} %; jump direct {:.2}, other {:.2} %; POPJ {:.2} %",
            of(n.skips[0]),
            of(n.skips[1]),
            of(n.skip_jumps[0]),
            of(n.skip_jumps[1]),
            of(n.jumps[0]),
            of(n.jumps[1]),
            of(n.direct),
            of(n.indirect_jumps),
            of(n.returns)
        );
        println!(
            "Work of the PS: {} instructions, {:.4} %; {} of them rare instructions, the others I/O",
            n.ps,
            of(n.ps),
            n.classes.get(&Class::Escape).copied().unwrap_or(0)
        );
        print!("\n{:<34} {:<18} {:>6}", "Configuration", "Stages", "CPI");
        for c in CAUSES {
            print!(" {:>9}", format!("{c:?}"));
        }
        println!(
            " {:>6} {:>6} {:>6} {:>7}",
            "MIPS", "PS 160", "1000", "Paired"
        );
        for p in &self.pipes {
            let k = p.instructions as f64;
            let cpi = p.total() as f64 / k;
            print!(
                "{:<34} {:<18} {cpi:>6.3}",
                p.config.name, p.config.shape.name
            );
            for c in CAUSES {
                print!(" {:>9.3}", p.clocks[c as usize] as f64 / k);
            }
            let ps = |clocks: f64| 100.0 / (cpi + clocks * n.ps as f64 / k);
            println!(
                " {:>6.1} {:>6.1} {:>6.1} {:>6.1}%",
                100.0 / cpi,
                ps(160.0),
                ps(1000.0),
                of(p.paired)
            );
        }
        print!("\n{:<34} {:<18}", "The second place is empty, %", "Stages");
        for c in ALONE {
            print!(" {:>10}", format!("{c:?}"));
        }
        println!();
        for p in self.pipes.iter().filter(|p| p.paired > 0) {
            print!("{:<34} {:<18}", p.config.name, p.config.shape.name);
            for c in ALONE {
                print!(" {:>10.1}", of(p.alone[c as usize]));
            }
            println!();
        }
    }
}

/// The numeric programs: the name of the file and of the program, and the
/// source.
const FORTRAN: [(&str, &str); 4] = [
    ("lin", include_str!("../../../tests/perf/lin.f4")),
    ("dlin", include_str!("../../../tests/perf/dlin.f4")),
    ("fft", include_str!("../../../tests/perf/fft.f4")),
    ("orbit", include_str!("../../../tests/perf/orbit.f4")),
];

/// Type a file with TECO, in pieces of at most 16 characters. Each piece
/// waits for the echo of the piece before it: ITS drops the characters that
/// come too early. The text has no tabs: their echo is spaces.
fn file(script: &mut Script, name: &str, text: &str) {
    script.answer("*", ":teco\r");
    script.answer("&", "i");
    let mut prompt = "i";
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        while !rest.is_empty() {
            let (piece, r) = rest.split_at(rest.len().min(16));
            script.answer(prompt, &piece.replace('\n', "\r"));
            prompt = piece.trim_end_matches('\n');
            if prompt.len() < piece.len() {
                prompt = "\n";
            }
            rest = r;
        }
    }
    script.answer(prompt, "\x1b\x1b");
    script.answer(
        "&",
        &format!("etdsk:decsys;{name}\x1beihpefdsk:decsys;{name}\x1b\x1b"),
    );
    script.answer("&", "\x1a");
    script.answer(")   ", ":kill\r");
}

/// Compile, load and run each program of [`FORTRAN`].
fn fortran(script: &mut Script) {
    file(
        script,
        "funct mac",
        include_str!("../../../tests/perf/funct.mac"),
    );
    script.answer("*", ":cwd decsys\r");
    script.answer("*", ":macro\r");
    script.answer("*", "funct=funct\r");
    script.answer("CORE USED", "\x03");
    script.answer("*", ":kill\r");
    for (name, text) in FORTRAN {
        file(script, &format!("{name} f4"), text);
        script.answer("*", ":dec sys:f40\r");
        script.answer("s:f40\r\n*", &format!("{name}={name}\r"));
        script.answer("CORE USED", "\x1a");
        script.answer(")   ", ":kill\r");
        script.answer("*", ":dec sys:loader\r");
        script.answer("s:loader\r\n*", &format!("{name},funct,sys:forlib/l/e/g\r"));
        script.answer("EXIT", ":kill\r");
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, disk, copy] = args.as_slice() else {
        return Err("usage: ks10-perf DISK COPY".into());
    };
    std::fs::copy(disk, copy).map_err(|e| format!("{disk} to {copy}: {e}"))?;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(copy)
        .map_err(|e| format!("{copy}: {e}"))?;
    let mut m = Machine::new();
    m.io.disk.attach(0, f, false);
    boot::boot_disk(&mut m, 0).map_err(|e| format!("BT: {e:?}"))?;
    m.debug.log_refs(true);
    m.mem.log_device_writes(true);

    // The answers of tests/mips/mips.script.
    let mut script = Script::default();
    script.answer("DSKDMP", "its\r");
    script.answer("\r", "\x1bg");
    script.answer("DELRNM", "\x1a");
    script.answer("Fair", ":login neoks\r");
    script.answer("LOGIN  NEOKS", ":midas sys1;ts stink_sysen2;stink\r");
    // Floating point: the sum of the sines of 1024 square roots in MacLisp
    // (its numbers are octal), and then a text that the echo does not have.
    script.answer(":KILL", ":lisp\r");
    script.answer("Alloc?", "n\r");
    script.answer(
        "*",
        "(do ((i 1 (1+ i)) (s 0.0 (+$ s (sin (sqrt (float i)))))) \
         ((> i 2000) (print s) (princ (* 111 1001))))\r",
    );
    script.answer("111111", "(quit)\r");
    fortran(&mut script);
    let mut tracer = Tracer::default();
    let mut model = Model {
        cache: Cache::default(),
        pipes: CONFIGS.iter().map(|&c| Pipe::new(c, COSTS)).collect(),
        counts: Counts::default(),
        writer: [0; 16],
    };
    let (mut seen, mut idle) = (0, 0u64);
    // The characters that are not typed yet, and the count for the next one.
    let (mut text, mut next_key) = (VecDeque::new(), 0);
    // Each part of the workload with the text that ends it. A part without a
    // title has no report: the compiler and the loader.
    let mut phases = vec![
        ("Boot to the login".to_string(), "LOGIN  NEOKS".to_string()),
        ("MIDAS assembles STINK".into(), ":KILL".into()),
        ("MacLisp, sines and square roots".into(), "111111".into()),
    ];
    for (name, _) in FORTRAN {
        let name = name.to_uppercase();
        phases.push((String::new(), format!("\nBEGIN {name}")));
        phases.push((format!("FORTRAN, {name}"), format!("\nDONE {name}")));
    }
    loop {
        if m.count >= LIMIT {
            let out = &m.console.output;
            let tail = String::from_utf8_lossy(&out[out.len().saturating_sub(300)..]);
            return Err(format!("no end after {LIMIT} instructions: {tail:?}"));
        }
        script.tick(m.count, &mut m.console);
        text.append(&mut m.console.input);
        if m.count >= next_key
            && let Some(c) = text.pop_front()
        {
            m.console.input.push_back(c);
            next_key = m.count + TYPE_GAP;
            m.wake();
        }
        if m.console.output.len() > seen {
            seen = m.console.output.len();
            let text: String = m
                .console
                .output
                .iter()
                .map(|c| char::from(c & 0o177))
                .collect();
            while let Some((title, end)) = phases.first()
                && text.contains(end.as_str())
            {
                if !title.is_empty() {
                    model.report(title);
                }
                model.clear();
                phases.remove(0);
            }
            if phases.is_empty() {
                break;
            }
        }
        if m.idle() {
            let key = if text.is_empty() { u64::MAX } else { next_key };
            let limit = script.due(&m.console).unwrap_or(u64::MAX).min(key);
            let start = m.count;
            m.step_idle(limit).map_err(|e| format!("{e:?}"))?;
            idle += m.count - start;
            if let Some(r) = &mut m.debug.refs {
                r.clear();
            }
        } else {
            tracer
                .step(&mut m, |i| model.insn(i))
                .map_err(|e| format!("{e:?}"))?;
        }
        for a in tracer.device_writes.drain(..) {
            model.cache.invalidate(a);
        }
    }
    let _ = std::fs::remove_file(copy);
    println!(
        "\nThe end of the CTY output: {:?}",
        m.console.output[m.console.output.len().saturating_sub(120)..]
            .iter()
            .map(|c| char::from(c & 0o177))
            .collect::<String>()
    );
    let c = &tracer.checks;
    println!(
        "\n{} steps, {idle} of them in the idle loop. Decoder against processor: {} compared, {} AC and {} memory differences",
        m.count, c.compared, c.ac, c.mem
    );
    for (op, (text, k)) in &c.cases {
        println!("  {op:03o} {} {k}: {text}", ins::OPS[usize::from(*op)].name);
    }
    if c.ac + c.mem > 0 {
        return Err("the decoder does not agree with the processor".into());
    }
    Ok(())
}
