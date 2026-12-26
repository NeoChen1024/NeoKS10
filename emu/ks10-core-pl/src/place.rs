//! Where the core is: the board, or a Verilator model as a child process.

use std::fs::{File, TryLockError};
use std::path::Path;

use ks10_machine::memory::Region;
use plio::Regs;
use plio::afi::{Afi, Channel};
use plio::board;
use plio::mmio::Mapping;
use plio::regmap::core as map;
use plio::sim::PipeRegs;

/// The registers of the core and the guest memory that it uses.
pub struct Place {
    pub regs: Box<dyn Regs + Send>,
    pub region: Box<dyn Region>,
}

/// The guest memory in a mapping: 8 bytes for each word (docs/memory-word.md).
struct Mapped {
    map: Mapping,
    /// The lock of the PL ([`lock`]), on the board.
    _lock: Option<File>,
}

/// Take the PL for this program. Two programs that use the core at the same
/// time write each other's guest memory and registers. The lock is that of
/// `flock` on `/dev/mem`, so it ends with the program.
fn lock() -> Result<File, String> {
    let e = |e: std::io::Error| format!("/dev/mem: {e}");
    let f = File::open("/dev/mem").map_err(e)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(TryLockError::WouldBlock) => Err("another neoks10 uses the core in the PL".into()),
        Err(TryLockError::Error(x)) => Err(e(x)),
    }
}

impl Region for Mapped {
    fn read(&self, a: usize) -> u64 {
        self.map.read64(8 * a)
    }
    fn write(&mut self, a: usize, w: u64) {
        self.map.write64(8 * a, w);
    }
}

/// The board. The guest memory is the start of the reserved region.
pub fn on_board(words: usize) -> Result<Place, String> {
    let e = |e: board::BoardError| e.to_string();
    let lock = lock()?;
    board::check_pl_ready().map_err(e)?;
    // With 32-bit data on the port, the 64-bit writes of the core can stop the PS
    // (docs/unknowns.md). `plio::afi::plan` tells why this program cannot change it.
    let wide = Afi::open()
        .and_then(|a| Ok(!a.is_32bit(0, Channel::Read)? && !a.is_32bit(0, Channel::Write)?));
    if !wide.map_err(|e| format!("the AFI registers: {e}"))? {
        return Err("the port HP0 has 32-bit data: only a reset of the PS changes it".into());
    }
    let regs = board::RegWindow::open("pl", map::WINDOW_BYTES).map_err(e)?;
    let region = board::Region::open_part(map::HP_BASE.into(), map::HP_SIZE as usize, 0, 8 * words)
        .map_err(e)?;
    Ok(Place {
        regs: Box::new(regs),
        region: Box::new(Mapped {
            map: region.into_mapping(),
            _lock: Some(lock),
        }),
    })
}

/// The model `program`. The guest memory is a file that has no name after the
/// start.
pub fn on_model(program: &Path, words: usize) -> Result<Place, String> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("ks10-core-pl-{}-{n}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let e = |e: std::io::Error| format!("{}: {e}", path.display());
    let file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(e)?;
    let made = (|| {
        file.set_len(8 * words as u64).map_err(e)?;
        let region = Mapping::new(&file, 0, 8 * words).map_err(e)?;
        let (p, m) = (program.to_string_lossy(), path.to_string_lossy());
        let mut regs = PipeRegs::spawn(&p, &[&m]).map_err(|e| format!("{p}: {e}"))?;
        // The answer comes after the model has opened the file.
        regs.read32(map::ID.offset);
        match regs.fault() {
            Some(f) => Err(format!("{p}: {f}")),
            None => Ok(Place {
                regs: Box::new(regs),
                region: Box::new(Mapped {
                    map: region,
                    _lock: None,
                }),
            }),
        }
    })();
    std::fs::remove_file(&path).map_err(e)?;
    made
}
