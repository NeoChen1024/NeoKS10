//! Checkpoint files (docs/checkpoint.md; docs/emulator.md,
//! "Checkpoints").
//!
//! A file has three parts:
//!
//! 1. the line `neoks10 checkpoint`;
//! 2. one line of JSON: the [`Header`];
//! 3. the memory, each word as 8 bytes, least significant first (the
//!    format of a disk image).
//!
//! Each image of the machine is copied next to the file as
//! `FILE.disk0`, `FILE.tape2` and so on; the header has the SHA-256 of
//! each copy. A load never writes a copy: a writable unit gets a working
//! copy `FILE.disk0.run`, made again at each load.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use ks10_machine::console::Console;
use ks10_machine::memory::{ControllerState, Memory};
use ks10_machine::state::{ProcState, SOURCE_SHA256};
use ks10_machine::unibus::Io;
use pdp10::W36;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cpu;
use crate::engine::{Kind, sha256_file};

const MAGIC: &str = "neoks10 checkpoint";

/// The version of the file format. It changes when the header or the
/// state of a device changes its form; a change of spec/state.toml
/// changes `state_spec`. Format 3: the device times of the console and
/// the devices are in ns of `time_ns` (docs/time.md, "Records and
/// checkpoints").
pub const FORMAT: u32 = 3;

/// An image of the machine at the point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Medium {
    pub kind: Kind,
    pub unit: usize,
    pub read_only: bool,
    /// The file name of the copy, in the directory of the checkpoint.
    pub file: String,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub format: u32,
    /// The SHA-256 of spec/state.toml.
    pub state_spec: String,
    /// The processor that made the checkpoint.
    pub cpu: cpu::Kind,
    /// The processor runs at the point (not stopped by a halt or by the
    /// operator).
    pub running: bool,
    /// The state hash of spec/state.toml, 16 hexadecimal digits.
    pub state_hash: String,
    pub memory_words: usize,
    pub processor: ProcState,
    /// `console`, `io` and `memory`: the state of the console, of the
    /// devices and of the memory controller.
    pub devices: Value,
    pub media: Vec<Medium>,
}

/// A checkpoint as read from its file.
pub struct Checkpoint {
    pub header: Header,
    pub mem: Vec<W36>,
    pub controller: ControllerState,
    pub console: Console,
    pub io: Io,
}

pub fn hash_text(h: u64) -> String {
    format!("{h:016x}")
}

fn copy_name(file: &Path, kind: Kind, unit: usize) -> PathBuf {
    let k = match kind {
        Kind::Disk => "disk",
        Kind::Tape => "tape",
    };
    let mut s = file.as_os_str().to_owned();
    s.push(format!(".{k}{unit}"));
    PathBuf::from(s)
}

fn io_err(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

/// The state that `save` writes.
pub struct Save<'a> {
    pub cpu: cpu::Kind,
    pub running: bool,
    pub processor: ProcState,
    pub mem: &'a Memory,
    pub console: &'a Console,
    pub io: &'a Io,
    /// The images: kind, unit, path, read only.
    pub images: Vec<(Kind, usize, &'a Path, bool)>,
}

/// Write the checkpoint `file` and the copies of the images. No file is
/// written over. Returns the state hash.
pub fn save(file: &Path, s: &Save) -> Result<u64, String> {
    let mut targets = vec![file.to_path_buf()];
    targets.extend(s.images.iter().map(|&(k, u, _, _)| copy_name(file, k, u)));
    if let Some(t) = targets.iter().find(|t| t.exists()) {
        return Err(format!("{}: the file exists", t.display()));
    }
    let mut media = Vec::new();
    for &(kind, unit, path, read_only) in &s.images {
        let copy = copy_name(file, kind, unit);
        std::fs::copy(path, &copy)
            .map_err(|e| format!("{} to {}: {e}", path.display(), copy.display()))?;
        media.push(Medium {
            kind,
            unit,
            read_only,
            file: copy
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            sha256: sha256_file(&copy)?,
        });
    }
    let hash = s.processor.hash(&s.mem.data());
    let devices = serde_json::json!({
        "console": serde_json::to_value(s.console).map_err(|e| e.to_string())?,
        "io": serde_json::to_value(s.io).map_err(|e| e.to_string())?,
        "memory": serde_json::to_value(s.mem.controller_state()).map_err(|e| e.to_string())?,
    });
    let header = Header {
        format: FORMAT,
        state_spec: SOURCE_SHA256.into(),
        cpu: s.cpu,
        running: s.running,
        state_hash: hash_text(hash),
        memory_words: s.mem.len(),
        processor: s.processor.clone(),
        devices,
        media,
    };
    let f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(io_err(file))?;
    let mut w = BufWriter::new(f);
    let line = serde_json::to_string(&header).map_err(|e| e.to_string())?;
    writeln!(w, "{MAGIC}").map_err(io_err(file))?;
    writeln!(w, "{line}").map_err(io_err(file))?;
    for x in s.mem.data().iter() {
        w.write_all(&x.get().to_le_bytes()).map_err(io_err(file))?;
    }
    w.flush().map_err(io_err(file))?;
    Ok(hash)
}

/// Read the checkpoint `file` and check its form, its state hash and the
/// SHA-256 of the copies of the images.
pub fn read(file: &Path) -> Result<Checkpoint, String> {
    let bad = |what: &str| format!("{}: {what}", file.display());
    let mut r = BufReader::new(File::open(file).map_err(io_err(file))?);
    let mut line = String::new();
    r.read_line(&mut line).map_err(io_err(file))?;
    if line.trim_end() != MAGIC {
        return Err(bad("not a checkpoint of neoks10"));
    }
    line.clear();
    r.read_line(&mut line).map_err(io_err(file))?;
    let v: Value = serde_json::from_str(&line).map_err(|e| bad(&e.to_string()))?;
    if v.get("format").and_then(Value::as_u64) != Some(u64::from(FORMAT)) {
        return Err(bad(&format!(
            "format {}; this neoks10 reads format {FORMAT}",
            v.get("format").unwrap_or(&Value::Null)
        )));
    }
    if v.get("state_spec").and_then(Value::as_str) != Some(SOURCE_SHA256) {
        return Err(bad(
            "the list of the processor state (spec/state.toml) differs; make the checkpoint again from its recipe",
        ));
    }
    let header: Header = serde_json::from_value(v).map_err(|e| bad(&e.to_string()))?;
    let mut bytes = Vec::new();
    r.read_to_end(&mut bytes).map_err(io_err(file))?;
    if bytes.len() != header.memory_words * 8 {
        return Err(bad(&format!(
            "{} bytes of memory; the header has {} words",
            bytes.len(),
            header.memory_words
        )));
    }
    let mut mem = Vec::with_capacity(header.memory_words);
    for c in bytes.as_chunks::<8>().0 {
        let x = u64::from_le_bytes(*c);
        if x > W36::MASK {
            return Err(bad(&format!(
                "memory word {}: more than 36 bits",
                mem.len()
            )));
        }
        mem.push(W36::wrap(x));
    }
    if hash_text(header.processor.hash(&mem)) != header.state_hash {
        return Err(bad("the state hash differs: the file is damaged"));
    }
    let dev = |k: &str| header.devices.get(k).cloned().unwrap_or(Value::Null);
    let console: Console =
        serde_json::from_value(dev("console")).map_err(|e| bad(&format!("console: {e}")))?;
    let io: Io = serde_json::from_value(dev("io")).map_err(|e| bad(&format!("devices: {e}")))?;
    let controller: ControllerState = serde_json::from_value(dev("memory"))
        .map_err(|e| bad(&format!("memory controller: {e}")))?;
    let dir = file.parent().unwrap_or(Path::new(""));
    for m in &header.media {
        let p = dir.join(&m.file);
        if Path::new(&m.file).file_name() != Some(m.file.as_ref()) {
            return Err(bad(&format!("{}: not a file name", m.file)));
        }
        let have = sha256_file(&p)?;
        if have != m.sha256 {
            return Err(format!(
                "{}: the copy of the image changed (SHA-256 {have}, the checkpoint has {})",
                p.display(),
                m.sha256
            ));
        }
    }
    Ok(Checkpoint {
        header,
        mem,
        controller,
        console,
        io,
    })
}

/// Open the image of a medium of the checkpoint `file`: the copy for a
/// read-only unit, a new working copy for a writable unit. Returns the
/// path and the open file.
pub fn open_medium(file: &Path, m: &Medium) -> Result<(PathBuf, File), String> {
    let copy = file.parent().unwrap_or(Path::new("")).join(&m.file);
    let path = if m.read_only {
        copy
    } else {
        let mut s = copy.as_os_str().to_owned();
        s.push(".run");
        let run = PathBuf::from(s);
        std::fs::copy(&copy, &run)
            .map_err(|e| format!("{} to {}: {e}", copy.display(), run.display()))?;
        run
    };
    let f = OpenOptions::new()
        .read(true)
        .write(!m.read_only)
        .open(&path)
        .map_err(io_err(&path))?;
    Ok((path, f))
}
