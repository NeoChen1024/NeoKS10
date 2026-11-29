//! The answers of the KS10 bus to the I/O cycles of the processor, with
//! their times in microcycles (docs/microcode-model.md, "I/O cycles";
//! docs/pl-core.md, decision 6).
//!
//! The microcode-level model and the run of the core in the PL use these
//! functions: the model at its I/O cycles, and `neoks10` at a stop of the
//! core for an I/O cycle. Thus the times are in one place.

use pdp10::W36;

use crate::devregs::memctl;
use crate::memory::Memory;
use crate::unibus::{Io, Reply};

/// The microcycles from the command/address of an I/O cycle to the end of
/// I/O BUSY of a Unibus adapter, for a read (then I/O DATA CYCLE) and for
/// a write **[estimate]**: the emulated devices complete at once, and the
/// microcode waits for any time up to its limits (inout, IOWAIT).
pub const UBA_BUSY_CYCLES: u32 = 4;

/// The microcycles from the command/address of a console read to its data
/// cycle: "two cycles after the command/address" **[manual]**
/// (EK-OKS10-TM-002 5.3.6), taken as microcycles.
pub const CONSOLE_DATA_CYCLES: u32 = 2;

/// The microcycles from the command/address of a read of the memory
/// status register to its data cycle **[estimate]**: the memory controller
/// sends the word with I/O DATA CYCLE and no I/O BUSY (EK-OKS10-TM-002
/// 5.7.8); the time is taken as that of the console.
pub const MEMORY_STATUS_CYCLES: u32 = 2;

/// The register address bit that the console decodes for a read of its
/// instruction register: R DATA 19 (M8616-0-CSL4 rev C, E90, E106).
pub const CONSOLE_REGISTER_BIT: u32 = 0o200000;

/// An I/O cycle of the processor that reads a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadCycle {
    /// An I/O read of the bus address `address` (controller in bits 18 to
    /// 21), a byte read if `byte`.
    Read { address: u32, byte: bool },
    /// A WRU cycle for PI level `level` (1 to 7).
    Wru { level: u8 },
    /// A vector cycle for PI level `level` to the controller of the bus
    /// address `address`.
    Vector { address: u32, level: u8 },
}

/// The console instruction register as the bus sees it (docs/pl-core.md,
/// decision 10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsoleRegister {
    /// The word of I/O address 0,,200000.
    pub data: W36,
    /// The console answers with I/O DATA CYCLE, not DATA CYCLE.
    pub io_data_cycle: bool,
}

/// The answer of a controller to a read cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The word.
    pub word: W36,
    /// The microcycles in which the controller asserts I/O BUSY. 0: the
    /// cycle does not change I/O BUSY.
    pub busy: u32,
    /// The microcycles from the command/address to the data cycle. `None`:
    /// no data cycle; the word is on the data lines at once (a WRU cycle).
    pub data_at: Option<u32>,
    /// The data cycle is an I/O DATA CYCLE.
    pub io_data_cycle: bool,
}

impl Answer {
    /// The answer of a Unibus adapter: I/O BUSY, then the word with I/O
    /// DATA CYCLE (EK-OKS10-TM-002 5.3.6, 5.9.5).
    fn adapter(v: u64) -> Self {
        Answer {
            word: W36::wrap(v),
            busy: UBA_BUSY_CYCLES,
            data_at: Some(UBA_BUSY_CYCLES + 1),
            io_data_cycle: true,
        }
    }
}

/// A read cycle that the model does not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmodelled(pub &'static str);

/// The answer to a read cycle at device time `now`. `Ok(None)`: no
/// controller answers. The controller does its part of the cycle now (for
/// example, a device drops its request at a vector cycle).
pub fn read(
    io: &mut Io,
    memory: &Memory,
    console: ConsoleRegister,
    cycle: ReadCycle,
    now: u64,
) -> Result<Option<Answer>, Unmodelled> {
    match cycle {
        // The adapters answer on the data lines in the second cycle; there
        // is no data cycle and no I/O BUSY (EK-OKS10-TM-002 5.3.7, 5.6.2).
        ReadCycle::Wru { level } => Ok(Some(Answer {
            word: W36::wrap(io.wru(level)),
            busy: 0,
            data_at: None,
            io_data_cycle: false,
        })),
        // The adapter asserts I/O BUSY and sends the vector with I/O DATA
        // CYCLE (EK-OKS10-TM-002 5.9.6).
        ReadCycle::Vector { address, level } => Ok(io
            .vector(address >> 18, level)
            .map(|v| Answer::adapter(u64::from(v)))),
        ReadCycle::Read { address, byte } => {
            if address >> 18 == 0 {
                if address == memctl::STATUS {
                    return Ok(Some(Answer {
                        word: W36::wrap(memory.status().read()),
                        busy: 0,
                        data_at: Some(MEMORY_STATUS_CYCLES),
                        io_data_cycle: true,
                    }));
                }
                if address & CONSOLE_REGISTER_BIT == 0 {
                    return Err(Unmodelled(
                        "I/O read of controller 0 other than the console and memory status registers",
                    ));
                }
                return Ok(Some(Answer {
                    word: console.data,
                    busy: 0,
                    data_at: Some(CONSOLE_DATA_CYCLES),
                    io_data_cycle: console.io_data_cycle,
                }));
            }
            // For an address with no device the adapter does not answer
            // (docs/unknowns.md).
            Ok(match io.read_cycle(memory, address, byte, now) {
                Reply::Value(v) => Some(Answer::adapter(v)),
                Reply::NoDevice => None,
            })
        }
    }
}

/// An I/O write cycle at device time `now`. Returns the microcycles of I/O
/// BUSY after the data cycle: `UBA_BUSY_CYCLES` if a controller took the
/// word, 0 if not (EK-OKS10-TM-002 5.3.6).
pub fn write(
    io: &mut Io,
    memory: &mut Memory,
    address: u32,
    value: u64,
    byte: bool,
    now: u64,
) -> u32 {
    if io.write_cycle(memory, now, address, value, byte) {
        UBA_BUSY_CYCLES
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MEMORY_WORDS;

    fn setup() -> (Io, Memory) {
        (Io::default(), Memory::new(MEMORY_WORDS))
    }

    #[test]
    fn the_console_register_answers_after_two_microcycles() {
        let (mut io, mem) = setup();
        let c = ConsoleRegister {
            data: W36::wrap(0o123),
            io_data_cycle: false,
        };
        let a = read(
            &mut io,
            &mem,
            c,
            ReadCycle::Read {
                address: 0o200000,
                byte: false,
            },
            0,
        );
        assert_eq!(
            a,
            Ok(Some(Answer {
                word: W36::wrap(0o123),
                busy: 0,
                data_at: Some(2),
                io_data_cycle: false
            }))
        );
    }

    #[test]
    fn the_memory_status_register_answers_with_io_data_cycle() {
        let (mut io, mem) = setup();
        let a = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Read {
                address: memctl::STATUS,
                byte: false,
            },
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a.word.get(), mem.status().read());
        assert_eq!((a.busy, a.data_at, a.io_data_cycle), (0, Some(2), true));
    }

    #[test]
    fn controller_0_has_no_other_register() {
        let (mut io, mem) = setup();
        let a = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Read {
                address: 0o1234,
                byte: false,
            },
            0,
        );
        assert!(a.is_err());
    }

    #[test]
    fn an_adapter_asserts_io_busy_then_sends_the_word() {
        let (mut io, mem) = setup();
        // The status register of adapter 1 (UBA1 763100) exists.
        let a = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Read {
                address: 0o1_763100,
                byte: false,
            },
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!((a.busy, a.data_at, a.io_data_cycle), (4, Some(5), true));
        // No device at this address of adapter 3.
        let none = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Read {
                address: 0o3_000000,
                byte: false,
            },
            0,
        );
        assert_eq!(none, Ok(None));
    }

    #[test]
    fn a_wru_cycle_has_no_data_cycle_and_no_io_busy() {
        let (mut io, mem) = setup();
        let a = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Wru { level: 1 },
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!((a.word, a.busy, a.data_at), (W36::ZERO, 0, None));
        // No device requests: no vector.
        let v = read(
            &mut io,
            &mem,
            ConsoleRegister::default(),
            ReadCycle::Vector {
                address: 0o1_000000,
                level: 1,
            },
            0,
        );
        assert_eq!(v, Ok(None));
    }

    // The disk RH11 on adapter 1 requests on BR 6, which the adapter
    // gives to its PIH level, and its vector is 254 **[its]** (rh11.defs48,
    // PHVEC). The vector cycle goes to the controller of bits 18 to 21 of
    // the address.
    #[test]
    fn a_vector_cycle_goes_to_the_controller_of_the_address() {
        let (mut io, mut mem) = setup();
        let sta = 0o1_000000 | crate::devregs::uba::STA;
        write(
            &mut io,
            &mut mem,
            sta,
            1 << crate::devregs::uba::sta::PIH_LSB,
            false,
            0,
        );
        io.disk.irq = true;
        let c = ConsoleRegister::default();
        let wru = read(&mut io, &mem, c, ReadCycle::Wru { level: 1 }, 0)
            .unwrap()
            .unwrap();
        assert_eq!(wru.word.get(), 1 << (17 - 1), "WRU: adapter 1");
        let other = read(
            &mut io,
            &mem,
            c,
            ReadCycle::Vector {
                address: 0o3_000000,
                level: 1,
            },
            0,
        );
        assert_eq!(other, Ok(None));
        let v = read(
            &mut io,
            &mem,
            c,
            ReadCycle::Vector {
                address: 0o1_000000,
                level: 1,
            },
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            (v.word.get(), v.busy, v.data_at),
            (0o254, UBA_BUSY_CYCLES, Some(UBA_BUSY_CYCLES + 1))
        );
    }

    #[test]
    fn a_write_that_a_controller_takes_gives_io_busy() {
        let (mut io, mut mem) = setup();
        assert_eq!(
            write(&mut io, &mut mem, 0o1_763100, 0, false, 0),
            UBA_BUSY_CYCLES
        );
        assert_eq!(write(&mut io, &mut mem, 0o3_000000, 0, false, 0), 0);
    }
}
