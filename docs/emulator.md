# Emulator design

This document is the design of the emulator program in `emu/`. It covers
step 1 of the plan in `architecture.md` (the software processor boots ITS
on a host computer),
step 2 (the same program on the PS of the board) and the parts of step 5
that the program supplies (the devices for the core in the PL).

The document has three parts:

- The machine: what the program must emulate. Each statement has an
  evidence mark (AGENTS.md).
- The design: the decisions of this document.
- Design decisions: the decisions with their dates, and the items that
  are still open.

## Sources

The ITS sources are at the pin of `3rdparty/its` (commit 83534677).
References name the file and the label in that tree. The reference
emulators are the submodules of the same tree:

| Emulator | Path | Commit | Use |
|---|---|---|---|
| sims `pdp10-ks` (Richard Cornwell) | `tools/sims` | 9556eca0 | The ITS build of step 0 uses it (`Makefile`, variable `KS10`) |
| KLH10 | `tools/klh10` | 6d733f2a | Second reference |

KS10FPGA is the submodule `3rdparty/KS10FPGA` (commit 5090e7a1, shallow).
It is a KS10 in Verilog with the data path of the DEC schematics: ten
am2901 slices, the SCAD, the dispatches and the microsequencer
(`fpga/ks10/cpu`). It is the reference for the data path of the
microcode-level model (decision 17). Its console processor is a program
on an ARM, not the 8080 program.

Step 0 built ITS with `make EMULATOR=pdp10-ks` on the host on 2026-11-26.
The machine configuration of that build is `DB` in
`build/pdp10-ks/config.202` of the ITS tree.

## The machine

### Configuration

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

### Unibus devices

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

### Processor registers outside the Unibus

`ksdefs.194` defines the instructions and the formats; the emulator follows
the microcode where the two differ (AGENTS.md, source order):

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

### The 8080 console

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
its control RAM ("The control RAM" below).

This console is a high-level model of the 8080 program.
[`console-interface.md`](console-interface.md) lists each effect that
the KS10 side can see, with its source in the 8080 program, and marks
each difference.

### Device model in `emu/ks10-machine`

- The adapters: the paging RAM, the status register with the PI levels
  of the two request groups, Unibus init, and DMA through the map.
- RH11 and RP06: the registers, the commands of `rh11.defs48`, attention
  and the interrupt with IE, DMA of 18-bit words. A command ends after a
  fixed delay in virtual time; a data transfer moves its data at that end.
- RH11 and TM03 with up to 8 TU45 transports: the registers of
  `tm03s.defs5`, the commands that `nmtape.30` and the 8080 use, rewind
  with PIP, space with the frame count, read and write in the core dump
  and industry compatible formats. Read reverse moves the words of the
  record in reverse order.
- DZ11: the silo, the transmit scanner, the line parameters, both
  interrupts. CH11: transmit, receive, loop back. IMP: the registers
  only, with "IMP not ready". The host side of the DZ11 lines is in
  `neoks10` ([DZ11 lines](#dz11-lines)). The host side of the Chaosnet
  and the IMP comes later.
- The 8080 `BT` command runs the channel command list `DSKSEQ`
  (`dr.m80`) on the emulated RH11. The `MB` command runs `MTASEQ` and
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

### Image formats in step 0

- Disk: 8 bytes for each word, little-endian, bits 63:36 are 0. Sectors
  of 128 words. `rp0.dsk` has 317132800 bytes: 815 cylinders, 19 tracks,
  20 sectors **[measured]** (2026-11-26, the file size and the home block
  words above) and **[its]** (`rp06.defs1`, `NCYLS`, `XCYLS`, `NHEDS`,
  `NSECS`, `SECBLK`).
- Tape: the SIMH tape image format (a 32-bit little-endian length before
  and after each record, 0 for a tape mark). Each word takes 5 bytes in
  the "core dump" format (`tools/dasm/README` of the ITS tree). The records
  of `salv.tape` have 2560 bytes, 512 words **[measured]** (2026-11-26).

## Design

### Rules of AGENTS.md and how the design meets them

| Rule | Design |
|---|---|
| A guest error is not a crash | All guest input goes through checked paths. A device error is a device status or a console message. The emulator has no `unwrap` on guest data |
| Deterministic; all time input through one layer | Virtual time is the count of completed instructions. Each input from the host (console, DZ11 line, network, wall clock) goes through the host layer. The layer stamps it with the instruction count at which the guest sees it. `--record` writes the stamped inputs; `--replay` feeds them at the same counts |
| One `Machine` owns all state | `Machine` holds the processor, the memory, the 8080 console state, the two adapters and their devices as fields. Devices get a context (memory, interrupt lines, time) for each call; they keep no references |
| A word is its own type | A type `Word` (36 bits in a `u64`) in a crate `pdp10`, with the octal text and the field helpers |
| `unsafe` only in `plio::mmio` and `ks10-capi` | The memory of step 5 is a `plio` mapping. `ks10-capi` is the C interface of the microcode-level model. All other code is safe |
| Each dependency is a decision | `neoks10` uses `toml`, `serde`, `serde_json`, `reedline`, `crossterm` and `sha2`, and `ks10-machine` uses `serde` ([Design decisions](#design-decisions)). `ks10-csl` uses `x80-core` ([`console-interface.md`](console-interface.md), design decision 2026-11-28). `plio` uses `libc` for `mmap`, `munmap` and `pread` in `plio::mmio`; no decision records it yet |
| Decoders and constants from `spec/` | `spec/instructions.toml`, `spec/devices.toml` and `spec/regmap.toml` generate the Rust constants |
| C interface for co-simulation and the PL bridge | `ks10-capi` exports C functions of the microcode-level model: create a machine, run to the next instruction record, read and write memory ([`microcode-model.md`](microcode-model.md), "The C interface"). `ks10-core-soft` has no C interface |
| Device I/O with `pread` and `pwrite` | A disk transfer reads or writes the image file directly into the guest memory, when the adapter map gives contiguous memory |
| Disk image with 8 bytes for each word | The format of step 0 (above). Images of step 0 work without a conversion |
| Tape image in the format of the ITS tools | The SIMH tape image format with core dump words (above) |

### Program structure

The crates of `emu/`:

| Crate | Contents |
|---|---|
| `pdp10` | `Word`, octal text, instruction decode generated from `spec/instructions.*`, the cases of `spec/impldef.toml` |
| `ks10-machine` | The machine around the processor: the memory with the ECC of the KS10 memory controller, the stop conditions of the operator ("Debug stops"), the processor state of a checkpoint (`spec/state.toml`), the Unibus adapters and the devices, the device registers from `spec/devices.*`, the 8080 console words, the 8080 boot commands, the SAV loader, the size of the memory |
| `ks10-core-soft` | `Machine`: the software processor (interpreter), paging, APR, PI, timers |
| `ks10-core-uop` | The microcode-level model ([`microcode-model.md`](microcode-model.md)) |
| `ks10-capi` | The C interface of the microcode-level model, a static library (`spec/capi.toml`) |
| `ks10-csl` | For tests only: the CSL board with the DEC 8080 console program, on `ks10-core-uop` ([`console-interface.md`](console-interface.md)) |
| `neoks10` (the binary `neoks10`) | Command line, configuration, operator console, control socket, scripts, image tools, the host layer (record and replay) |
| `plio` | Access to the PL: the register map, the register window, the memory region |
| `memprobe` | The program of the memory path test ([`mem-path-experiment.md`](mem-path-experiment.md), Part B) |

Memory has two kinds, behind one interface:

- Host memory (`Vec<u64>`), for step 1 and step 2. On the board, an
  uncached read of the reserved region takes about 133 ns
  (`mem-path-experiment.md`, B8). The software processor thus uses cached
  memory.
- The reserved region of the board, for step 5. The core in the PL reads
  it through the HP port. The devices on the PS use `pread` and `pwrite`
  into it.

Device register tables: `spec/devices.toml` holds the register offsets
and the bit fields of the devices and of the adapter registers, with
their sources. A generator writes the Rust constants and
[`devices.md`](devices.md).

Processor back ends (`run --cpu`, `[machine] cpu`):

- `soft` is the interpreter, and the default.
- `uop` is the microcode-level model (`emu/ks10-core-uop`), with the
  same devices (`emu/neoks10/src/cpu.rs`).
- `pl` (step 5) runs the core in the PL through the register map, with
  the same devices.

With `uop`, the operator commands of the processor are 8080 commands
**[its]** (`cmds.m80`). `cpu halt` is HA (HACMD), `cpu continue` is CO
(COCMD), `cpu step` in the halt loop is SI (SICMD), and `cpu start` is
HA and ST. A new model gets the reset of the 8080 at power up
(hcore.m80, `PWRUP`: `MRINT`) **[its]**, because its control RAM has the
microcode from the start: the microcode is in the halt loop, and the
1 ms clock, the cache and the traps are on. The model is halted when the
microcode is in the halt loop and CONTINUE is 0. Its examine and deposit take physical addresses
only: the model has no lookup of the page table for the operator.

A record starts with the processor (`cpu`), so a replay uses the
processor of its run. A run with `pl` records its inputs with the
instruction count of the core. A replay of that record on `uop` then
repeats the run in software, microcycle by microcycle.

**[measured]** 2026-11-29, x86-64 host, release build: `neoks10 run
--cpu uop` with `tests/its-boot/boot.script` listed SYS; in 25.9 s of
wall time. 19452720 instructions ran one by one, at 0.78 MIPS, and
117917928 were idle passes at once. The replay of its record gave the
same CTY output and the same number of instructions, 137370648.

### Time

[`time.md`](time.md) proposes a new time base in nanoseconds, and
[`unified-core.md`](unified-core.md) one processor in software in place
of two. Both are proposals with some points decided ("Points decided" in
each). Design decision 2026-11-29 ([`unified-core.md`](unified-core.md),
point 1): `ks10-core-soft` gets no new functions until the core in the
PL runs ITS, and it keeps the instruction count as its time. This
section gives the present design.

- The count of instructions is the device time of both processors.
  - In `ks10-core-soft`, the count goes up by 1 at each step
    (`Machine::step`): an instruction with its `XCT` chain, the
    instruction of a trap cycle, an interrupt, a one-proceed trap, or a
    page fail at the fetch.
  - In `ks10-core-uop`, the count goes up by 1 at each microword with
    `SPEC/NICOND` (`instruction_boundary`). Its device time adds the time
    while the processor clock is stopped
    ([`microcode-model.md`](microcode-model.md), "I/O cycles").
  - Thus the two counts can differ at an interrupt, a trap and a page
    fail. Each pass of a loop that `step_idle` does at once counts as one
    instruction in both.
- By default, virtual time advances by 1 µs for each instruction
  (`ks10_machine::INSTRUCTIONS_PER_MS`). This is a round default rate,
  not a property of the KS10. The instruction times of the KS10 have no
  source yet ([`unknowns.md`](unknowns.md)).
- `run --mips N` sets N instructions for each µs, with at most 3
  decimals (0.001 to 1000). `[machine] instructions_per_ms` sets the
  same rate in the configuration file. The rate sets the length of a
  millisecond for `RDTIME`, for the interval timer and for `--pace`. It
  is an input of the record (`rate`, in instructions for each
  millisecond), so a replay uses the rate of its run. The
  microcode-level model has the same setting (`Machine::per_ms` of
  `ks10-core-uop`).
- Design decision 2026-11-29: the programs keep the rate in one unit,
  instructions for each millisecond. The 1 ms clock, the MSEC count of
  `RDTIME` and the time of the 8080 board count in milliseconds. A whole
  number for each µs cannot give a rate below 1 instruction for each
  µs. The command line keeps MIPS, because people think in MIPS.
- Design decision 2026-11-28: the rate is a setting. Guest programs
  measure their CPU time with the clock, and the ITS build expects a
  fast machine. **[measured]** 2026-11-28: with `--pace fast` at 1 µs
  for each instruction, the compile times that the guest printed were
  about 30 times those of `--pace normal`, and the build stopped in
  MUDDLE. The cause is an **[estimate]**: a compiler job reached its
  limit of CPU time ("You have about 8 cpu minutes").
- Device delays (seek, tape motion, line speed of the DZ11) are counts of
  instructions. At a higher rate, they are thus shorter in virtual time.
  They do not change the results of the guest program, only its timing.
- `--pace` selects how the run follows the wall clock. In `fast` and
  `realtime`, the wait does not change the result of a run, only its
  speed. While the machine thread waits, a command from the terminal or
  the socket comes in at once.
- `normal` is the mode for daily use. The ticks of the 1 ms clock
  (`Machine::tick`) come from the wall clock, as in SIMH. The guest works
  at full speed; while ITS is idle, the host sleeps to the next tick, and
  the idle passes count at the rate of `--mips`. The run depends on the host and
  cannot be repeated, so `normal` refuses `--record` and `--replay`.
- If the host stops (a sleep of the host, a stop of the process), the
  ticks of the lost time come back. They come one interval of the timer
  at a time, so that ITS gets each interval interrupt. **[measured]**
  2026-11-27: after a `SIGSTOP` of 10 s during the boot, the time base
  was back at the wall clock within 1 s (11028 ms after 11.00 s).

| `--pace` | Wait | Guest clock | Host CPU | Repeatable |
|---|---|---|---|---|
| `normal` | To the next tick, while ITS is idle | The wall clock | Low while ITS is idle | No |
| `fast` | None | Far ahead of the wall clock, most of all while ITS is idle | One core | Yes |
| `realtime` | Until the wall clock reaches the virtual time | At wall speed; work is limited to the rate of `--mips` | Low | Yes |

- `run` with a terminal, a control socket or `[dz11]` uses `normal`, if
  it has no `--script` and no `--replay`. Such a run with `--record` needs
  `--pace fast` or `--pace realtime`: a record must be repeatable. Other
  runs use `fast`.
- SIMH sleeps while the guest is idle and runs at full speed while it
  works **[emulator]**. Its clock comes from the wall clock (`kx10_cpu.c`:
  `sim_activate_after`, `sim_rtcn_calb`). `normal` does the same.
- The wall clock (for the date of ITS) is a host input of the host layer.

**The idle loop.** If no job can run, ITS runs the null job **[its]**
(its.1652, NULJOB). The null job puts `AOJA 0,17` into AC 17 and jumps
there in user mode. The loop adds 1 to AC 0 and jumps to itself until an
interrupt comes. The `DB` configuration of the `pdp10-ks` build does not
set `KLH10P`, so its null job has no `IOWRI` to the KLH10 HOST device
**[its]** (build/pdp10-ks/config.202, `DB` and the defaults).

`Machine::step_idle` does one step. If that step was a pass of the loop,
it also does the next passes at once, up to the first instruction count
at which the timer, the 8080 or a device can do something. A pass only
adds 1 to the AC and to the count, so the state after the passes is the
same as after the same number of steps. It is not a guess about the
guest, and the virtual time does not change.

- A pass that sets a flag (the AC at 377777,,777777 or 777777,,777777)
  is a step.
- After a step that printed on the CTY, no passes follow. Thus a script
  and `expect` see the text at the same count as with steps.
- `Machine::step` does no passes at once. It stays the reference of the
  pipelined core. The first core in the PL is compared with
  `ks10-core-uop` ([`microcode-model.md`](microcode-model.md)).
- `--no-idle` or `[machine] idle = false` does steps only. It is for a
  comparison.

The microcode-level model also does the passes of any short loop at
once, if a pass leaves the state as it is: for example the wait of
TOPS-10 for an answer of the operator
([`microcode-model.md`](microcode-model.md), "Loops at once"). It needs
no setting for the system that runs.

**Device work between events.** The same instruction count bounds the
work of the timer, the 8080 and the devices in each step. `Machine::step`
runs them only at that count (`next_event`), and keeps the interrupt
requests of the devices from that run. Before it they do nothing, unless
the processor or the host changes their state:

- an I/O instruction (`io_read`, `io_write`) or an interrupt acknowledge;
- the doorbell to the 8080;
- the 8080 boot commands (`Processor::bus`) and a reset;
- each input and command of `neoks10` (`Engine::apply`, `Engine::command`).

Each of them calls `Machine::wake`, and the next step runs the devices.
While the CTY input has characters, the step runs the 8080 each time: its
next character depends on word 32, which the processor writes.
`devices_each_step` runs them before each step, for a comparison:
`emu/ks10-core-soft/tests/next_event.rs` boots ITS, logs in and assembles
STINK both ways and compares the state every 1000000 steps. In the dev
profile, a step that does not run the devices checks that none is due.
**[measured]** 2026-11-28, `make mips`: 26.29 to 27.25 MIPS before,
30.21 to 30.71 MIPS after, with the same instructions and CTY output.

Other emulators **[emulator]**: SIMH (`pdp10-ks`, commit 9556eca0,
`kx10_cpu.c`) takes an `AOJ` in the ACs as idle and waits for the next
clock tick of the host. KLH10 (commit 6d733f2a, `dvhost.c`) has a HOST
device: an ITS with `KLH10P` writes to it in the null job, and the
emulator waits. Both take the wall clock into the virtual time;
`neoks10` does not.

**[measured]** 2026-11-27, x86-64 host, release build:

- `cpu halt` and `cpu show` on an idle ITS after the login: PC 17 in user
  mode, AC 17 `344000,,000017` (`AOJA 0,17`), AC 0 `254200,,031500`, and
  `254200,,000000` (`JRST 4,`) in ACs 1 to 16.
- The ITS test `idle_skip_boots_its_the_same` (`emu/ks10-core-soft/tests/idle.rs`)
  boots ITS twice and lists `SYS;`. 118406612 of 138001000 instructions
  were idle passes. The state of the two machines was the same at each
  check, and the two disk images were the same at the end.
- The boot script of [Scripts](#scripts), with `--pace fast`: 6.13 s wall
  time with `--no-idle`, 1.01 s with the idle loop. The record files of
  the two runs and of the run before this change were the same, and so
  was the CTY output.
- The same script without `quit`, with 30 s of idle ITS after the
  listing, with `--pace realtime`: 167.5 s wall time in both runs (the virtual
  time). The CPU time in user mode was 8.52 s with `--no-idle` and 1.50 s
  with the idle loop, 5.1 % and 0.9 % of one core. Method: GNU `time`.
- The script with 1000 s of idle ITS after the listing, `--pace fast`:
  2.57 s wall time and 2.52 s CPU time for 1137.5 s of virtual time.
  The 1000 s of idle time took about 1.6 s: the guest clock ran about
  600 times faster than the wall clock, on one full core.
- `--pace normal` through the control socket (`ctl expect`, `ctl send`):
  `IN OPERATION` after 1.9 s, the `DELRNM` prompt after 123.7 s. Then 20.03
  s of wall time with an idle ITS: the time base advanced 20036 ms, the
  instruction count 19.45 million, and the CPU time in user mode was
  0.16 s (0.8 % of one core). Method: `cpu show` (`clock_ms`) and
  `/proc/PID/stat`.
- Most of the boot time of ITS is a wait: the system job tries to get
  the time from the network (`NETIME`), and no host answers. The wait is
  idle time. With `--pace normal` or `realtime`, the boot thus
  takes about 2 minutes of wall time.

### Command line

The program `neoks10` has subcommands.

```
neoks10 run [CONFIG] [--control PATH | --no-control] [--record FILE]
            [--replay FILE] [--script FILE]
            [--pace normal|fast|realtime]
            [--no-idle] [--cpu soft|uop|pl] [--mips N] [--stats]
            [--checkpoint FILE] [--microcode FILE] [--trace FILE]
neoks10 console [--control PATH]
neoks10 ctl [--control PATH] [--json] COMMAND...
neoks10 help [--markdown]
neoks10 image create rp06|tape FILE
neoks10 image info FILE
neoks10 image convert --from klh10 IN OUT
neoks10 tape list FILE
neoks10 trace diff A B
```

- `run` starts the machine. Its terminal is the console terminal (CTY) of
  the KS10 and the operator console. `CONFIG` names the configuration file.
- `console` opens the operator console from another terminal, through the
  control socket of a running `run`.
- `ctl` sends one command to the control socket and prints the reply. It
  is for scripts and other programs.
- `--cpu` selects the processor, and `--mips` the rate of virtual time
  (see [Time](#time)). They override `[machine]` of the configuration
  file. With `--replay`, both are errors: the record has them.
- `--microcode` loads the control RAM of `--cpu uop` before the first
  instruction, as `microcode load` does. It overrides `[machine]
  microcode`. With `--replay` it is an error: the record has the file
  and its SHA-256.
- `--trace` writes one record for each completed instruction, in the
  format that the co-simulation compares.
- `--stats` writes one line to stderr at the end of the run: the
  instructions that the processor did one by one, the time of the
  machine thread, and the rate in MIPS. Idle passes that the run did at
  once are counted apart and not in the rate.
- `--script` reads operator commands from a file (see [Scripts](#scripts)).
- `help --markdown` writes `docs/console.md`; `make gen` runs it.
- `image create` makes a new empty image. The file must not exist, so
  that an image is never written over. An RP06 image is a sparse file of
  the full size (`ks10_machine::rh11::IMAGE_BYTES`) and reads as zero
  words. A tape image is empty: a tape at its load point with no data.
  The flag `--create` of `disk attach` and `tape mount` does the same
  before the attach. The record keeps the flag and no SHA-256, so a
  replay on a fresh directory makes the image again.
- `image convert` exists for KLH10 images; the step 0 images need no
  conversion.
- `run` ends with `quit`. With `--no-control` and no terminal on stdin,
  it also ends when the processor stops.

The first version (2026-11-27) has `run`, `console`, `ctl` and `help`.
`image create` came on 2026-11-28, `--cpu soft|uop` on 2026-11-29, and
`--microcode` on 2026-11-29.
`--trace`, `--cpu pl`, `image info`, `image convert` and the subcommands
`tape` and `trace` come later.
`docs/console.md` lists the commands that exist.

### Operator console

**The machine runs while the operator works.** Commands do not stop the
guest unless the operator gives `halt`. On a multi-user system, a tape
change thus does not stop the other users. A command that needs a
stopped processor (`deposit`, `step`, the registers of the processor)
tells the operator to give `halt` first.

**Two modes on the terminal of `run`:**

- CTY mode: the terminal is in raw mode. Each key goes to the CTY, and
  the CTY output goes to the terminal.
- Command mode: the escape character Ctrl-] (035) opens the prompt.
  Ctrl-\ (034) opens it too (decision 3). The
  guest goes on. CTY output waits in a buffer and appears when the prompt
  closes. An empty line or `cty` returns to CTY mode.

The line editor is `reedline` (decision 5). Its terminal
layer `crossterm` also sets the raw mode of CTY mode, so `neoks10` has
no `unsafe` code.

**Syntax: a noun, a unit, a verb, then arguments.**

```
tape 0 mount minsys.tape --ro      tape 0 rewind      tape 0 unmount
disk 0 attach rp0.dsk              boot disk 0        boot tape 2
dz line 7 listen 127.0.0.1:10011   mem examine 1000..1017
mem examine exec:774000            mem deposit 1000 254000,,1000
cpu show      cpu halt      cpu continue      cpu step 10
show devices  record mark TEXT     quit
```

There are no SIMH names and no abbreviations; completion replaces them.
Numbers for guest addresses and words are octal (AGENTS.md).

**One command table.** A table in Rust gives each command, the type of
each argument, a one-line help text and the source of the completion. The
parser, the completion, `help` and `docs/console.md` come from this
table. `docs/console.md` is generated and in git, like the files of
`make gen`.

**Completion and hints.** Because the arguments have types, the
completion knows the candidates at the cursor:

- Nouns and verbs, each with its help text in the completion menu.
- The units that exist, for example the tape transports of the
  configuration, with the attached image.
- File paths, filtered by the type of the argument (`.tape`, `.dsk`).
- Enumerated values, for example `soft` and `pl`.
- Addresses: octal numbers, and the address spaces `exec:`, `user:` and
  `phys:`.

A hint after the cursor shows the rest of the most recent matching line
of the history. An unknown word gives the nearest known word: `unknown
noun "tpe"; did you mean "tape"?`.

**The control socket.** `run` listens on a Unix domain socket, by default
`neoks10.sock` in the directory of the configuration file
(`--control PATH` changes it). The socket file has mode 0600. There is no
TCP control port. The protocol has one command for each line, in the
syntax above. Each reply is one line of JSON:
`{"ok":true,"result":...,"text":"..."}` or `{"ok":false,"error":"..."}`.
`result` is for programs, `text` is for a person. `serde_json` writes
and reads the lines (decision 9). Some commands exist for
clients that do not own the terminal:

| Command | Function |
|---|---|
| `cty send TEXT`, `send TEXT` | Type TEXT on the CTY (escapes `\r`, `\e`, `\xHH`) |
| `cty send TEXT --when-quiet` | Type TEXT by the rule of a script `send`: when the CTY output is quiet and the guest took the text before it |
| `cty send TEXT --quiet N` | The same, when the CTY output was quiet for N instructions |
| `cty read [--from N]` | The CTY output from byte N, and the next N |
| `expect TEXT [--steps N]` | Wait until TEXT is in the CTY output, at most N instructions |

A `cty send` without these flags types at once, unless texts of
`--when-quiet` or `--quiet` wait: then it comes after them, at once
after the text before it. Thus the texts keep their order.
**[measured]** 2026-11-28: without this rule, the ITS build sent ESC
with `--quiet` and G at once. G came first, MTBOOT did not start
DSKDMP, and the build stopped.

`neoks10 console` and `neoks10 ctl` use the socket. Several clients can
connect at the same time. Each connection has its own position in the
CTY output: an `expect` looks at the output after the last match of that
connection. `ctl --json` prints the reply line as it comes.

A Unix socket path has at most about 107 bytes. `neoks10` uses the path
relative to the current directory if that is shorter.

**Threads and determinism.** One thread owns `Machine` and runs the
instructions. The terminal thread and the socket threads send commands
to it through `std::sync::mpsc` channels and get the replies the same
way. The machine thread does a command between two instructions. A
command that changes the guest (a key, a tape mount) is an input of the
host layer: it gets the instruction count, and `--record` writes it. A
replay thus gives the same run without the terminal or the socket.

- The record file has one line of JSON for each input. Image paths are
  relative to the directory of the record file, so that the record has
  no host directory and works at another place. The last line is the
  `quit`, where a replay ends.
- A replay needs the images in the state at the start of the recorded
  run, so it must run on fresh copies. The record has the SHA-256 of
  each image at its `attach`. If the image of a replay has another
  SHA-256, the replay ends with exit status 1.
- `--record` and `--replay` read each image once to get its SHA-256,
  in the machine thread. A `disk attach` during a recorded run thus
  stops the machine for that time. **[measured]** 2026-11-27, x86-64
  host: the boot script with `--record` took 1.26 s, without it 1.01 s
  (317 MB image). The SHA-256 agreed with `sha256sum`.
- An input from the terminal or the socket gets the count at which the
  machine thread takes it. A second run of the same client can thus give
  other counts; only the replay of its record repeats the run.

**[measured]** 2026-11-27: two runs of a script that boots ITS, logs in
and lists `SYS;` gave identical record files (7 inputs, `quit` at
instruction 137519396) and identical CTY output. A replay of the record
on a fresh copy of the disk gave the same CTY output.

### The control RAM

With `--cpu uop`, the control RAM is state of the machine, as the
memory is. It has the ITS microcode at the start
([`microcode-model.md`](microcode-model.md)). The operator replaces it
as the 8080 does:

- `boot disk` loads the microcode file of the front-end file system
  (8080 `BT`), and `boot tape` the first file of the tape (8080 `MT`).
  With `--keep-microcode`, they keep the control RAM (8080 `LB` and
  `MB`). `boot disk --diag` reads the diagnostic pre-boot (8080 `BT 1`).
- `microcode load FILE` and `run --microcode FILE` load a file of the
  host: a MICRO listing (its U lines), a MICRO load file (`KS10.ULD`),
  or a RAM file of 14000 (octal)
  words in 8 bytes, in 5 bytes of 7 bits (the files of `t10backup`), or
  in 5 bytes of the core dump format. A RAM file must have good parity
  bits in all entries.
- `microcode verify FILE` compares the control RAM with a file, and
  `microcode show` gives its source and the SHA-256 of its RAM file.

A boot or a load is an input of the record: a replay loads the same
file, or boots from the same image. With a control RAM that is not the
ITS microcode, `checkpoint save` gives an error, and the ITS idle loop
of `step_idle` is off. Other short loops still go at once
([`microcode-model.md`](microcode-model.md), "Loops at once"). The
software processor has no control RAM: it skips the microcode file of a
boot, and `microcode load` is an error.

### Debug stops

The operator has three stop conditions, one of each
(`ks10_machine::debug`). Design decision 2026-11-29: the processors in
software have them now, with the commands below. A core in the PL gets
the same function through its watch registers
([`memory-word.md`](memory-word.md), "Watch registers").

| Command | The processor stops |
|---|---|
| `break set exec:ADDR`, `break set user:ADDR` | Before the instruction at the PC ADDR, in that mode |
| `break set ADDR` (`phys:`) | Before the instruction that it fetches from the physical address ADDR |
| `watch set ADDR [--read] [--write]` | After an instruction that reads or writes the physical address ADDR; with `--write`, also after a device write that changes the word. Without a flag, both kinds |
| `cpu stop-at N` | Before the instruction with the count N (N instructions are done) |

`break clear` and `watch clear` remove a condition. A stop count stops
once and is then removed. `cpu show` lists the conditions.

- **The guest sees nothing.** A stop changes no guest state, and the
  instruction count does not move while the processor is stopped. The
  conditions and the stops are not inputs of the record. After a stop,
  `cpu continue` continues and `cpu step N` sets a stop count N
  instructions later; neither is an input of the record. So a run with
  stops has the record of the same run without them.
- **A replay takes the stop commands.** The commands that change the
  guest are refused in a replay; the stop commands, `cpu continue` and
  `cpu step` after a stop, `mem examine` and `cpu show` work. With the
  control socket, `neoks10 console` from a second terminal debugs a
  replay at any instruction count.
- **A breakpoint stops once.** After a stop at a breakpoint, the
  instruction runs when the processor continues.
- **The references that a watch address sees** are those of the
  program: data reads and writes, also with a cache hit in the
  microcode-level model. The fetch, an accumulator (0 to 17), and the
  references of the processor or of the microcode to the page tables,
  the interrupt vectors and the process tables (VMA PHYSICAL) do not
  match. A device write matches if it changes the word: the processor
  compares the word before and after each instruction. A device write
  of the same value does not stop it.
- **The microcode-level model** compares the PC with a breakpoint on
  the PC at each instruction boundary. A breakpoint on a physical
  address matches at the memory cycle of the fetch, which ends in the
  first microinstruction of the instruction: the model stops there,
  before the instruction does more. The software processor compares the
  physical address of the fetch before the instruction.
- **The passes of the idle loop at once** do not pass a stop. With a
  breakpoint or a watch address, the passes run one by one; a stop count
  limits the passes at once.

**[measured]** 2026-11-29, x86-64 host, `make mips`: 27.65 to 27.93
MIPS before the stop conditions (commit bd870e6), 26.38 to 28.62 MIPS
after, with no condition set, and the same count of instructions.

### Checkpoints

A checkpoint is the state of the machine at an instruction boundary
([`checkpoint.md`](checkpoint.md) gives the design and its uses). Both
processors make and load them. A checkpoint of one processor loads into
the other one: the file has only the state of `spec/state.toml`, which
both have.

- The microcode-level model makes a checkpoint at an instruction
  boundary or in the halt loop. A stop at a breakpoint on a physical
  address is in the middle of an instruction, so a save there stops with
  an error.
- A load into the model starts it as
  [`microcode-model.md`](microcode-model.md), "Start at an instruction
  boundary", gives. If the processor did not run, the model stays in the
  halt loop, and `cpu continue` continues at PC.
- The two processors take a 1 ms tick at different instructions
  ([`microcode-model.md`](microcode-model.md), "Time and the boot of
  ITS"). A run that loads the checkpoint of the other processor thus
  goes on with the same guest program, but its state is not that of a
  run on the processor that saved it.

| Command | Effect |
|---|---|
| `checkpoint save FILE` | Writes FILE and a copy of each image. The guest goes on |
| `neoks10 run --checkpoint FILE` | Starts the run from FILE |

**The file** has three parts:

1. the line `neoks10 checkpoint`;
2. one line of JSON: the format version, the SHA-256 of
   `spec/state.toml`, the processor that made it, whether the processor
   runs, the state hash, the processor state of
   [`state.md`](state.md), the state of the console and of each device,
   and the list of the images;
3. the memory, each word as 8 bytes, least significant first (as in a
   disk image).

The memory of 512 Ki words thus takes 4 MiB. Design decision 2026-11-29:
no compression, so the file needs no new crate. The commit of the
emulator is not in the header, because the build has no such value. The
format version and the SHA-256 of `spec/state.toml` identify the form.

**Images.** `checkpoint save` copies each attached image to
`FILE.disk0`, `FILE.tape2` and so on, and puts the SHA-256 of each copy
into the header (design decision 2026-11-29: a copy at each save,
decision 3 of [`checkpoint.md`](checkpoint.md)). The devices write the
images directly, so the image on the host is that of the boundary. A
save writes no file over: if FILE or a copy exists, the save stops
before it writes.

**A load** reads FILE and checks it:

- If the format version or the SHA-256 of `spec/state.toml` differs, the
  load stops. The checkpoint must then be made again from its recipe.
- If the state hash of the file or the SHA-256 of a copy differs, the
  load stops.
- A read-only image runs on its copy. A writable image runs on a new
  working copy `FILE.disk0.run`, made again at each load. Thus a run
  never changes the checkpoint, and each load starts from the same
  state.
- The page table of the pager is cleared. The run fills it again.
- The CTY output of the checkpoint goes to the terminal or to stdout
  first, as for a terminal that comes late.
- `run --stats` counts the instructions from the point of the checkpoint.

`run --checkpoint` takes the images, the boot and the rate from the
checkpoint. If the configuration or the options give one of them, `run`
stops with an error. The DZ11 lines and the control socket of the
configuration work as in other runs. The connections of the host are not
in a checkpoint: after the load, no DZ11 line has a connection, and the
state of each line in the guest is that of the checkpoint.

**Record and replay.** The load is the first input of a record after
the processor (`--cpu`), with the path of FILE relative to the record and its
SHA-256. A replay loads FILE again. If FILE differs or the load fails,
the replay stops with exit status 1. `checkpoint save` is not an input:
it is possible in a replay, so a replay can make checkpoints of a
recorded run at any instruction count.

**Not in a checkpoint**: the stop conditions of the operator ("Debug
stops"), the record, a script, and the connections of the host.

`make its-checkpoint` (part of `make its-boot`,
`tests/its-boot/checkpoint.sh`) boots ITS on each processor and saves a
checkpoint when ITS is up. Each checkpoint loads into each processor,
the run does the same steps, and a replay repeats that run. Each run
must list `SYS;` with the CTY output of the first run. If the processor
is the same, the state hash and the disk image at the end must also be
those of the first run.

**[measured]** 2026-11-29, `make its-checkpoint`: the four pairs list
`SYS;` with the CTY output of the first runs. The runs on the software
processor end at instruction 137369699 and those on the model at
137370648. A likely reason is the tick: the CTY output that a step of the
script waits for comes at another instruction **[estimate]**.

### Scripts

A script file has operator commands, one for each line. A line that
starts with `#` is a comment. Two commands are for scripts:

- `expect TEXT [--steps N]`: wait for TEXT in the CTY output. N is a
  number of instructions, not a wall-clock time (default 1000000000).
  If the text does not come, the script stops with an error.
- `send TEXT`: type TEXT on the CTY.

A script starts with `run --script FILE`, or with `script run FILE` at
the prompt or on the socket while the machine runs. `script show` gives
its step, and `script stop` ends it. One script runs at a time. A script
that starts later looks only at the CTY output after its start.

The machine thread runs the script, so its timing depends only on the
guest:

- While an `expect` waits, the thread looks at the CTY output after each
  instruction that prints. The match has the count of that instruction.
- A `send` comes after the previous step of the script, when the CTY
  output is quiet ("Input without loss"). If the output does not stop
  within 1000000000 instructions of the previous step, the script stops
  with an error.
- Other commands run at once, at the count of the previous step.
- If a step of a `run --script` script fails, `run` ends with exit
  status 1 and names the file and the line. If a step of a `script run`
  script fails, only the script stops, with a message: the other users
  of the system go on.
- `cpu halt` ends the `expect` commands that wait: the instruction count
  does not move while the processor is stopped.

#### Input without loss

Design decision 2026-11-28.

- **The queue.** Host input to the CTY goes into a queue. The next
  character goes to the guest only when the guest took the previous one.
  The queue exists: `console.rs`, `poll`, with a gap of `INPUT_GAP`
  instructions.
- **The rule for "taken".** The guest writes 0 into word 32 (`8CTYIN`).
  All readers do this **[its]**: ITS (`its.1652`, `CLKBKS`), DSKDMP
  (`dskdmp.217`), NSALV (`nsalv.261`) and MTBOOT (`mtboot.177`). So does
  the DEC diagnostic monitor (KLAD sources, `SUBSMM.MAC`, `$CYTYI`)
  **[manual]**. The 8080 itself does not wait: it overwrites word 32
  (`hcore.m80`, `TENCHR`) **[its]**. The queue is a host policy.
- **ITS.** With the queue, a `send` to ITS needs no fixed delay.
- **The DEC diagnostic monitor still needs one.** Before each output
  character, `$TOUTB` reads word 32, clears it, and drops a character that
  is not a control character (`SUBSMM.MAC`, `$TOUTB`, `$CYTYI`, `$TOUB2`)
  **[manual]**. A character that arrives while the monitor prints is
  taken and lost, so the queue alone does not keep it. An answer must
  come after the monitor ends its output and waits for input (`$HEAR`).
  The scripts match the start of a prompt, so the wait must also cover
  the rest of the line.
- **The wait.** An answer waits until the CTY output is quiet: no
  service of the 8080 is due, and no character came for
  `ks10_machine::console::QUIET` instructions (`Console::quiet_at`). A
  `send` of a script and `Script::answer` of the tests use it.
- **The number.** **[measured]** 2026-11-28, `make diag-soft` with other
  values of `QUIET`: with 53 or less, the monitor loses the answer of
  DSKAI and prints the prompt again; with 56 or more, all programs pass.
  So the monitor reaches `$HEAR` about 55 instructions after the last
  character of a prompt. Between two characters of a line, the service
  of the 8080 is due, so the output is not quiet there. `QUIET` is 10000
  instructions (10 times `OUTPUT_DELAY`), a margin over the measured
  value **[estimate]**.

The ITS build of `its/` and `make its-boot` use scripts. The waits count
instructions, so a script gives the same result on a slow host.

#### The ITS build

The ITS build drives the emulator with these operations
(`build/pdp10-ks/build.tcl` and `build/ks10/include.tcl` of the ITS tree):
start the machine, attach a tape image to a unit, make a new tape, boot
from a tape unit, boot from the disk, and quit. `its/build/neoks10/`
holds the part of the build for `neoks10`, as `build/neoks10/` of the ITS
tree (AGENTS.md):

- `neoks10.toml` is the machine: the disk `out/neoks10/rp0.dsk`.
- `build.tcl` has the procedures of `build/pdp10-ks/build.tcl`. The
  terminal of `neoks10 run` is the CTY. The operator commands go to the
  control socket with `neoks10 ctl`, so the build needs no escape
  character. The tape units are those of the SIMH build: 0 for the
  tapes to read and to write, 1 for `salv.tape`, 2 for `dskdmp.tape`.
- The procedure `type` of `build/build.tcl` waits 0.1 s before each
  text and 0.03 s after each character, in host time. Then it waits for
  the echo of the character. `build.tcl` replaces it. It keeps a wait
  before the text, sends each character with `cty send`, and waits for
  its echo, but not 0.03 s more. `NEOKS10_TYPIST=no` keeps the original.
- The echo of a character shows that the guest read it, so the next
  character can follow. For the first character of a text there is no
  such signal: a program can be at work without output, or about to
  discard the input. Design decision 2026-11-28: keep the length of the
  wait of the original there, but in virtual time. The first character
  goes with `cty send --quiet 3400000`: 3400000 instructions are 0.1 s
  of SIMH at 34 MIPS (`make mips`). With `--pace normal`,
  `NEOKS10_WAIT=host` keeps the 0.1 s of host time.
  **[measured]** 2026-11-28, shorter waits that failed:
  - One `cty send` for the whole text: a command to EMACS ran, but its
    echo line was not in the output. The echo wait of `type` then took
    characters of the output after it, `:EJ` too, and the next `respond
    ":EJ"` timed out. The cause is an **[estimate]**: EMACS does not
    show its echo while input waits.
  - Quiet CTY output for 10000 instructions before the first character:
    the guest took `:vk` after `:login db`, but it did not echo. With
    100000 instructions, the same happened after ADVENT took ^Z and
    stopped with an I/O channel error. The cause is an **[estimate]**:
    the text came while the guest worked without output, and DDT
    discarded it when it printed the error. While the guest works, the
    0.1 s of the original are millions of instructions.
  - The idle loop of ITS as the signal: MTBOOT, DSKDMP and the Salvager
    have no idle loop. They read word 32 in a loop.

`make its-build KS10_ITS_DISK=PATH` runs the build in
`build/its-build/`. It needs the input tapes of the ITS build in the
directory of `KS10_ITS_DISK`. The work directory has a copy of `build/`
of `3rdparty/its` with `its/build/neoks10/`. The build runs with
`--cpu soft --pace fast --mips 30`. `ITS_BUILD_CPU`, `ITS_BUILD_PACE`,
`ITS_BUILD_MIPS`, `ITS_BUILD_WAIT` and `ITS_BUILD_TYPIST` change the
processor, the pace, the rate, the wait before a text and the typing. At `--mips 1`, the build stops in
MUDDLE ([Time](#time)).

`make its-build` is a test of the full system (AGENTS.md). It passes if
the build prints `MAIN BUILD SCRIPT DONE`. It is not a measurement of
speed: `make mips` measures the speed. **[measured]** 2026-11-28, one
run each:

| Settings | Wall time |
|---|---|
| `--pace fast --mips 30`, a wait of 3400000 instructions | 1063 s |
| `--pace normal`, a wait of 0.1 s of host time | 4135 s |

**[measured]** 2026-11-28, one more run with `--pace fast --mips 30`
and `run --stats` (1029 s of wall time): the two runs of `neoks10` did
31921602889 instructions one by one and 936886541693 passes of the idle
loop at once. Thus, with `--pace fast`, the soft core works for most of
the wall time.

### DZ11 lines

Each of the 8 lines of the DZ11 has its own TCP listener. A user who
connects to the same port again thus gets the same ITS terminal.

- `[dz11] listen = "HOST:PORT"` in the configuration gives the address
  of line 0. Line k listens on PORT + k. Without `[dz11]`, no line
  listens.
- `dz line N listen HOST:PORT` gives one line a listener while the
  machine runs; `dz line N close` stops it. `dz line N disconnect` ends
  the connection. `dz show` lists the lines.
- A line takes one connection at a time. A second client gets
  "line N is busy" and the connection closes.
- The protocol is Telnet (RFC 854) in character mode. At the start,
  `neoks10` sends WILL ECHO, WILL SUPPRESS-GO-AHEAD and DO
  SUPPRESS-GO-AHEAD; ITS echoes. Received commands are removed. CR LF
  and CR NUL become CR. A data byte 255 goes out as IAC IAC.
- `neoks10` holds at most about 64 KiB of output for a client that does
  not read (`HOLD_HIGH`; the socket buffer of the host comes on top).
  Above it, the line holds its output: the transmit scanner passes over
  the line, as if its transmitter were busy, and ITS waits. At 32 KiB
  (`HOLD_LOW`) the line goes on. No output is lost. The hold and its end
  are inputs of the host layer (`dz_hold` in a record).
- In `--pace normal`, a line sends about 1 character for each 1000
  instructions (`CHAR_TIME`), at the full speed of the guest: about
  20000 characters a second on the x86-64 host, not 960 as at 9600 baud
  (see [To do](#to-do)). **[estimate]** Basis: the ITS boot with
  `--no-idle` did 138 million instructions in 6.1 s.
- A connection sets the carrier of the line, and its end clears it.
  ITS does not read the modem status of the DZ11 **[its]** (its.1652
  and ts3tty.402 have no reference to `%DZRMS`). For ITS the lines are
  thus hardwired terminals: after a disconnection, the job of the line
  stays, and the next connection gets it.
- The machine thread decides about each connection. A connection, its
  input and its end are inputs of the host layer, so `--record` writes
  them and a replay repeats them. A replay takes no connections.
- A run that takes requests (a terminal, the control socket or
  `[dz11]`) ends only with `quit`.
- The default addresses are on the loopback interface (decision 4). A
  listener on another interface needs an explicit address in the
  configuration file or in a console command.

**[measured]** 2026-11-27, with `[dz11] listen = "127.0.0.1:10004"`:

- A client on line 0 typed Ctrl-Z, `:login` and `:listf sys;`, and got
  the listing. ITS sent 7-bit characters. After a new connection to the
  same port, a CR gave `Flushed` and the DDT prompt of the same job.
- The `telnet` program of the host, in a pseudo terminal: each typed
  character came back once, and Enter gave one new line. The user
  logged in and copied a file (`:copy`).
- That run with `--pace fast --record`, and its replay on a fresh copy
  of the disk: the same CTY output and the same disk image.

### Configuration file

The configuration file names the machine and the attachments. An example
in TOML:

```toml
[machine]
memory_kwords = 512
cpu = "soft"
instructions_per_ms = 1000
# microcode = "ks10.ram"   # cpu = "uop" only
# idle = false             # as run --no-idle

[disk.0]
type = "rp06"
image = "rp0.dsk"

[tape.0]
image = "minsys.tape"
read_only = true

[dz11]
listen = "127.0.0.1:10004"

[control]
socket = "neoks10.sock"
```

`[control] socket` is the path of the control socket.

`[boot]` names the device of a boot at the start: `device = "disk"` or
`"tape"`, `unit`, and the flags `diag` and `keep_microcode` of `boot disk`
and `boot tape`.

The defaults keep all network listeners on the loopback address. A
listener on a LAN needs an explicit address.

The keys of `[machine]` describe the machine, so they take effect at the
start of the run only. Design decision 2026-11-29: the configuration
file has no separate class of start-only keys. `run` reads the file
once, before the first instruction, so each key of the file is a
start-time setting. An operator command changes the running machine. A
key that the command line also sets (`cpu`, `instructions_per_ms`) has
the command line value. A replay takes the processor and the rate from
its record, not from the file.

### Tests

- Each instruction: random differential runs against the reference
  emulator; see [Differential runs](#differential-runs).
- The DEC KS10 diagnostics (`make diag`); see [Diagnostics](#diagnostics).
- `make its-boot KS10_ITS_DISK=PATH`: PATH is `rp0.dsk` of the ITS build
  (`pdp10-ks`); `dskdmp.tape` and `minsys.tape` are in the same
  directory. The target works on copies in `build/its-boot/`.
  1. The tests of `emu/ks10-core-soft` that need the images: the boot and the
     listing of `SYS;`, the idle loop, the device work between events
     (`next_event`), the tapes.
  2. `neoks10` runs `tests/its-boot/boot.script` (boot, login, `:listf
     sys;`) with `--record`. The output must have `FREE BLOCKS`.
  3. A replay of the record on a fresh copy must give the same CTY
     output.
  4. `make its-checkpoint` saves and loads checkpoints on both
     processors ("Checkpoints").
  Steps 2 and 3 run with `--cpu soft` and again with `--cpu uop`.
  The record is not in git: it belongs to the image of one ITS build
  (the record has its SHA-256). A script with an `expect` that fails
  makes the target fail.
- `make mips KS10_ITS_DISK=PATH`: the speed of a processor, by default
  the soft core (`MIPS_CPU=soft`; `MIPS_CPU=uop` for the
  microcode-level model). `neoks10` runs `tests/mips/mips.script` three
  times with `--stats`: the boot of `make its-boot`, a login, and the
  assembly of STINK with MIDAS. The number of instructions is the same
  in each run, so the rates compare.
  **[measured]** 2026-11-29, x86-64 host, commit f550099 with
  `MIPS_CPU`: the soft core did 23384751 instructions at 27.65 to
  27.93 MIPS, and the model did 23748816 instructions at 0.88 to 0.95
  MIPS, in three runs each. The two processors do not run in step, so
  their counts differ.
  **[measured]** 2026-11-28, x86-64 host, commit of `make mips`:
  23384751 instructions, 18.36 to 18.96 MIPS in three runs.
  **[measured]** 2026-11-28, after commit ce291d9: 30.16 to 31.30
  MIPS in three runs. With `--no-idle`, the same run does 141760364
  instructions in 3.26 s, 43.4 MIPS.

  A comparison with SIMH `pdp10-ks` **[measured]** 2026-11-28, x86-64
  host, the commit of `oracle/sims.pin`:

  - Method: a local copy of SIMH counts the instructions. It also adds
    the host time between the entry into the idle loop and the exit
    from it. The idle loop has the condition of SIMH (`kx10_cpu.c`, the
    test before `sim_idle`). This change is not in the repository.
  - SIMH runs the same script with its `expect` and `send` commands and
    `set cpu noidle`. The time outside the idle loop is the total time
    less the time in the loop. It includes the events of SIMH in that
    time. Each build ran once.

  | Program | Instructions outside the idle loop | Time | MIPS | MIPS in the idle loop |
  |---|---|---|---|---|
  | SIMH, `-O2` (the build of the ITS tree) | 31585924 | 0.917 s | 34.4 | 65.0 |
  | SIMH, `-O2` and LTO | 32893742 | 0.881 s | 37.3 | 76.0 |
  | `neoks10`, soft core | 23384751 | 0.75 to 0.78 s | 30.2 to 31.3 | about 47.5 |

  - The two programs do not run the same instructions. The clock of
    SIMH follows the host clock, so ITS gets other interrupt times and
    other I/O times.
  - A first run of the `-O2` build, with the counter but without the
    time, did the idle loop at 47 MIPS. Thus the rate of SIMH in the
    idle loop changes much with the build.
  - The run to `:KILL` takes 137.7 s on SIMH and 0.77 s on `neoks10`.
    In about 140 s of KS10 time, ITS waits (for the time from the
    network, for example). SIMH waits in host time. `neoks10` does the
    idle passes at once (see "The idle loop" in [Time](#time)).
- `make its-build`: build ITS from source with the scripts of `its/`.

### Differential runs

The reference emulators are submodules of `3rdparty/its`, at the
commits of the pin files in `oracle/`:

| Emulator | Pin | Patch | Program | Variable |
|---|---|---|---|---|
| SIMH `pdp10-ks` | `sims.pin` | `sims-trace.patch` | `build/oracle/sims/BIN/pdp10-ks` | `KS10_ORACLE` |
| KLH10 `kn10-ks-its` | `klh10.pin` | `klh10-trace.patch` | `build/oracle/klh10/tmp/bld-ks-its/kn10-ks-its` | `KS10_ORACLE_KLH10` |

`make oracle` copies each one into `build/oracle/`, applies its patch and
builds it; KLH10 gets the configuration of the ITS tree. A patch adds one
record for each instruction fetch outside an interrupt or a UUO cycle: the
PC word and the 16 ACs. `KS10_TRACE` names the file. `KS10_TRACE_FROM`
is the PC of the first record, because SIMH runs a loop at 100 at
start-up to measure its speed. KLH10 takes its debug loop (`apr_walk`)
when `KS10_TRACE` is set.

`emu/ks10-core-soft/tests/oracle.rs` runs the cases against each emulator that a
variable names. `make check` runs 2000 cases against each emulator that
`make oracle` built, and says SKIPPED for a missing one.

1. A seed gives one case: one instruction at 1000, two HALTs, the 16 ACs,
   and the words at E and E + 1. E is a direct address outside the code.
2. Both emulators run the case from executive mode, with flags 0, no
   paging and no interrupts. A reference emulator runs 500 cases in one
   process. E and E + 1 are not in the halt status block (500 to 520),
   which the HALT of `emu/ks10-core-soft` writes.
3. The test compares the records before the instruction and before the
   HALT, the record count, and the words at E and E + 1.
4. A case that found a difference goes into `tests/oracle/cases` as
   words, so that it does not depend on the generator.

The instructions come from `spec/` (`pdp10::instructions`). These are not
in the cases:

- Jumps, XCT, EXTEND, the stack and byte instructions, BLT, the
  instructions of the previous context and the I/O instructions.
- The cases of [`impldef.md`](impldef.md) with the value `skip` for an
  emulator (`pdp10::impldef`). For SIMH: CIRC, which SIMH does not have on the KS10;
  FDV and its forms, because SIMH fails a DSKCB test and differs in bit
  35 for many normalized operands; ASH and ASHC left shifts of many
  places, the shift count -256, IMUL products of magnitude 2^35 + 1 to
  2^36 - 1 with a negative sign, IDIV of -2^35 by 1 or -1, DIV of -2^70
  by 0.
- For KLH10: HLLE of a positive source with a bit of 1 to
  3 set; DIV with a high word of the magnitude equal to the divisor.
- Each of these has its entry in `docs/discrepancies.md`, and the table
  decides from the inputs only. The test counts the cases that no named
  emulator compares; with both emulators, the count must be 0.
- `tests/oracle/cases` also has directed cases for operands that the
  generator does not reach: ASHC of -1 by 70 and 71 places, and the
  shift count -256.
- Unnormalized floating point operands. The operands of FAD, FSB, FMP,
  FIX, FSC and of the double forms are normalized, with exponents that
  differ by 60 or less (`docs/unknowns.md`).

Paging, traps and interrupts are not compared. The diagnostics, the ITS
boot and the unit tests check them.

**[measured]** 2026-11-27, x86-64 host, 100000 seeds: SIMH 97257 cases
and KLH10 99745 cases, 0 differences, 242 s for both (KLH10 takes 19 s).
2000 cases take 5 s. `KS10_ORACLE_NOSKIP` also runs the cases of `skip`:
then 807 of 100001 cases differ from SIMH, 744 of them FDV. The runs
found two faults of `emu/ks10-core-soft`: IMUL of -2^35 by -2^35 gave 0, not
400000,,0 (`muldiv.rs`; SIMH), and ASH of a negative number by more than
35 places set no Overflow (`shift.rs`; KLH10). Without the Overflow flag
of an addition, 11 of 1958 cases differ from SIMH and 13 of 1995 from
KLH10.

### Diagnostics

The diagnostics come from `ks_diag_gs.tap.bz2` (third-party.lock). They
stay in `references/` and in build output, never in git: their files
carry the license text of DEC.

**How a diagnostic runs.** On a real KS10, the diagnostic monitor `SMMON`
loads the programs from a TOPS-10 or TOPS-20 disk pack, or `SMMAG` loads
them from the diagnostic magnetic tape `DSXLA` **[manual]** (`SMMON.TXT`
and `DSXLA.INP` on the tapes). This project has neither medium. The
programs can also run alone **[manual]** (`DSKAA.TXT`, sections 3.1 and
3.2; `DSKCA.TXT`, section 3.1):

- `DSKAA` to `DSKAH` need only the console. They start at 30000. An
  error is a `HALT`, and word 30047 (`PASCNT`) counts the passes. The
  program runs until it is stopped.
- The other programs, `DSKAI` and later, need the subroutine program
  `SUBSM` in memory. It prints the messages on the console terminal
  through the 8080 words. `SUBSM.SAV` ends with `JRST 2000`; the program
  is loaded after it and starts at 30000.
- At the start, `SUBSM` asks `TTY SWITCH CONTROL ? - 0,S OR Y <CR> -`.
  The answer `0` selects all switches 0, which is the full test
  (`DSKCA.TXT`, sections 3.2 and 3.3). The answer `Y` asks for the left
  and right half of the switches in octal (`DSKAM.TXT`, section 3.2).
- With all switches 0, `SUBSM` enables the pager with `WREBR`
  **[measured]** (2026-11-27, `emu/ks10-core-soft` diag example: `WREBR` at 3753
  with E bit 22 set). It expects the KI style paging of the DEC
  microcode, which the ITS microcode does not have. The switch `INHPAG`,
  left half 000100, inhibits paging and traps (`DSKAM.TXT`, section 4.0).
  So the answers are `Y`, `000100` and `0`.
- After each pass, `SUBSM` prints `END PASS n.` (decimal) **[measured]**
  (2026-11-27, `DSKAI` to `DSKAM` in `emu/ks10-core-soft`).
- `SMCPU.CMD` lists the processor diagnostics in the order in which the
  monitor runs them.

**`make diag`.** It needs the tape from `make references` and the
submodule `tools/tapeutils` of `3rdparty/its` (`git -C 3rdparty/its
submodule update --init tools/tapeutils`). The files stay in
`build/diag/`.

1. The target builds `t10backup` of tapeutils and extracts the files of
   the tape. A `.SAV` file is a list of blocks (`-count,,address-1`, then
   the words) and ends with `JRST start`.
2. `emu/ks10-core-soft/tests/diag.rs` reads the run file `SMCPU.CMD`. Each line has
   the name, the passes, the right half of the switches and the
   iterations in octal **[manual]** (`SMMON.TXT`, section 5.0). Each
   program runs for the iterations of its line, in its own thread.
3. `DSKAA` to `DSKAH` run alone from 30000. Such a program passes if it
   does not halt and `PASCNT` reaches the iterations.
4. The other programs run under `SUBSM`, from 30000. The answers to the
   switch questions are `Y`, the left half (`000100`, `INHPAG`; `000110`
   for `DSKBA`) and the right half of the run file. `DSKBA` needs
   `OPRSEL` (000010) too: without it, the program limits memory to 32K,
   and with `INHPAG` it gets too little memory. Each answer comes when
   the CTY output is quiet after its prompt: a character that comes while
   `SUBSM` prints is read as a control character and lost **[measured]**
   (2026-11-27, trace of the CTY output loop of `SUBSM`; "Input without
   loss" has the number). Such a program
   passes if it does not halt, prints `END PASS n.` for n = the
   iterations, and prints no `ERROR`.
5. A program of the run file without a decision in `diag.rs` fails the
   test. The programs that do not apply are listed below.

**Reference runs [emulator]** (sims `pdp10-ks` 9556eca0, `set cpu its`,
`load -c` of the extracted files, 2026-11-26):

- `DSKAA` ran for 120 s of host time without a halt. `PASCNT` was
  14162641 (octal) at the end.
- `DSKCA` with `SUBSM` printed its title, took the answer `0` and ran for
  60 s without a halt or an error message. The end of a pass was not seen
  in that time.
- The title of `DSKCA` gave `CPU#=4097`, `MCV=416` and `MCO=570`. These
  values of `APRID` differ from the ITS microcode (`docs/discrepancies.md`).

`make diag` has two parts. `make diag-soft` runs the programs on
`ks10-core-soft`, with the results below. `make diag-uop` runs them on
`ks10-core-uop` with the ITS microcode and with the DEC microcodes V117,
V123 and V130. It also boots the TOPS-10 tape and runs DSXLA
([`microcode-model.md`](microcode-model.md), "DEC diagnostics on the
DEC microcode").

**`make diag` [measured]** (2026-11-27, x86-64 host, 3.7 s for all; on
that date, `make diag` ran the programs on the software processor only):

- `DSKAA` to `DSKAG` reached 64 passes (`SMCPU.CMD`: iterations 100
  octal) in 40000 to 130000 instructions, `DSKAH` 8 passes in 230000.
- `DSKAI` to `DSKAM` and `DSKCA` to `DSKCE` printed `END PASS 64.` after
  2.5 to 2.7 million instructions, `DSKCF` after 5.8 million.
- `DSKCG` ran tests 1 to 8 (MUUO traps, CMPS, MOVS, CVTDB, CVTBD, EDIT)
  with no error message, and stopped at test 9 (see below).
- `DSKBA` printed `END PASS 1.` after 85 million instructions.
- A test of the test: without the flag `AROV` of an overflow, `DSKAD`
  halted at 032756 and `DSKCF` printed an error message.

**Which programs apply.** The programs are for the DEC microcode:

- `DSKEA` and `DSKEC` test the paging of the DEC microcode, which the ITS
  microcode does not have.
- `DSKEB` tests the cache. Its AC block test passes. Its cache tests
  measure the hits with `RDTIME`. The time base counts instructions,
  not microcycles, so a page takes the same time with and without hits
  ([`microcode-model.md`](microcode-model.md), "DEC diagnostics on the
  model").
- `DSKCG` test 9 (page fail recovery) sets up a DEC page table
  **[manual]** (DSKCGM.MAC, PAGSET).
- `SUBSM` clears UBR with `DATAO PAG,[LLDUSB,,400000]` **[manual]**
  (SUBSM.SEQ, line 1959). In the DEC format, bits 23 to 35 are a page
  number, so the UPT is at 0 (PARAM.KSM, "DATAO PAG 010 ASSIGMENTS"). The
  ITS microcode takes bits 16 to 35 as the address **[microcode]**
  (inout.50, WRUBR), so the UPT is at 400000. The `DSKCG` test
  writes the ITS form, 100000,,0, into the literal at 7103.

`make diag` leaves out the programs and tests that do not apply. On the
microcode-level model with a DEC microcode, all of them apply but DSKEB
([`microcode-model.md`](microcode-model.md), "DEC microcode"). For the
other programs, a difference that comes from the ITS microcode goes into
`docs/discrepancies.md`, with the instruction and the two behaviours.

**Second round: memory and device diagnostics.** These programs of
`ks_diag_gs.tap.bz2` are not in SMCPU.CMD. Except DSKDA, no tape has
their documents, so each run starts from the questions that the program
asks. They ran on the microcode-level model with the DEC microcode V117,
under SUBSM with all switches 0, with an empty scratch RP06 image on
unit 0 and an empty scratch tape on transport 0 **[measured]**
(2026-11-29):

| Program | Function (its title) | State |
|---|---|---|
| DSKDA | CPU and memory reliability | Passes with `INHBLT` ([`microcode-model.md`](microcode-model.md)); `tests/diag.rs` |
| DSMMB | BLT and floating 1-0 memory exerciser | `END PASS 1.` after 74697225 instructions, no error; `tests/diag.rs` |
| DSMMC | Fast AC diagnostic | `END PASS 1.` after 8203102 instructions, no error; `tests/diag.rs` |
| DSMMA | 1024K memory diagnostic | No pass and no output after 300 million instructions: a loop in AC 6 to 13 writes memory with a step of 4000 |
| DSMMD | Memory diagnostic | Asks for the test selection; not run to a pass |
| DSDZA | DZ11 | Finds the DZ11 (3760010, vector 340, BR 5); then "AFTER XMITTING CHAR RDONE DID NOT SET" in each transmit and receive test |
| DSUBA | Unibus adapter exerciser | On adapter 1: test 10, "TIMOUT AND NED DID NOT BOTH SET ON WRITING TO A NON-EXISTENT DEVICE"; tests 11 to 15, 21 and 22, the wrap-around transfers, fail with a page fail and NED |
| DSRPA | RP06 and RH11 basic drive diagnostic | Finds drive 0; 179 error messages in about 10 tests, for example test 11, "RHCLR IS NOT CLEARING C00-C06 REG-11" |
| DSTUA | TM02/TM03 and TU45 basic device diagnostic | Asks for the TM03 numbers and the slave type; not run further |

The errors of DSDZA, DSUBA and DSRPA are in the device model of
`emu/ks10-machine`, which both processors use: the maintenance loop of
the DZ11, the time-out bit and the wrap-around of the Unibus adapter,
and registers of the RH11 and the RP06. Each one needs a check against
the DEC manuals before a change ("To do").

**The diagnostic magtape DSXLA.** On a real KS10, the monitor `SMMAG`
loads the diagnostics from the diagnostic magtape DSXLA, which `SMTAPE`
writes (`DSXLA.INP`). `emu/ks10-core-uop/tests/dsxla.rs` makes that tape
from the files of `ks_diag_gs.tap.bz2`:

- The order of the files is the directory `SMTAPE.MTA` of the same tape:
  74 files, from `SMTAPE.RAM` (the microcode), `SMTAPE.RDI` (the
  read-in bootstrap), `SMBC2`, `SMMAG` and the directory itself to the
  diagnostics. A record of the directory has the number of its first
  file, three words for each file, and a checksum word **[manual]**
  (`SMMAG.MAC` of the KLAD sources, `LOOKUP`, `LDDIR`, `DIRCK`).
- Each file is a tape file of records of 512 words (`MAGRCD`), in the core
  dump format. `SMMAG` finds a file by the number of tape marks from the
  load point. Text files are 7-bit bytes, five to a word.

**[measured]** 2026-11-29, the microcode-level model:

- `MT` loads `SMTAPE.RAM` into the control RAM: the words of `KS10.RAM`
  (V117). The read-in bootstrap spaces to the next file, loads `SMBC2`
  and starts it at 3000; `SMBC2` loads `SMMAG` and starts it at 20004.
  `SMMAG` prints `* SMMAG [DSQDE] - DECSYSTEM 2020 DIAGNOSTIC MAGTAPE
  MONITOR - VER 0.3 *`.
- At `SMMAG CMD -`, the answer `SMCPU.CMD` runs that command list from
  the tape, with the switch "halt on error" (`SMMAG.TXT`, 3.3). `SMMAG`
  loads `SUBSM`, then each program of the list in order, from DSKAA to
  DSKEA, with no error message, in 17494651 instructions in total.
  DSKEB fails its first cache test, "CACHE HITS WHEN MISSES EXPECTED",
  for the reason of "Which programs apply" in
  [Diagnostics](#diagnostics), and `SMMAG` halts.
- A test of the test: without the check of the user bit of a page table
  entry (`page_fails`), the microcode did no instruction for 10 million
  microcycles in DSKEA, and the test failed. The test stops a run after
  10 million microcycles without an instruction, as `tests/diag.rs`
  does: without that limit, a run of this kind did not end.

A record of odd length has a pad byte in the SIMH format **[emulator]**
(sims 9556eca0, `sim_tape.c`, `sim_tape_wrrecf`). **[measured]**
2026-11-29, the first version of `tests/dsxla.rs`: without the pad byte,
the bootstrap read the tape out of step and halted at 1002.

### Processor model

The software processor in `emu/ks10-core-soft` follows the contract of
[`conformance.md`](conformance.md): levels A and B. These parts are
modelled as hardware state, not as microcode steps:

- The page table of the pager (512 entries, one for each DEC page). The
  microcode refills an entry from the ITS page tables and clears the age
  bit (`itspag.98`). Sweeps and `CLRPT` clear entries.
- AREAD: before an instruction runs, the reference to E is checked as
  the DROM fields READ, TEST and WRITE give. So a page failure comes
  before a change of the flags.
- The trap cycle, the one-proceed trap, the page fail trap, the halt
  status block, the 1 ms clock, and the PC sample table.
- The I/O instructions reach the I/O address space. With no devices, each
  reference is a page failure with "no IO register".

Differences from the microcode. Design decision 2026-11-28:
`emu/ks10-core-soft` does not copy the microcode-level model. Its sources
are the manuals, the DEC diagnostics and the needs of ITS. The reason:
this processor does not run the microcode, and the microcode can have
behaviour that is not intended. Each difference from the model is a case
of [`impldef.md`](impldef.md) or an item of level C of
[`conformance.md`](conformance.md):

- Level C: EXTEND runs to the end in one step. After a page failure
  inside it, the ACs go back to their values at the start. The microcode
  keeps the work done (`extend.4`, "PAGE FAIL CLEANUP"). The second try
  gives the same result, because the strings must not overlap (PRM 2.12).
- Level C: the halt status block has 0 in the words of microcode
  temporaries ([`conformance.md`](conformance.md)).
- The program flags follow the PRM where the microcode differs
  (design decision 2026-11-28):
  - An instruction only sets Trap 1 and Trap 2. The microcode loads both
    at each flag word. Level B, case `trap-flags-clear`.
  - DMOVN and DMOVNM set no carry flag for a low word not 0 (case
    `dmovn-carry`, level B).
  - DMUL sets no carry flag; (-2^70)^2 sets Overflow and Trap 1 (case
    `dmul-carry`, level B).
- The case `pfw-address-high`: bits 16 and 17 of the page fail word of a memory reference are 0. The
  microcode keeps VMA 16 and 17 there **[microcode]** (`itspag.98`,
  `PFMAP`, `ADDRESS HIGH/MEMORY`). The hardware loads VMA 14 to 17 from
  DP 14 to 17 at each VMA load **[manual]** (M8621-0-DPM4 rev B, E183).
  So the bits come from the left half of the word that gave the address,
  for example the stack pointer of PUSH (`simple.42`, `PUSH1`:
  `[ARX]_AC+1000001, LOAD VMA`). **[measured]** 2026-11-28, a boot of
  ITS on `emu/ks10-core-uop` in step with this processor, past IN
  OPERATION: the first
  difference is at instruction 11 437 018. The page fail word in AC 16
  is 410001,,000637 in the model and 410000,,000637 here. The last VMA
  load before it was `PUSH1` (CRAM 2565), with VMA 777015,,000637.

### Order of the work

1. `spec/instructions.*` and its generator; the `pdp10` crate.
2. The interpreter without paging, with tests against the reference
   traces.
3. ITS paging, APR, PI, timers, the 8080 console words, the halt status
   block. Done in `emu/ks10-core-soft`, except the Unibus interrupts, which come
   with the adapters.
4. The adapters, the RH11 with the TM03: boot from tape (salvager,
   DSKDMP). Done.
5. The RH11 with the RP06: boot ITS from `rp0.dsk`. Done.
6. `neoks10`: the configuration, the operator console, the control
   socket, scripts, the host side of the DZ11 lines. Done. Then the
   diagnostics, the ITS build.
7. Step 6 of the plan in `architecture.md`: the CH11 and the IMP.

## Design decisions

Decided on 2026-11-26:

1. The binary name is `neoks10`.
2. The configuration file is TOML. The crates `toml` and `serde` read
   it.
3. The escape character is Ctrl-] (035), decided on 2026-11-28. Ctrl-\
   (034) is the key of the console mode of the 8080 program **[its]**
   (`hcore.m80`, `USER`). If the 8080 program is the console, Ctrl-\
   goes to it. The high-level console has no console mode, so Ctrl-\
   opens the operator prompt there too. A script of the ITS build for
   `neoks10` sets `emulator_escape` to 035.
4. The DZ11 listeners are on the loopback address only by default.

Decided on 2026-11-27:

5. The operator console uses the crate `reedline`. `neoks10`
   also uses its terminal layer `crossterm` directly, at the version that
   `reedline` uses, so the build has no other crate. A test
   (2026-11-27) built a small program with `reedline` 0.53.0 for
   armv7-unknown-linux-musleabihf: 43 crates, no asynchronous runtime, a
   static binary of 1.4 MiB. In a pseudo terminal under `qemu-arm`, Tab
   completed `ta` to `tape`, as on the host **[measured]**.
6. The machine runs while the operator console is open.
7. The console has no SIMH command names.
8. The control socket is in the first version.
9. The control socket uses the crate `serde_json`. A well-known crate is
   better than a new implementation, within reason.
10. The interactive console can start a script (`script run FILE`).
11. `crossterm` is a direct dependency (decision 5).
12. The crate `sha2` checks the images of a replay. With
   `default-features = false` it brings `digest`, `block-buffer`,
   `crypto-common`, `hybrid-array`, `typenum` and `cpufeatures`.
13. The emulator detects the idle loop of ITS, as SIMH does. See
   [Time](#time).
14. `--pace normal` is the mode for daily use and the default of a run
   with a terminal, a control socket or DZ11 listeners. Its clock comes
   from the wall clock, as in SIMH. Only the modes for tests must be
   repeatable, and the record and replay layer must exist for them
   (AGENTS.md).
15. The DZ11 lines use Telnet, with one listener port for each line.
16. The order of the sources (AGENTS.md, "Sources of truth"): the
   microcode with the data path first, then the expected values of the
   DEC diagnostics, the manuals, and the emulators.
17. A microcode-level model of the KS10 (choice B of 2026-11-27): a
   model of the data path runs the microcode that the ITS build assembles
   (`KSHACK; MCR 262`, copied to `RAM RAM`). The first core in the PL has
   the same goal.
   The console in daily use is a high-level model of the 8080 console,
   on the PS (design decision 2026-11-28). It does not run the 8080
   program, and it has no time base of its own: its delays count the
   instructions of the processor. A model of the 8080 that runs the real
   program is for tests only, with the microcode-level model. It records
   the effects that the high-level console must give
   ([`console-interface.md`](console-interface.md)).
18. KLH10 is a second reference emulator, next to SIMH.
19. KS10FPGA is a reference for the data path, as the submodule
   `3rdparty/KS10FPGA`.

Open:

20. The IMP interface for step 6. The choices include the emulator-only
   `SSIMP` of the `DB` configuration, the ACC LH/DH of a real KS10
   (`KSIMP`), and an interface of this project. The decision waits for
   step 6.

## To do

- The timing of the devices in `--pace normal`. The seek and transfer
  times of the RH11/RP06, the tape motion of the TM03 and the character
  time of the DZ11 are in instructions. Because the guest works at full
  speed in `normal`, they are shorter in wall time than on a KS10. A
  model in wall time can replace them in `normal`; the modes for tests
  keep the times in instructions.

- The model of the 8080 for tests, by the plan of
  [`console-interface.md`](console-interface.md), "Comparison".
- A continue after a halt. The microcode turns off the PI system at a
  halt (`inout.50`, WRTHSB: "TURN OFF PI SYSTEM"), and the 8080 CO does
  not turn it on (`cmds.m80`, `COCMD`) **[its]**. `emu/ks10-core-soft`
  does not model a continue after a halt.
- The device errors of the second round of diagnostics ("Diagnostics"):
  the DZ11 maintenance loop (DSDZA), the time-out bit and the
  wrap-around of the Unibus adapter (DSUBA), and the RH11 and RP06
  registers (DSRPA). Then DSTUA, DSMMD and DSMMA to a pass.
- The disk of `make its-build` has no microcode. **[measured]**
  2026-11-29: `KSFEDR` printed "File too small. Nothing was written." for
  `.;RAM RAM`, and the log of the build has no run of MICRO. Thus the
  microcode file of the front-end file system has only zero words, and
  `boot disk` on `--cpu uop` stops with an error. On the same disk,
  `boot disk --keep-microcode` on `--cpu uop` and `boot disk` on
  `--cpu soft` stop with halt code 1 at PC 777721. The disk of the SIMH
  build has both. The fix belongs to the build scripts of
  `its/build/neoks10/`, or to the fork in `3rdparty/its`. Which one is
  not known yet.

## Documents and tapes

`third-party.lock` lists the files from bitsavers.org and
pdp-10.trailing-edge.com, and `make references` copies them into
`references/`. On 2026-11-28 the list has these documents:

- The KS10 technical manual (EK-0KS10-TM-001 and EK-OKS10-TM-002), the KS10
  reference (`ksrefRev2.pdf`, `ksrefRev4.txt`), and the KS10 maintenance
  guide, volumes 1 and 2.
- The 8080 console program, version 5.2 (`KS10_CSL_V5.2.zip`).
- The Intel 8080 Microcomputer Systems User's Manual (98-153B, 1975),
  with the data sheet of the 8251.
- The Am2900 Family Data Book (1978).
- The DECsystem-10/DECSYSTEM-20 Processor Reference Manual (1982).
- The RH11 option description.
- The DZ11 user's guide and technical manual.
- The RP04/RP05/RP06 maintenance manual (EK-RP056-MM-01).
- The TM03 user's guide and technical manual, and the TU45 maintenance
  manual.

The KS10 schematics and the KS10 microcode listings are on bitsavers too
(`pdf/dec/pdp10/KS10/`), but not in the list.

The tapes (TOPS-10 BACKUP format; `t10backup` of `tools/tapeutils` in the
ITS tree lists and extracts them):

- `KLAD_Sources.tap` (bitsavers, `dec_distribs/klad/`): the sources and the
  `.SAV` files of the diagnostics for the KL10 and the KS10. The KS10
  programs are `DSKAA` to `DSKFA`; their `.TXT` files name them
  "DECSYSTEM 2020" or "KS10" diagnostics (2026-11-26, a list of the tape):
  - `DSKAA` to `DSKAM`: basic instruction diagnostics 1 to 13;
  - `DSKBA`: basic instruction reliability;
  - `DSKCA` to `DSKCG`: advanced instruction diagnostics 1 to 7;
  - `DSKDA`: processor and memory reliability;
  - `DSKEA`: paging (DEC); `DSKEB`: cache; `DSKEC`: KL paging;
  - `DSKFA`: instruction timing.
  The tape also has the diagnostic monitor `SMMON`, `SMDDT`, `SUBRTN` and
  the KS10 parameter files (`PARAM.KSM`, `FIXED.KSM`, `STOR.KSM`).
- `ks_diag_gs.tap.bz2` (trailing-edge, "KS Diagnostics GS"): the `.SAV`
  files of the same programs, and the device diagnostics, for example
  `DSDZA` (DZ11), `DSRPA`, `DSRHA`, `DSTUA`, `DSUBA` and `DSMMA` to `DSMMD`.
  It also has `SMMON`, `SMTAPE` and the command files `SMCPU.CMD` and
  `SMFLT.CMD`.
- `BB-JF16A-SB_1986.tap.gz` (bitsavers, `dec_distribs/microcode/`): the KS10
  microcode version 2.0(130) of DEC, sources.
- `ks10_8080_microcode.tap.bz2` (trailing-edge, "KS-10 8080 Microcode
  V5.2"): the 8080 console program, with the listing `KNS10.PNT`.

KS10FPGA (`3rdparty/KS10FPGA`, see [Sources](#sources)) has no license
file at the top. Its Verilog files say LGPL 2.1 in their headers, and its
microcode files have the DEC hobbyist license. This project reads it as a
reference and does not copy it (AGENTS.md).
