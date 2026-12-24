//! The devices on the PS side of a session (docs/pl-core.md, decisions 6,
//! 34 and 39): the answers to the I/O cycles of the core, with the code
//! that `neoks10` uses at a stop of the core, `ks10_machine::bus`.
//!
//! The PS has its own adapters and devices (`Io`) and its own memory
//! status register, as on the board: they start at the power on of the
//! core, and they reset at each master reset, as those of the model do
//! (`Machine::ctrl_master_reset`). So the answers of the PS follow the
//! answers of the model only through the same I/O cycles at the same
//! device times; a session compares both.
//!
//! The device time of an answer is STOP_TIME of the stop (decision 43):
//! the time of the microcycle of the I/O cycle, `Machine::now` of the
//! model at its `bus::read` or `bus::write`.
//!
//! The memory of the PS is a copy for the devices until step R3: it has
//! the memory status register for the answers, and the communication
//! words that the stop service reads from GUEST
//! ([`crate::service`]).

use ks10_machine::bus::{self, ConsoleRegister, ReadCycle};
use ks10_machine::memory::Memory;
use ks10_machine::unibus::Io;
use pdp10::W36;

/// An I/O cycle of the core that waits for the PS (IO_REQUEST and
/// IO_DATA of spec/regmap.toml).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// The bus address: the controller in bits 18 to 21.
    pub address: u32,
    /// VMA I/O BYTE.
    pub byte: bool,
    /// The PI level of a WRU or vector cycle; 0 otherwise.
    pub level: u8,
    pub write: bool,
    pub wru: bool,
    pub vector: bool,
    /// The word of a write.
    pub data: W36,
}

/// The answer of the PS (IO_REPLY): the word and whether it sets I/O
/// LATCH. `answered` is false if no controller answered a read, WRU or
/// vector cycle; for a write it is whether a controller took the word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reply {
    pub word: W36,
    pub latch: bool,
    pub answered: bool,
}

/// The devices and the console register of the PS.
pub struct PsBus {
    pub io: Io,
    pub memory: Memory,
    pub console: ConsoleRegister,
}

impl PsBus {
    /// The PS at the power on of the core: `words` words of memory.
    pub fn new(words: usize) -> Self {
        PsBus {
            io: Io::default(),
            memory: Memory::new(words),
            console: ConsoleRegister::default(),
        }
    }

    /// The bus RESET of the master reset (decision 37): the adapters, the
    /// devices and the memory controller.
    pub fn master_reset(&mut self) {
        self.io.reset(&mut self.memory);
    }

    /// The answer to `r` at device time `now` (STOP_TIME). An error is a
    /// cycle that the model does not cover (`bus::Unmodelled`).
    pub fn answer(&mut self, r: &Request, now: u64) -> Result<Reply, String> {
        if r.write {
            let taken = bus::write(
                &mut self.io,
                &mut self.memory,
                r.address,
                r.data.get(),
                r.byte,
                now,
            );
            return Ok(Reply {
                word: W36::ZERO,
                latch: taken,
                answered: taken,
            });
        }
        let cycle = if r.wru {
            ReadCycle::Wru { level: r.level }
        } else if r.vector {
            ReadCycle::Vector {
                address: r.address,
                level: r.level,
            }
        } else {
            ReadCycle::Read {
                address: r.address,
                byte: r.byte,
            }
        };
        match bus::read(&mut self.io, &self.memory, self.console, cycle, now) {
            Ok(Some(a)) => Ok(Reply {
                word: a.word,
                latch: a.sets_latch,
                answered: true,
            }),
            Ok(None) => Ok(Reply {
                word: W36::ZERO,
                latch: false,
                answered: false,
            }),
            Err(bus::Unmodelled(t)) => Err(t.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ks10_machine::devregs::{memctl, uba};

    fn read(address: u32) -> Request {
        Request {
            address,
            byte: false,
            level: 0,
            write: false,
            wru: false,
            vector: false,
            data: W36::ZERO,
        }
    }

    // The status register of adapter 3 takes a write and reads back PIH and
    // PIL (spec/devices.toml, `STA`); both set I/O LATCH. A register with
    // no device gives no answer, and a write there is not taken.
    #[test]
    fn adapter_answers_and_no_device() {
        let mut ps = PsBus::new(0o1000);
        let sta = 3 << 18 | uba::STA;
        let w = Request {
            write: true,
            data: W36::wrap(0o13),
            ..read(sta)
        };
        assert_eq!(
            ps.answer(&w, 0),
            Ok(Reply {
                word: W36::ZERO,
                latch: true,
                answered: true
            })
        );
        let r = ps.answer(&read(sta), 0).unwrap();
        assert_eq!((r.word.get(), r.latch, r.answered), (0o13, true, true));
        let none = ps.answer(&read(3 << 18 | 0o100), 0).unwrap();
        assert!(!none.answered && !none.latch);
        let w = Request {
            write: true,
            ..read(3 << 18 | 0o100)
        };
        assert!(!ps.answer(&w, 0).unwrap().latch);
    }

    // The memory status register is on the PS (decision 39): the master
    // reset turns ECC on (EK-OKS10-TM-002 figure 5-30, bit 4).
    #[test]
    fn memory_status_register_and_master_reset() {
        let mut ps = PsBus::new(0o1000);
        let off = Request {
            write: true,
            data: W36::wrap(1),
            ..read(memctl::STATUS)
        };
        assert!(ps.answer(&off, 0).unwrap().latch);
        let ena = memctl::status::ENA;
        assert_eq!(
            ps.answer(&read(memctl::STATUS), 0).unwrap().word.get() & ena,
            0
        );
        ps.master_reset();
        assert_eq!(
            ps.answer(&read(memctl::STATUS), 0).unwrap().word.get() & ena,
            ena
        );
    }

    // A WRU cycle with no request on the level: the word 0, which does not
    // set I/O LATCH (decision 34). A vector cycle with no request: no answer.
    #[test]
    fn wru_and_vector_without_requests() {
        let mut ps = PsBus::new(0o1000);
        let wru = Request {
            wru: true,
            level: 1,
            ..read(0)
        };
        assert_eq!(
            ps.answer(&wru, 0),
            Ok(Reply {
                word: W36::ZERO,
                latch: false,
                answered: true
            })
        );
        let vector = Request {
            vector: true,
            level: 1,
            ..read(3 << 18)
        };
        assert!(!ps.answer(&vector, 0).unwrap().answered);
    }
}
