# The machine around the processor

State (2026-12-01): `emu/ks10-machine` has each device of the
configuration `DB`. The CH11 has transmit, receive and loop back. The
IMP has its registers only. The host side of the CH11 and the IMP is not
built. The DEC diagnostics DSDZA, DSUBA and DSRPA find errors in the
device model ("Open items").

This document is the design of `emu/ks10-machine`: the machine that
`neoks10` emulates around the processor. It gives the configuration,
the Unibus devices, the processor registers outside the Unibus, the 8080
console, the device model and the image formats. `ks10-core-soft` and
`ks10-core-uop` use this crate for the memory, the devices and the
console. In step 5, the same devices serve the core in the PL
([`emulator.md`](emulator.md), "Program structure"). The design of the
program is in [`emulator.md`](emulator.md).

## Configuration

The configuration `DB` has these parts **[its]**
(`build/pdp10-ks/config.202`, `IFE MCOND DB`):

- A KS10 processor (`KS10P`) with 512 Ki words of memory (`TSYSM==512.`).
- One RH11 with one disk drive. The build asks for the drive type: RP06,
  RP07, RM03 or RM80. The step 0 build used RP06.
- One RH11 with one TM03 magnetic tape formatter (`TM03S`, `NMTCS==1`).
- One DZ11 with 8 lines (`DZ11NB==1`, `NDZTYS==8.`).
- The 8080 console terminal (`NKSTYS==1`).
- A CH11 Chaosnet interface (`CH11P`, address `MYCHAD==177002`).
- An IMP interface of the type "simulated simple IMP" (`SSIMP`). This type
  exists only in emulators.

## Unibus devices

The KS10 has Unibus adapter 1 (`UBAQ`, the disk) and Unibus adapter 3
(`UBAI`, the other devices) **[its]** (`src/system/ksdefs.194`, `UBAQ`,
`UBAI`). An I/O address is the adapter number in the left half and the
Unibus address in the right half.

| Device | Adapter | First register | Vector | Source **[its]** |
|---|---|---|---|---|
| RH11 for the disk | 1 | 776700 | 254 | `rh11.defs48`, `%HRCS1`, `PHVEC`; `its.1652`, `UBAQIT` |
| RH11 for the tape | 3 | 772440 | 224 | `tm03s.defs5`, `%TMBAS`, `%TMVEC`; `its.1652`, `UBAIIT` |
| DZ11 | 3 | 760010 | 340 receive, 344 transmit | `config.202`, `DZ0BA`; `its.1652`, `UBAIIT` |
| CH11 | 3 | 764140 | 270, and 230 | `ch11.defs1`, `CAICSR`; `its.1652`, `UBAIIT` |
| IMP (`SSIMP`) | 3 | 767600 | 250 input, 254 output | `lhdh.defs5`, `%LHBAS`, `%LHVEC`; `its.1652`, `UBAIIT` |

The bit layouts of the registers are in the files of the table.
`spec/devices.toml` holds them, with the CH11 and the IMP; `docs/devices.md`
shows them. `make check` compares each entry with the ITS sources.

Each adapter has these registers **[its]** (`ksdefs.194`, `UBAPAG`,
`UBASTA`, `UBAMNT`):

- A paging RAM of 64 entries at 763000 to 763077. It maps Unibus
  addresses to KS10 memory for DMA.
- A status register at 763100. Among other fields, it holds the PI level
  for the high request lines (BR7, BR6) and for the low request lines (BR5,
  BR4).
- A maintenance register at 763101.

Interrupts: word `EPTUIT`+n of the EPT points to the interrupt table of
adapter n **[its]** (`ksdefs.194`, `EPTUIT`). ITS fills the entry at
vector/4 of that table with a `JSR` to the handler **[its]** (`its.1652`,
macro `UBINT`). The processor asks which adapters request on the PI level
(WRU cycle), reads the vector of the first one (vector cycle), and runs
the instruction at table + vector/4 in the executive address space
**[microcode]** (`inout.50`, PI10, VECINT). A zero table pointer halts
with code 102.

An I/O reference to an address without a device gives a page fail with
bit `%PFNXI` **[its]** (`ksdefs.194`, page fail word). The memory status
register is at I/O address 100000 **[its]** (`ksdefs.194`, `KSECCS`).
Its bits come from EK-OKS10-TM-002 figure 5-30 and the memory controller
drawings (`memory.rs`, `MemStatus`) **[manual]**:

- Each word has the check bits of the KS10 memory controller
  ([`memory-word.md`](memory-word.md)). The memory status register, the
  force check bits, ECC OFF, corrected data and bad data work as on the
  KS10. All code reaches the memory through `ks10_machine::memory`.
- Memory errors come only from an injection (`mem inject`) or from the
  force check bits of the guest. REF ERR stays 0.
- POWER FAIL is 1 after power on. ECC ON is 1 after the bus RESET.
- Without a held error, the error address is that of the read itself.
- The 8080 of the high-level console reads the communication words as
  stored, without the controller. Its writes go through the controller.

## Processor registers outside the Unibus

`ksdefs.194` defines the instructions and the formats; the emulator follows
the microcode where the two differ ([`AGENTS.md`](../AGENTS.md),
"Sources of truth"):

- APR flags, PI system, `APRID` (`RDAPR`, `WRAPR`, `RDPI`, `WRPI`,
  `APRID`).
- Paging: `WREBR`, `WRUBR`, the ITS registers DBR1 to DBR4, `LPMR`,
  `SPM`, the page fail word, the page table entry.
- Time: `RDTIM` reads a 71-bit count that increments at 4.1 MHz.
  `WRINT` sets the interval; at its end, the APR flag "interval done"
  (bit 1.6) is set **[its]** (`ksdefs.194`, `RDTIM`, `RDINT`).
- Halt: the processor stores the halt code in location 0 and the PC in
  location 1, then the halt status block at 500 **[its]** (`ksdefs.194`,
  `RDHSB`, halt codes).
- The ITS I/O instructions `IORDI` to `IOWRQ` (710 to 715) and `IORDBI`
  to `IOWRBQ` (720 to 725), and `BLTBU` and `BLTUB` (716, 717) **[its]**
  (`ksdefs.194`).

The instruction set is in `spec/instructions.toml`, and
`docs/instructions.md` shows it. It holds the dispatch ROM of the ITS
microcode for each opcode, the dispatch on the AC field, and the names
from MIDAS and KSDEFS. `make check` compares it with the ITS sources.

## The 8080 console

The KS10 has no console switches. An 8080 front end gives a command line
**[manual]** (`doc/kshack/consol.24`). The 8080 and ITS share words in low
memory **[its]** (`ksdefs.194`, 8080 communication area):

| Word | Name | Use |
|---|---|---|
| 30 | `8SWIT0` | Simulated switch 0, set by the `SH` command |
| 31 | `8KALIV` | Keep-alive and status |
| 32 | `8CTYIN` | Console terminal input |
| 33 | `8CTYOT` | Console terminal output |
| 34, 35 | `8KLKIN`, `8KLKOT` | KLINIK line |
| 36 | `8RHBAS` | RH11 base address for the boot |
| 37 | `8QNUM` | Unit number for the boot |
| 40 | `8BOOTP` | Magnetic tape boot format and slave number |

The console terminal works this way **[its]**:

- Output: ITS writes the character with bit 400 set into `8CTYOT`, then
  sets the APR flag that interrupts the 8080 (`ts3tty.402`, `TTKSDO`).
  The 8080 takes the character and clears the word. Then it sets the APR
  flag "8080 interrupting the KS" (`hcore.m80`, CHRRDY, TTOCOM, POKE10).
- The flag "KS interrupting the 8080" is a pulse: the microcode clears it
  just after it sets it (`inout.50`, WRAPR2).
- At its interrupt, the 8080 looks at `8KLKOT` first. Without a KLINIK
  line, the console is in mode 0, and the 8080 discards a KLINIK character
  (`hcore.m80`, NULKL; `subrtn.m80`, SETM0).
- Input: the 8080 puts the character into `8CTYIN` and sets the APR flag
  "8080 interrupting the KS" (bit 1.5). ITS takes the character, clears the
  word, and clears the flag (`its.1652`, `CLKBKS`).
- Switch 0: if `8SWIT0` is not 0, ITS enters DDT, then clears the word
  (`its.1652`, `CLKBKS`).

The boot commands of the 8080 **[its]** (`src/kshack/cmds.m80`):

- `BT` (`BTCMD`): read the home block of the disk, then the front-end
  directory. Load the microcode file, then load the boot program file to
  address 1000. Write the RH11 base and the unit into words 36 to 40
  (`PASSSRC`), and start at 1000.
- `MT` (`MTCMD`): read the first file of the tape (the microcode). Skip to
  the second file, load it to 1000, write words 36 to 40, and start at
  1000.
- `MB` (`MBCMD`, `MBINT`): the same without the microcode. Rewind, space
  forward over the first file, read one record of the second file to
  1000. The space stops at the tape mark with a frame count error; `MBINT`
  expects it and clears it (`MTARST`).

The images of step 0 agree with this **[measured]** (2026-11-26, a read of
the files with a Python script):

- `rp0.dsk` has `SIXBIT /HOM/` in word 0 of sectors 1 and 8 (`ksdefs.194`:
  sector 1, else sector 10 octal). Word 103 of the home block points to the
  front-end directory. Its entries 2 (microcode) and 4 (boot program) are
  not 0.
- `salv.tape` and `dskdmp.tape`: the first file has 6144 words (6 blocks,
  the size of the microcode file in `ksdefs.194`, `88RAM`). The second file
  is the program.

The software processor implements the microcode behaviour in software,
so it skips the microcode file. The microcode-level model loads it into
its control RAM ([`emulator.md`](emulator.md), "The control RAM").

This console is a high-level model of the 8080 program.
[`console-interface.md`](console-interface.md) lists each effect that
the KS10 side can see, with its source in the 8080 program, and marks
each difference.

## Device model

- Device time is in nanoseconds ([`time.md`](time.md)). Each device
  event has a time, and runs at the first instruction boundary at or
  after it. The delays of the devices and of the CTY are nanoseconds:
  the estimates of [`unknowns.md`](unknowns.md), with the values that
  they had in instructions at 1000 ns each. The microcode-level model
  gives its `time_ns`. `ks10-core-soft` gives 1000 ns for each
  instruction, so its runs keep their timing. `ks10_machine::time` is
  the time base of the model and of its C interface: `time_ns`, the
  MSEC counter and their remainders.
- A device time plus a delay wraps at 2^64 ns, as `time_ns` wraps
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 53): the times of the CTY
  service and of the next input, the RH11 and TM03 events, the DZ11 poll
  and transmitter, and the CH11 transmission. So a guest near 2^64 ns
  causes no panic. The behaviour after the wrap is not a goal (2^64 ns is
  584 years). `Io::shift_time` keeps its clamp: it moves a checkpoint to
  another time base.
- `ks10-core-soft` and the core in the PL do not stop for a poll of the DZ11 that finds
  no input. `Dz11::skip_polls` counts these polls later, so the state is that of a
  machine that does each poll. The microcode-level model does each poll: its
  time of a poll is that of a microcycle.
- `ks10_machine::bus` gives the answers of the bus to the I/O cycles of
  the microcode-level model and of the archived microcode core
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decisions 6, 34 and
  39). An answer is the word and one bit, "sets I/O LATCH", with no
  times. `bus::read` answers a read, WRU or vector cycle, or gives no
  answer for an address with no device. `bus::write` gives whether a
  controller takes a write. The memory status register answers its
  reads and takes each write. `ks10-core-soft` reaches the devices
  directly, without this module.
- The adapters: the paging RAM, the status register with the PI levels
  of the two request groups, Unibus init, and DMA through the map.
- RH11 and RP06: the registers, the commands of `rh11.defs48`, attention
  and the interrupt with IE, DMA of 18-bit words. A command ends after a
  fixed delay of device time; a data transfer moves its data at that end.
- RH11 and TM03 with up to 8 TU45 transports: the registers of
  `tm03s.defs5`, the commands that `nmtape.30` and the 8080 use, rewind
  with PIP, space with the frame count, read and write in the core dump
  and industry compatible formats. Read reverse moves the words of the
  record in reverse order.
- DZ11: the silo, the transmit scanner, the line parameters, both
  interrupts. The receive poll comes each `CHAR_TIME`. A test can set
  another period (`Dz11::set_poll_period`); the period is not state of a
  checkpoint, and a restored DZ11 polls each `CHAR_TIME`.
- CH11: transmit, receive, loop back, the check of a message, the lost count.
  A message waits on the cable while the receiver is full.
- IMP: the interface with DMA of 18-bit halves, and a simple IMP (`SSIMP`) behind it: the NOP
  with the address of ITS, and messages with IP datagrams. The 16-bit form of the ACC LH/DH
  (`KSIMP`) is not modelled. Without an address, it reports "IMP not ready".
- The host side of the DZ11 lines, of the CH11 and of the IMP is in `neoks10`
  ([`emulator.md`](emulator.md), "DZ11 lines", "Chaosnet", "TCP/IP").
- The 8080 `BT` command runs the channel command list `DSKSEQ`
  (`dr.m80`) on the emulated RH11. `boot::boot_disk_load` is its disk
  part, between the master reset and the start: the co-simulation runs
  the reset and the start on the model and the core
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Verification", "The device side"). The `MB` command runs `MTASEQ` and
  `QTXFR` on the emulated TM03 (`emu/ks10-machine/src/boot.rs`). `MT`
  first reads the microcode file with the same lists; only a processor
  with a control RAM takes it.

**[measured]** 2026-11-27 (`cargo test --release -p ks10-core-soft --test idle` with
`KS10_ITS_DISK` naming the step 0 `rp0.dsk`): `BT`, then `its` and ESC G
at the DSKDMP prompt, start ITS. The Salvager runs, ITS prints `DB ITS
1652 IN OPERATION`, the system job logs in, and a login on the console
lists `SYS;`. This takes about 140 million steps.

**[measured]** 2026-11-27 (`cargo test --release -p ks10-core-soft --test tape`
with the same `KS10_ITS_DISK`; the tapes come from the same directory):

- `MB` on transport 2 with `dskdmp.tape` prints `ITS MTBOOT.176`. ESC G
  starts DSKDMP, and DSKDMP starts ITS from the disk.
- DUMP `LIST` under ITS reads all 16 files of `minsys.tape` to `E-O-T`.
  The SIMH build wrote this tape.
- DUMP writes a copy of `SYS; TS PDSET` to an empty tape. `ICHECK` finds
  no difference to the disk, and `LIST` shows the file.
- A Python script compared the data words of that file with the file
  `SYSBIN; PDSET BIN` on `output.tape` that SIMH wrote at the end of the
  build. All 1439 data words agree; only the file headers differ.

## Image formats

- Disk: 8 bytes for each word, little-endian, bits 63:36 are 0. Sectors
  of 128 words. `rp0.dsk` has 317132800 bytes: 815 cylinders, 19 tracks,
  20 sectors **[measured]** (2026-11-26, the file size and the home block
  words above) and **[its]** (`rp06.defs1`, `NCYLS`, `XCYLS`, `NHEDS`,
  `NSECS`, `SECBLK`).
- Tape: the SIMH tape image format (a 32-bit little-endian length before
  and after each record, 0 for a tape mark). Each word takes 5 bytes in
  the "core dump" format (`tools/dasm/README` of the ITS tree). The records
  of `salv.tape` have 2560 bytes, 512 words **[measured]** (2026-11-26).

## Design decisions

1. 2026-11-26: the machine is the configuration `DB` of the ITS build of
   step 0 ("Configuration"). Reason: the disk and the tapes of that
   build then run on the emulator without a change.
2. 2026-11-26: the disk and tape images keep the formats of the images
   of step 0 ("Image formats"). Reason: the images of step 0 then work
   without a conversion.
3. 2026-11-27: the adapters, the devices, the 8080 console words, the
   8080 boot commands, the SAV loader and the memory size are in a crate
   of their own, `ks10-machine`. Reason: each processor needs them, and
   the microcode-level model reaches the devices through the same I/O
   bus as `ks10-core-soft`.

## Open items

- The device errors of the second round of diagnostics
  ([`verification.md`](verification.md), "Second round: memory and device
  diagnostics"):
  the DZ11 maintenance loop (DSDZA), the time-out bit and the
  wrap-around of the Unibus adapter (DSUBA), and the RH11 and RP06
  registers (DSRPA). Then DSTUA, DSMMD and DSMMA to a pass.
