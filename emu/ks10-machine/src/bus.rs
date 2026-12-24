//! The answers of the KS10 bus to the I/O cycles of the processor
//! (docs/microcode-model.md, "I/O cycles"; archive/ucode-core/docs/pl-core.md, decisions 6,
//! 34 and 39).
//!
//! The microcode-level model and the run of the core in the PL use these
//! functions: the model at its I/O cycles, and `neoks10` at a stop of the
//! core for an I/O cycle. Thus the answers are in one place.
//!
//! An answer is the word and one bit: whether it sets I/O LATCH. It has no
//! times. An answered cycle sets I/O LATCH at once: at the clock of the
//! microcycle that sends the command of a read, WRU or vector cycle, or the
//! data of a write (archive/ucode-core/docs/pl-core.md, decision 34). The memory status
//! register is on the PS as a device (decision 39): its reads and writes
//! come here too.

use pdp10::W36;

use crate::devregs::memctl;
use crate::memory::Memory;
use crate::unibus::{Io, Reply};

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

/// The console instruction register as the bus sees it (archive/ucode-core/docs/pl-core.md,
/// decision 10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsoleRegister {
    /// The word of I/O address 0,,200000.
    pub data: W36,
    /// The console answers with I/O DATA CYCLE, not DATA CYCLE: the bit
    /// that the 8080 sets in register 114 (cmds.m80, EXINT).
    pub io_data_cycle: bool,
}

/// The answer of a controller to a read, WRU or vector cycle: the fields
/// of `IO_REPLY` (archive/ucode-core/docs/pl-core.md, "Registers").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The word.
    pub word: W36,
    /// The answer sets I/O LATCH: it has I/O DATA CYCLE (decision 34).
    pub sets_latch: bool,
}

/// A read cycle that the model does not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmodelled(pub &'static str);

/// The answer to a read, WRU or vector cycle at device time `now`.
/// `Ok(None)`: no controller answers, so the cycle leaves I/O LATCH at 0.
/// The controller does its part of the cycle now (for example, a device
/// drops its request at a vector cycle).
///
/// The answers that set I/O LATCH are those with I/O DATA CYCLE: a read of
/// an adapter, a vector, a read of the memory status register, and a read
/// of the console register if the 8080 selected I/O DATA CYCLE. A WRU
/// answer does not set it (archive/ucode-core/docs/pl-core.md, decision 34).
pub fn read(
    io: &mut Io,
    memory: &Memory,
    console: ConsoleRegister,
    cycle: ReadCycle,
    now: u64,
) -> Result<Option<Answer>, Unmodelled> {
    match cycle {
        // The adapters answer on the data lines in the second cycle,
        // without a data cycle (EK-OKS10-TM-002 5.3.7, 5.6.2).
        ReadCycle::Wru { level } => Ok(Some(Answer {
            word: W36::wrap(io.wru(level)),
            sets_latch: false,
        })),
        // The adapter sends the vector with I/O DATA CYCLE (EK-OKS10-TM-002
        // 5.9.6).
        ReadCycle::Vector { address, level } => {
            Ok(io.vector(address >> 18, level).map(|v| Answer {
                word: W36::wrap(u64::from(v)),
                sets_latch: true,
            }))
        }
        ReadCycle::Read { address, byte } => {
            if address >> 18 == 0 {
                // The memory controller answers with I/O DATA CYCLE
                // (EK-OKS10-TM-002 5.7.8).
                if address == memctl::STATUS {
                    return Ok(Some(Answer {
                        word: W36::wrap(memory.status().read()),
                        sets_latch: true,
                    }));
                }
                if address & CONSOLE_REGISTER_BIT == 0 {
                    return Err(Unmodelled(
                        "I/O read of controller 0 other than the console and memory status registers",
                    ));
                }
                return Ok(Some(Answer {
                    word: console.data,
                    sets_latch: console.io_data_cycle,
                }));
            }
            // An adapter answers with I/O DATA CYCLE (EK-OKS10-TM-002
            // 5.3.6, 5.9.5). For an address with no device it does not
            // answer (docs/unknowns.md).
            Ok(match io.read_cycle(memory, address, byte, now) {
                Reply::Value(v) => Some(Answer {
                    word: W36::wrap(v),
                    sets_latch: true,
                }),
                Reply::NoDevice => None,
            })
        }
    }
}

/// An I/O write cycle of `value` to the bus address `address` at device
/// time `now`, a byte write if `byte`. Returns whether a controller takes
/// the word: then the write sets I/O LATCH (archive/ucode-core/docs/pl-core.md, decision 34).
/// The memory status register takes each write (decision 39).
pub fn write(
    io: &mut Io,
    memory: &mut Memory,
    address: u32,
    value: u64,
    byte: bool,
    now: u64,
) -> bool {
    io.write_cycle(memory, now, address, value, byte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MEMORY_WORDS;
    use crate::devregs::{memctl::status as ks, uba};

    fn setup() -> (Io, Memory) {
        (Io::default(), Memory::new(MEMORY_WORDS))
    }

    fn read_at(io: &mut Io, mem: &Memory, c: ConsoleRegister, address: u32) -> Option<Answer> {
        read(
            io,
            mem,
            c,
            ReadCycle::Read {
                address,
                byte: false,
            },
            0,
        )
        .unwrap()
    }

    // The console answers a read of 0,,200000 with I/O DATA CYCLE only if
    // the 8080 set that bit in register 114 (cmds.m80, EXINT: "SET BIT FOR
    // "I/O DATA CYCLE""). Without it, the word comes with DATA CYCLE, and
    // I/O LATCH stays 0.
    #[test]
    fn the_console_register_sets_the_latch_with_io_data_cycle() {
        let (mut io, mem) = setup();
        for io_data_cycle in [false, true] {
            let c = ConsoleRegister {
                data: W36::wrap(0o254000_001000),
                io_data_cycle,
            };
            assert_eq!(
                read_at(&mut io, &mem, c, 0o200000),
                Some(Answer {
                    word: W36::wrap(0o254000_001000),
                    sets_latch: io_data_cycle
                })
            );
        }
    }

    // KSECCS is 0,,100000 (ksdefs, KSECCS), and the memory controller
    // answers its read with I/O DATA CYCLE (EK-OKS10-TM-002 5.7.8). After
    // power on, ECC is on (%KEENA) and the error address is that of the
    // read (figure 5-30; M8618-0-MMC5 E48).
    #[test]
    fn the_memory_status_register_answers_with_io_data_cycle() {
        let (mut io, mem) = setup();
        let a = read_at(&mut io, &mem, ConsoleRegister::default(), memctl::STATUS).unwrap();
        assert!(a.sets_latch);
        assert_eq!(a.word.get() & ks::ENA, ks::ENA, "ECC on");
        assert_eq!(a.word.get() & ks::ERA, u64::from(memctl::STATUS));
        assert_eq!(a.word.get() & ks::HLD, 0, "no error held");
    }

    // ITS clears a held error with `MOVSI A,%KEHLD+%KEREF` and `IOWR
    // A,[KSECCS]` (its.1652, 3423). The memory controller takes the
    // write, so the write sets I/O LATCH, and the next read shows no
    // held error. A word with one wrong data bit holds an error first
    // (EK-OKS10-TM-002 Table 5-6).
    #[test]
    fn a_write_of_the_memory_status_register_goes_to_the_memory() {
        let (mut io, mut mem) = setup();
        mem.set(0o1000, W36::wrap(0o123));
        assert!(mem.inject(0o1000, W36::wrap(1 << 10), 0));
        mem.read(0o1000);
        let held = read_at(&mut io, &mem, ConsoleRegister::default(), memctl::STATUS).unwrap();
        assert_eq!(held.word.get() & ks::HLD, ks::HLD);
        assert_eq!(held.word.get() & ks::ERA, 0o1000);
        let movsi = ks::HLD | ks::REF;
        assert!(write(&mut io, &mut mem, memctl::STATUS, movsi, false, 0));
        let after = read_at(&mut io, &mem, ConsoleRegister::default(), memctl::STATUS).unwrap();
        assert_eq!(after.word.get() & ks::HLD, 0);
        assert_eq!(after.word.get() & ks::ERA, u64::from(memctl::STATUS));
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

    // The status register of an adapter (UBASTA, 763100 of adapters 1 and
    // 3: ksdefs, UBASTA) answers with I/O DATA CYCLE (EK-OKS10-TM-002
    // 5.3.6, 5.9.5): the word sets I/O LATCH. It reads back PIH and PIL
    // (spec/devices.toml, STA). An address with no device gives no answer,
    // so the cycle leaves I/O LATCH at 0 (docs/unknowns.md).
    #[test]
    fn an_adapter_answer_sets_the_latch_and_no_device_gives_none() {
        let (mut io, mut mem) = setup();
        let sta = 0o3_000000 | uba::STA;
        assert!(write(&mut io, &mut mem, sta, 0o13, false, 0));
        let a = read_at(&mut io, &mem, ConsoleRegister::default(), sta).unwrap();
        assert!(a.sets_latch);
        assert_eq!(a.word.get() & 0o77, 0o13, "PIH and PIL");
        assert_eq!(
            read_at(&mut io, &mem, ConsoleRegister::default(), 0o3_000100),
            None
        );
        assert!(!write(&mut io, &mut mem, 0o3_000100, 0, false, 0));
        // Adapter 2 does not exist (ksdefs: UBAQ is 1, UBAI is 3).
        assert!(!write(
            &mut io,
            &mut mem,
            0o2_000000 | uba::STA,
            0,
            false,
            0
        ));
    }

    // A WRU cycle answers on the data lines without a data cycle
    // (EK-OKS10-TM-002 5.3.7), so it never sets I/O LATCH, also with no
    // request. Without a request no adapter answers a vector cycle.
    #[test]
    fn a_wru_cycle_does_not_set_the_latch() {
        let (mut io, mem) = setup();
        let c = ConsoleRegister::default();
        let a = read(&mut io, &mem, c, ReadCycle::Wru { level: 1 }, 0)
            .unwrap()
            .unwrap();
        assert_eq!(
            a,
            Answer {
                word: W36::ZERO,
                sets_latch: false
            }
        );
        let v = read(
            &mut io,
            &mem,
            c,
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
    // PHVEC). The WRU answer has bit 18 + 1 for adapter 1 (inout, VECINT:
    // "BIT 18 FOR DEVICE 0") and does not set I/O LATCH. The vector cycle
    // goes to the controller of bits 18 to 21 of the address, and its
    // answer has I/O DATA CYCLE (EK-OKS10-TM-002 5.9.6).
    #[test]
    fn a_vector_cycle_goes_to_the_controller_of_the_address() {
        let (mut io, mut mem) = setup();
        let sta = 0o1_000000 | uba::STA;
        write(&mut io, &mut mem, sta, 1 << uba::sta::PIH_LSB, false, 0);
        io.disk.irq = true;
        let c = ConsoleRegister::default();
        let wru = read(&mut io, &mem, c, ReadCycle::Wru { level: 1 }, 0)
            .unwrap()
            .unwrap();
        assert_eq!(
            (wru.word.get(), wru.sets_latch),
            (1 << (17 - 1), false),
            "WRU: adapter 1"
        );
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
        assert_eq!((v.word.get(), v.sets_latch), (0o254, true));
    }
}
