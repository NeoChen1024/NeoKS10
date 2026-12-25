//! The state of the processor that the core and `ks10-core-soft` give each other:
//! the words of the memory STATE of `spec/regmap.toml`.

use ks10_core_soft::Machine;
use ks10_core_soft::apr::{Apr, Pi};
use ks10_core_soft::flags::Flags;
use ks10_core_soft::machine::context_word;
use pdp10::{Half, W36};

/// The number of the word ST_PC, after the 8 AC blocks. The flags are the next
/// one.
pub const PC: usize = 128;
/// The first word of the executive state (ST_UBR).
pub const SYS: usize = 130;
/// The requests of the devices (ST_BUS), the last word.
pub const BUS: usize = 140;
/// A write clears the page table of the core (ST_SWEEP).
pub const SWEEP: usize = 141;

/// The state of the processor, without the page table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub acs: [[W36; 16]; 8],
    pub pc: Half,
    /// The left half of the PC word.
    pub flags: u32,
    /// The words from ST_UBR to ST_BUS of rtl/core/pdp10_pkg.sv.
    pub sys: [W36; 11],
}

impl State {
    pub fn of(m: &Machine) -> State {
        let mut acs = m.blocks;
        acs[usize::from(m.cur_block)] = m.ac;
        let [d1, d2, d3, d4] = m.dbr;
        let bus = W36::wrap(u64::from(m.io.requests()));
        State {
            acs,
            pc: m.pc,
            flags: m.flags.0 & Flags::ALL,
            sys: [
                // The core keeps the bits that RDUBR gives.
                context_word(m),
                m.ebr,
                d1,
                d2,
                d3,
                d4,
                m.apr.word(),
                m.pi.word(),
                m.pcst,
                m.timer.quan,
                bus,
            ],
        }
    }

    /// Give a processor this state: what the PS does at a stop. The page table
    /// is empty after it.
    pub fn put(&self, m: &mut Machine) {
        self.put_sys(m);
        for b in 0..8 {
            self.put_block(m, b);
        }
        self.put_pc(m);
        m.pager.clear_all();
    }

    pub fn put_pc(&self, m: &mut Machine) {
        m.pc = self.pc;
        m.flags = Flags(self.flags);
    }

    /// Set the ACs of block `b`.
    pub fn put_block(&self, m: &mut Machine, b: usize) {
        if b == usize::from(m.cur_block) {
            m.ac = self.acs[b];
        } else {
            m.blocks[b] = self.acs[b];
        }
    }

    /// Set the executive state. The ACs stay in their blocks.
    pub fn put_sys(&self, m: &mut Machine) {
        let word = |k: usize| self.sys[k];
        (m.ubr, m.ebr) = (word(0), word(1));
        m.load_ac_blocks();
        m.paging = m.ebr.bit(13);
        m.dbr.copy_from_slice(&self.sys[2..6]);
        m.apr = Apr {
            enabled: word(6).field(6, 13) as u8,
            flags: word(6).field(24, 31) as u8,
            level: word(6).field(33, 35) as u8,
        };
        m.pi = Pi {
            on: word(7).bit(28),
            active: word(7).field(29, 35) as u8,
            requested: word(7).field(11, 17) as u8,
            in_progress: word(7).field(21, 27) as u8,
        };
        m.pcst = word(8);
        m.timer.quan = word(9);
    }

    /// Set word `k`.
    pub fn set(&mut self, k: usize, w: W36) {
        match k {
            0..PC => self.acs[k / 16][k % 16] = w,
            PC => self.pc = w.rh(),
            129 => self.flags = (w.get() >> 18) as u32,
            _ => self.sys[k - SYS] = w,
        }
    }

    /// Each word, in the order of its number.
    pub fn words(&self) -> impl Iterator<Item = W36> {
        let acs = self.acs.into_iter().flatten();
        let two = [
            W36::wrap(self.pc.get()),
            W36::wrap(u64::from(self.flags) << 18),
        ];
        acs.chain(two).chain(self.sys)
    }

    /// The values that differ, for a message.
    pub fn differences(&self, other: &State) -> String {
        const NAMES: [&str; 13] = [
            "PC", "flags", "UBR", "EBR", "DBR1", "DBR2", "DBR3", "DBR4", "APR", "PI", "PCST",
            "quantum", "bus",
        ];
        let pairs = self.words().zip(other.words()).enumerate();
        pairs
            .filter(|(_, (a, b))| a != b)
            .map(|(k, (a, b))| {
                let name = match k.checked_sub(128) {
                    Some(n) => NAMES[n].to_string(),
                    None => format!("AC {:o} of block {}", k % 16, k / 16),
                };
                format!("{name} {}, {}", a.halves_text(), b.halves_text())
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}
