# Microcode-level model

State (2026-12-01): built. On the ITS microcode, the model boots ITS to
a login. On the DEC microcode, it boots TOPS-10 7.04 to "Why reload:".
It runs the DEC diagnostics on both ([`verification.md`](verification.md),
"Diagnostics"). Since step R2a, the model and the first core have no
cache of the KS10 ([`pl-core.md`](pl-core.md), decision 29). Since step
R2b, the model counts device time in microcycles, and the 1 ms tick is
the carry of the MSEC counter ("The time base"; [`time.md`](time.md)).

`emu/ks10-core-uop` is a model of the KS10 at the level of the microcode. A
model of the data path runs the microcode that the ITS build assembles.
If the sources disagree about an instruction, this model decides
(AGENTS.md, "Sources of truth"). It is also the model that the logic in
`rtl/` is compared with ([`architecture.md`](architecture.md)).
[`data-path.md`](data-path.md) gives what each microword field does,
from the field definitions and the drawings.

The document has four parts:

- "The microcode of the ITS build" and "DEC microcode": the microcodes
  that the control RAM takes, and how they are checked.
- "The model": what `ks10-core-uop` does with them. This part gives the
  functions and the stops, the I/O cycles, paging, interrupts, the time
  base, the record and the C interface.
- "Tests of the model": each test, what it checks, and where its
  expected values come from.
- "Design decisions": one numbered list, each item with its date and
  its reason. The other parts refer to the numbers.

For tests only, `emu/ks10-csl` runs the DEC 8080 console program on the
model ([`csl-model.md`](csl-model.md)).

## The microcode of the ITS build

The ITS build assembles the microcode with MICRO: `KSHACK; MCR 262` from
`its`, `ks10`, `simple`, `flt`, `extend`, `inout`, `itspag` and `pagef`
**[its]** (`build/ks10/processor.tcl` of the ITS tree). MICRO writes two
files:

- The listing `KSHACK; MCR 262`. A line `U aaaa, ...` gives a control RAM
  word: the address and 108 bits in nine groups of four octal digits. A
  line `D aaaa, ...` gives a dispatch ROM word, 36 bits **[microcode]**.
- The RAM file `KSHACK; MCR RAM`. The build copies it to `.; RAM RAM`, and
  `KSFEDR` puts it into the file system of the 8080 on the disk.

### The assembler

`spec/micro.py` assembles the eight files as MICRO does **[microcode]**
(`micro.117` of the ITS tree). It follows the rules of MICRO for the
constructs that these files use:

- The tokens and the state table: `TOKEN`, `ITEM`, `STDISP`.
- The macros with their arguments: `BEGMAC`, `GETCHM`.
- The fields, the symbols and their order: `SRCFLD`, `SRCSY1`. A name
  has at most 19 characters (`TOK3`). The list order is a signed compare
  of the packed 7-bit text, so names that start with a letter come before
  `#`.
- The defaults `D`, `F` and `+` of a field, in the order of the field
  list: `DEFALT`.
- A field can overlap fields that are set if the common bits agree:
  `BITS1`. `SHSTYLE` in `SPEC` needs this.
- The addresses: three rounds over the location table for the absolute
  addresses, the blocks `=pattern` and the other words: `ASGPCS`,
  `FREWRD`.
- The conditionals and the switches: `.IF`, `.IFNOT`, `.ENDIF`,
  `.DEFAULT`, `.SET`.

A construct that the files do not use is an error. The generator
`spec/gen_microcode.py` writes the words and the symbols of the fields
into `emu/ks10-core-uop/src/ucode.rs` ("Field tables").

**Check of the assembler [measured]** 2026-11-28:

- With the listing of the ITS build of 2026-11-26 (`make microcode`),
  everything agrees. These are the 1980 (decimal) U words and the 512 D
  words, with their addresses and lines. They are also the fields and the
  symbols of the cross reference, in their order and with the line of
  each definition.
- With the listing of 1987 in KS10FPGA (`microcode/ITS/mcr.262`, commit
  5090e7a1), the words and the cross reference agree. The line numbers
  differ: `simple` now has two more comment lines before `BLTX`.
  `spec/test_micro.py` makes this comparison.
- The RAM file made from `ucode.rs` with the layout of `.RAMFILE` has the
  SHA-256 of the RAM file on the disk
  (`emu/ks10-core-uop/tests/ram_file.rs`).

`spec/test_micro.py` also checks the comparison and the `BITS1` rule. If
one word of the 1987 listing is changed, the comparison gives one
difference. `SHSTYLE/ASHC` with `SPEC/ASHOV` in one word gives `SPEC` 44.

### The control RAM

The control RAM has 4000 words of 96 bits **[manual]** (EK-OKS10-TM-002,
section 5.4.3, page 5-40: bits 0 to 35 on the CRA board, 36 to 95 on the
CRM board). These are the bit numbers of the hardware, not of MICRO.
The 8080 loads it from the RAM file before it starts the microcode
**[its]** (`cmds.m80`: MICROP, DMEM2CRAM, NEXTCR):

1. The home block, then the page of file pointers. Pointer word 2 gives
   the first page of the RAM file.
2. Each control RAM word takes three memory words. The loader stops at
   address 4000. The RAM file thus has 3 × 4000 = 14000 words (octal):
   12 (decimal) pages of 1000 words.
3. The pages after the first come from the next sectors: the transfer
   list `QXFR` (`dr.m80`) sets no disk address.

`ks10_machine::boot::read_microcode` does these steps on the emulated RH11 and
RP06. The layout of an entry is in "Field tables".

The model decodes each word when it enters the control RAM (`Decoded`
in `machine.rs`, at the start and at each `cram_write`; decision 2). A
microcycle reads the decoded values, such as `SPEC` with its groups and
the bits of `NUM`, in place of the fields. The decoded values are the
same information as the fields.

**Parity.** The parity bit of `ODD PARITY<ranges>` is the XOR of the given
bits of the RAM file entry **[microcode]** (MICRO, `PNTB91`). With the
parity bit, each range set has an even number of ones. This agrees with
the comment of `.RAMFILE` ("Parity is even parity"). `EVEN PARITY` gives
the complement. The ranges are bits of the RAM file entry, not of the
microword.

**Check of the RAM file [measured]** 2026-11-28 (`make microcode`, test
`emu/ks10-core-uop/tests/ram_file.rs`). The RAM file was read from `rp0.dsk` of
the ITS build of 2026-11-26 as the 8080 reads it:

- All 4000 entries have the right parity bits and zero pads.
- The 1980 (decimal) U words of `ucode.rs` agree with the decoded
  entries in all fields of the RAM file. The other 68 (decimal) entries
  are 0.
- No bit of a U word is outside the fields of the RAM file.
- The SHA-256 of the RAM file is in the test.

### The dispatch ROM

The dispatch ROM has 512 words, one for each opcode. It is three
512 × 8-bit ROM chips on the DPEA board **[manual]** (EK-OKS10-TM-002,
section 5.4.4.1, page 5-41). The console loads only the control RAM: an
address and eight 12-bit segments for each word **[manual]** (section
5.4.6) **[its]** (`cmds.m80`, DMEM2CR). The contents of the dispatch ROM
are the D words of the assembly (`ucode.rs`).

**Check of the dispatch ROM [measured]** 2026-11-28 (the same test file,
without the disk). The fields `A`, `B`, `ACDISP`, `I`, `READ`, `TEST`,
`COND FUNC`, `VMA` and `WRITE` of all 512 D words of `ucode.rs` agree
with `spec/instructions.toml`. That table comes from the source text of
the microcode, not from the assembly.

The 512 D words of the ITS listing 262 and of the DEC listings V117 and
V130 are the same **[measured]** (2026-11-29, a comparison of the D lines
of the three listings; V130 is `microcode/V130/ks10.mcr` of KS10FPGA,
commit 5090e7a1). This agrees with a ROM that ITS did not change. V123
has no listing here, and its load file has no D words, so no file shows
its D words.

### Agreement with the historical listing

The listing and the RAM file of the ITS build of 2026-11-26 agree with the
copies in KS10FPGA (`microcode/ITS/mcr.262` and `ram.262`, commit
5090e7a1) **[measured]** (2026-11-27): the same U and D words, and the same
bytes of the RAM file. This agreement supports the assembly. It does not
prove it, because KS10FPGA is another implementation (AGENTS.md,
"Sources of truth").

### Field tables

`spec/gen_microcode.py` takes from the assembly of `spec/micro.py`:

- the fields of the microword (`.UCODE` mode), bit 0 at the left end of
  108 bits (`.WIDTH/108`);
- the fields of the dispatch ROM word (`.DCODE` mode);
- the layout of the RAM file (`.RAMFILE`).

It writes them into `emu/ks10-core-uop/src/fields.rs`.

`.RAMFILE` in `ks10` gives the layout of an entry **[microcode]**: 108
bits, the listed fields from left to right, two parity bits and two pads
(MICRO, `$RAMFL` and `RAMFL4`). `.RAMFILE` is on line 467 of `ks10.47`,
before the field definitions. MICRO handles it in its second pass, when
all fields are known (MICRO, `$RAMFL`).

A field name has the first 19 characters of the source name, as in MICRO
(`TOK3`). The dispatch ROM has its own `J` (bits 12 to 23); the
microword `J` is bits 0 to 11.

## DEC microcode

The model loads any microcode into the control RAM, as the 8080 does
(decision 6). TOPS-10 and TOPS-20 run on the DEC microcode. The
dispatch ROM stays: it is a ROM on the DPEA board, and the console does
not load it. The DEC listings have the same D words as the ITS listing
("The dispatch ROM").

A DEC microcode is also a test of the data path. The DEC diagnostics
were written for it, so all of SMCPU.CMD applies: the paging tests
DSKEA and DSKEC, and DSKCG test 9. These programs use parts of the data
path that the ITS microcode uses in another way, for example the page
table with the KI and KL paging of the DEC microcode.

### Load

- `Machine::with_microcode` makes a model with a given control RAM.
  `Machine::load_cram` loads a control RAM into a running model, as
  MEM2CRAM does (cmds.m80): the 8080 then starts the microcode again
  (BT.GO, SM1).
- The boot commands of `ks10_machine::boot` load the control RAM of a
  processor that has one: `BT` from the file of pointer word 2 of the
  disk, `MT` from the first file of the tape (`read_microcode_tape`).
  `LB` and `MB` keep it. `neoks10` gives these commands and
  `microcode load` ([`emulator.md`](emulator.md), "The control RAM").
  `emu/ks10-core-uop/tests/boot_microcode.rs` tests them on a disk and a
  tape that the test makes, with the ITS microcode and with V117.
- The 8080 sends the eight 12-bit segments of each RAM file entry and
  does not look at the parity bits or the pads **[its]** (cmds.m80,
  MEM2CRAM, BBLOOP). `cram::cram_from_ram_file_unchecked` does the same.
  `cram::ram_file_errors` lists the entries with a bad parity bit or pad.
- `cram::cram_from_listing` takes the U lines of a MICRO listing. The
  ITS listing `MCR 262` and the DEC listings `KS10.MCR` have the same
  format. `cram::cram_from_uld` takes the U words of a MICRO load file
  (`KS10.ULD`, lines `[aaaa]=` with 36 octal digits).

### The microcodes

| Version | File | Source |
|---|---|---|
| V117, 12 January 1979 | `KS10.RAM` and `KS10.MCR` (same tape as the diagnostics) | `ks_diag_gs.tap.bz2` (`third-party.lock`), files `diagnostics..ks10.*` |
| V123 | `KS10.RAM` and `KS10.ULD` | `bb-m917a-bk_t1020_ks_mcrd_v123.tap.bz2` (`third-party.lock`); `make diag` extracts it |
| V130, 7 January 1986 | `ks10.mcr` and `ks10.uld` | KS10FPGA, `microcode/V130/`, commit 5090e7a1 |

The KS10 microcode listings of DEC are on bitsavers too
(`pdf/dec/pdp10/KS10/`). `third-party.lock` does not list them.

The tape of V123 has no listing. Its load file gives the version:
`FIELD MICROCODE VERSION`, `UCV=123` **[microcode]**.

**[measured]** 2026-11-29:

- The 2010 (decimal) U words of the V117 listing agree with `KS10.RAM` in
  all bits, with the layout and the parity of `.RAMFILE` of the ITS
  microcode. The file has no entry with a bad parity bit or pad. Thus the
  RAM file layout of the DEC microcode V117 is that of the ITS microcode.
- The RAM file of V130 in KS10FPGA lost bit 35 of each word
  ([`discrepancies.md`](discrepancies.md)). The tests take V130 from its
  listing.
- Each test checks the microcode with the load file of the same
  assembly. The U words of `KS10.ULD` agree with `KS10.RAM` for V117
  (2010 words) and for V123 (2023 words), and with the listing for V130.
  The RAM file of V123 has no entry with a bad parity bit or pad. V123
  differs from V117 in 1621 (decimal) control RAM words.
- In the three load files, the 2901 register `PC` is 1, as in the ITS
  microcode (`KS10.ULD`, `FIELD A`, `PC=1`) **[microcode]**. The model
  reads the PC of a record there.

### A DEC tape: TOPS-10 7.04

The TOPS-10 7.04 KS bootable tape BB-X138C-BB (`third-party.lock`) has
the layout that `MT` expects **[measured]** (2026-11-29, a list of the
records of the SIMH image):

| File | Records | Contents |
|---|---|---|
| 0 | 12 of 512 words | The microcode: a RAM file of 6144 (decimal) words |
| 1 | 11 of 512 words | The pre-boot; its first word is `JRST 1005` |
| 2 | 32 of 512 words | A program in the `.EXE` format |
| 3, 4 | records of 544 words | BACKUP save sets: `SYSTEM.EXE`, then `KSBOOT.EXE`, `SMFILE`, `T10KL.RAM` and `T10KL.ULD` |

`emu/ks10-core-uop/tests/tops10_tape.rs` boots it with `MT` on the
model **[measured]** (2026-11-29):

- The control RAM after `MT` is the V130 listing `T10KL.MCR` of
  KS10FPGA, in all 2048 (decimal) words: the V130 microcode with KL
  paging. `T10KL.ULD` gives the same words.
- The pre-boot prints `BOOT V4(76)` and `BOOT>`. With `/TM03`, BOOT loads
  `SYSTEM.EXE` from the save set of the tape. In BOOT, a controller
  switch selects the tape (BOOT.MAC of the TOPS-10 tools of 1988,
  `CMDSWU`); `MTA0:` names a disk structure.
- The monitor prints `KS10 07-Oct-88` and `Why reload:` after 986698
  instructions in total, at 40 ns for each microcycle **[measured]**
  2026-12-01 (`tests/tops10_tape.rs`). Before decision 34 of
  [`pl-core.md`](pl-core.md), the count was 982175. With the time base
  in instructions, the count was 687836, and `neoks10` gave the same
  count (2026-11-29).
- The monitor sends each character with even parity in bit 7. A test
  compares the CTY text without bit 7, as `expect` of `neoks10` does.
- In `neoks10`, the monitor went on: the date and the time, then
  `?Stopcode NODISK`, because no disk had a TOPS-10 structure. The CPU
  status block gave `APRID = 450130,,010001`.

## The model

The model is `emu/ks10-core-uop/src/alu.rs` and `machine.rs`. It
connects to the devices of `emu/ks10-machine`: the Unibus adapters, the
devices behind them, and main memory. The uop `Machine` implements
`ks10_machine::boot::Processor`, so the boot commands of `ks10-machine`
run on it.

A function is either modelled or a stop with "unmodelled". The model
does not guess a value. Decision 28 of [`pl-core.md`](pl-core.md)
permits the model and the first core to change a function together to
its simplest definition, each change as a dated decision. This applies
where the hardware is undefined, an estimate or an unknown, or where no
supported microcode and no applicable diagnostic can see a difference.
Decisions 29 to 32 and 40, and the DIAG ADR of decision 37, are such
changes (step R2a of [`pl-core.md`](pl-core.md)).

### The initial state

`Machine::new` takes a fill value. The 2901 registers, the RAM file and
main memory get it. The other registers and flags without a reset get 0
if the fill is 0, and all ones if not. Each test runs with both fills: a
correct run does not depend on them, except where the hardware also
depends on its state at power on.

The halt code that power-up writes to location 0 is such a case. With
the zero fill, location 0 gets the halt code 0 (`HALT/POWER`). With the
fill of all ones, location 0 keeps its content:

- The cycle type in DPM5 E33 has no clear input and loads only at MEM
  EN.
- The loop for the powers of ten leaves VMA at an address that is not an
  AC.
- If E33 holds READ and WRITE at power on, RPW CYCLE is 1 at `PWRON`.
  That word starts no cycle, and its `MEM WRITE` sends no data
  ([`data-path.md`](data-path.md), "The cycle in the registers").
- E33 then holds the write type, and the write of PC to location 1 takes
  place.

The hardware has the same dependence on its state at power on.

### What the model has

- The microsequencer: skip, dispatch, the dispatch ROM, AREAD, the AC
  dispatch, the byte dispatch, the stack, NICOND.
- The arithmetic unit with the shifts, DIVIDE, MULTI PREC and E603. The
  lines of E603 are 0 at power on. A line that a word does not drive
  takes a value: FL 02 is F 02 in a word that shifts left, and QR 37 is
  Q 37 in the other words ([`pl-core.md`](pl-core.md), decision 30).
- DP before the clock is Y of the 2901 function with D = 0
  (`Alu::early`). The DBus, the DBM inputs of DP, the byte insertion and
  SCAD of the DBM inputs take it. If DP depends on D and the DBus takes
  DP, the hardware has a loop that it does not define; the model then
  gives Y with D = 0 ([`pl-core.md`](pl-core.md), decision 30). The loads
  of SC and FE, the dispatch on SCAD 00 and EXP TEST take SCAD of the DP
  of the word.
- The DBus with FORCE RAMFILE for an AC reference; all DBM inputs and the
  byte insertion.
- The RAM file with `RAMADR` 0, 1, 2, 4, 6 and 7, and RAMFILE WRITE for
  an AC write. `RAMADR` 1 is always AC + ACN, the `ACALU` function of
  each such word of the supported microcodes ([`pl-core.md`](pl-core.md),
  decision 40). The address of `RAMADR` 7 and the input of `SPEC/FLAGS`
  are the bits of the number field that DBM input 7 gives, for each
  value of DBM (decision 31 of [`pl-core.md`](pl-core.md)).
- SCAD with all inputs; SC and FE.
- IR, AC, XR with XR PREV; the program flags with `SPEC/FLAGS`,
  `SPEC/ASHOV` and `SPEC/EXPTST`; the other special functions, except
  those of "Stops".
- Memory cycles on main memory of 512 Ki words
  (`ks10_machine::MEMORY_WORDS`): VMA and the VMA flags, the cycle type,
  MEMORY CYCLE, AC references, MB. NXM ERR for a cycle to a word at the
  size of main memory or above, and the memory errors of the ECC. The
  co-simulation and `ks10-pl` set the size to `MEM_WORDS` of the system
  in the PL (`Machine::set_memory_words`, `ks10_uop_set_memory_words`).
- The page table and the translation ("The page table"). The model has
  no cache of the KS10: CACHE EN gives no hit, and each read goes to
  main memory ([`pl-core.md`](pl-core.md), decision 29).
- The effects in one word take the values before the clock: a VMA load
  takes USER and PCU before the flag load of the word, and `SPEC/NICOND`
  loads TRAP CYCLE from the NICOND value of the dispatch of the word. A
  `MULTI SHIFT` word with FE SIGN 0 holds what a page fail holds
  ([`pl-core.md`](pl-core.md), decision 32).
- The APR, the interrupt system, and the page fail from INT OR ERR ("The
  APR, interrupts and page fails").
- I/O cycles, the I/O LATCH, `SPEC/CLR IO LATCH` and `SPEC/CLR IO BUSY`
  ("I/O cycles").
- The console board: RUN, CONTINUE, EXECUTE, TRAP EN, 1 MSEC EN, CACHE
  EN, HALT LOOP, the console instruction register and the load of the
  control RAM ("The console").

Some of these functions rest on readings of the drawings at overview
scale: DPEB E126, E140, E175; DPE9 E125; CRA2 E147; DPMC E1. They need a
closer reading before a test depends on them.

Timing within a cycle is not modelled: SYNC is 1 at the clock, and the
skip latch CRA2 E98 has the values of the cycle, except NOT I/O LATCH
("I/O cycles").

### Stops

The model stops with "unmodelled" in these cases (the calls of
`Machine::unmodelled` in `machine.rs`, and `ks10_machine::bus`):

- `RAMADR` 3 and 5.
- `SPEC` group 40 code 2, and group 20 code 2 (it has no name in ks10).
- `DISP/MUL` with `J` bit 10 clear (FK2).
- `CALL` and a return in one word.
- `MULTI SHIFT` with a memory function, `FMWRITE` or a special function
  of group 10, 20 or 40.
- A virtual I/O cycle with PAGE EN.
- A page fail in a word with `SPEC/NICOND`.
- A WRU or vector cycle with no PI level in progress.
- An I/O read of controller 0 other than the console instruction
  register and the memory status register, and a word that completes an
  I/O read that no controller answered.
- A console command after which the microcode does not reach the state
  that the 8080 waits for: the halt loop after the master reset or HA,
  CONTINUE clear and the halt after SI or EXECUTE.

### I/O cycles

An I/O cycle is a memory function with VMA I/O, WRU or VECTOR. All I/O
is physical **[manual]** (EK-OKS10-TM-002 5.6.3). The model gives no
bus time: an answered cycle sets I/O LATCH at once
([`pl-core.md`](pl-core.md), decision 34).

- **Command/address.** The word that starts a read cycle sends the
  command/address. The word that completes the cycle reads MB. If the
  data cycle has not come yet, the processor clock waits for it
  **[manual]** (5.6.1). In the model, the controller gives its answer
  after the clock of the word that starts the cycle. The word that
  completes the cycle takes the answer into MB ([`pl-core.md`](pl-core.md), decision 34).
- **Write.** The word that completes a write cycle sends the data. The
  controller then asserts I/O BUSY **[manual]** (5.3.6). In the model,
  the controller takes the word in that word, before its clock, and
  gives no I/O BUSY ([`pl-core.md`](pl-core.md), decision 34).
- **I/O LATCH** (CRA2 E148, E183, E184). In the KS10, I/O BUSY and I/O
  DATA CYCLE set the latch, and `CLR IO LATCH` clears it. The skip
  input NOT I/O LATCH comes from E98, which loads at SYNC (E31). So
  `SKIP/-IO BUSY` sees the latch of the previous microcycle. In the
  model, at the clock of each word, E98 takes the latch, and `CLR IO
  LATCH` clears the latch. Then the cycle of the word sets the latch if
  its answer sets it. A cycle with no answer leaves the latch at 0.
  `CLR IO BUSY` has no effect ([`pl-core.md`](pl-core.md), decision 34).

The answers come from `ks10_machine::bus`. An answer is the word and one
bit, "sets I/O LATCH". The column "Sets I/O LATCH" follows decision 34 of [`pl-core.md`](pl-core.md):
an answer with I/O DATA CYCLE sets the latch, and a write sets it if a
controller takes the word. The other writes of controller 0 are not
taken.

| Cycle | Answer | Sets I/O LATCH | Source |
|---|---|---|---|
| Read, controller 0, address bit 19 | The console instruction register | If the 8080 set I/O DATA CYCLE in register 114 | CSL4 E90, E106; 5.3.6 **[manual]**; `cmds.m80` EXINT **[its]** |
| Read, controller 0, address 100000 | The memory status register (`ks10-machine`, `MemStatus`) | Yes: I/O DATA CYCLE | 5.7.8 **[manual]** |
| Write, controller 0, address 100000 | The memory status register takes the word | Yes | [`pl-core.md`](pl-core.md), decision 39 |
| Read, controller 1 or 3 | The register of the adapter or the device | Yes: I/O DATA CYCLE | 5.3.6, 5.9.5 **[manual]** |
| Write, controller 1 or 3 | The adapter or the device takes the word | Yes | 5.3.6 **[manual]** |
| WRU | Bit 18 + n for each adapter n that requests on the level | No: no data cycle | 5.3.7, 5.6.2 **[manual]** |
| Vector, controller n | The vector of the device | Yes: I/O DATA CYCLE | 5.9.6 **[manual]** |

The WRU cycle sends PI CURRENT, the highest level in progress, on bus
data 15–17 (DPEB E134, E96). A register with no device gives no answer
([`unknowns.md`](unknowns.md)), so IOWAIT ends in the page fail
`%PFNXI`. The model stops on a read of another register of controller
0, and on a word that completes a read that no controller answered.

### The console

The console board (`Csl` in `machine.rs`) has RUN, CONTINUE, EXECUTE,
TRAP EN, 1 MSEC EN, CACHE EN, HALT LOOP, the console instruction
register (8080 registers 102 to 112) and the data cycle bit of register
114 **[its]** (`cmds.m80`, `hcore.m80`, `condef.m80`).

- **Master reset** (`master_reset`) does what the 8080 does at the start
  of a boot command: MRINT clears RUN, EXECUTE and CONTINUE, and gives
  CRAM RESET, DP RESET and the bus RESET. The model does these clears
  with one control, `Machine::ctrl_master_reset`, as the core does
  (`CTRL.MASTER_RESET`, [`pl-core.md`](pl-core.md), decision 37): the
  CRAM address 0, RUN, CONTINUE, EXECUTE, 1 MSEC EN, CACHE EN and HALT
  LOOP 0, DP RESET, the bus RESET, and PAGE WRITE EN 0. TRAP EN, the
  APR enables and the page table keep their values. SM1 deposits all
  ones in location 0, sets the CRAM address to 0, and waits for HALT
  LOOP.
  BT.GO then sets 1 MSEC EN, CACHE EN and TRAP EN **[its]** (`hcore.m80`
  MRCMD, MRINT; `cmds.m80` SM1, BT.GO; `condef.m80` DEFLTE, TRPDEF).
  While SM1 runs, 1 MSEC EN is 0, and the wait of the 8080 is longer
  than 1 ms **[estimate]** (the comment of `console_reset`). The model
  therefore clears the 1 ms flag with one tick.
- **Start** (`start_at`) is the command ST: the console instruction
  register gets JRST to the address, register 114 selects I/O DATA
  CYCLE, and the 8080 sets EXECUTE and CONTINUE. The microcode reads the
  register (inout, `CONT`) and clears CONTINUE. RUN is 0, so the
  microcode halts at the end of the JRST: halt code 2 in location 0, PC
  in location 1, and the halt status block (inout, `HALTED`). After
  LONG.DELAY the 8080 sets CONTINUE and RUN **[its]** (`cmds.m80` STINT,
  EXINT, DNF, COCMD). The microcode then starts at PC without a
  `SPEC/NICOND` (inout, `CONT`: `J/XCTGO`).
- **The CRAM load of the console.** The CRA has a diagnostic address
  register and the 12-bit latch of its 8646 transceivers (EK-OKS10-TM-002
  5.3.8, 5.4.6). `cram_address_load` loads the register.
  `cram_reset` clears the microinstruction register (`mir_clear`). The
  next cycle runs the zero word, whose dispatch selects the diagnostic
  address (5.4.6). In any other word, DIAG ADR reads 0
  ([`pl-core.md`](pl-core.md), decision 37). `run_ticks` runs the processor for a number of ticks;
  the model of the board uses it while CLK RUN is set.
  `cram_write` writes 12 bits of the control RAM word at the diagnostic
  address, with the diagnostic function 0 to 7. The bits of each
  function come from the 8080 program and `.RAMFILE`
  (`cram::write_segment`). The model has no CRAM parity, so it drops the
  parity bits.

### The page table

From M8621-0-DPM6 rev C, M8621-0-DPM5 rev B, M8621-0-DPMA rev B and
M8621-0-DPMC rev D **[manual]**. The microcode fills the page table on a
page fail (itspag, `PFMAP`) with the page write. The translation of an
address is in [`data-path.md`](data-path.md), "Paging". The cache of the
KS10 (DPM7) is in [`data-path.md`](data-path.md), "The cache"; the model
does not have it ([`pl-core.md`](pl-core.md), decision 29).

- **Page table** (DPM6). It has 512 entries, by VMA 18–26. Each RAM pair
  has the address VMA 19–26. NOT VMA 18 enables the left half, and VMA
  18 OR VMA SWEEP the right half. An entry takes VALID from DP 18,
  WRITEABLE from DP 21, USER from VMA USER, and the physical page 16–26
  from DP 25–35: 14 bits. It has no CACHEABLE bit and no parity, and
  each entry is invalid at power on, for each fill
  ([`pl-core.md`](pl-core.md), decision 33). The master reset does not
  clear it. `ks10_uop_page_table` and `ks10_uop_set_page_table` read and
  write an entry in the form of `uop_page_table` of
  [`state.md`](state.md): bit 13 VALID, 12 WRITEABLE, 11 USER, 10–0 the
  page.
- **Page write.** `SPEC/PAGE WRITE` (group 10 code 4) sets PAGE WRITE
  EN (DPMC E3). The write takes place in the next word, with the DP of
  that word and the VMA before it loads (DPMA E119, E134). The microcode
  agrees **[microcode]** (itspag: "Load page table on next
  instruction").
- **Sweep.** `SPEC/SWEEP` (34) is SET SWEEP (group 20 code 4) and PAGE
  WRITE. SET SWEEP also loads VMA (DPE5 E205, E601), and sets VMA SWEEP
  with it (DPM4 E189). `SPEC/CLRCSH` (24) is SET SWEEP only, and
  `SPEC/LDPAGE` (14) is PAGE WRITE only. With DP 18 = 0 and a physical
  VMA, one sweep word thus clears two entries of the page table.
- **Page fail** (DPM6 E116, E124, E41, E72). With PAGING OK, the entry
  page-fails if it is not valid, if its USER differs from VMA USER, or
  for a write test of a page that is not writeable. PAGE FAIL EN is that
  (E116 ANY) or INT OR ERR. The page fail takes place in the word that
  completes the cycle ("The APR, interrupts and page fails").
- **STOP MAIN MEMORY** (DPM5 E47) is AC REF OR PAGE FAIL (DPM6 E54), in
  every word; the term CACHE HIT is always 0. Then no bus cycle takes
  place. The RAM file takes the DBus only at the end of an AC write
  (DPMA E22).
- **Writes of the devices and of the 8080** change main memory. Each
  read of the processor gets the word in main memory, with its memory
  error.

### The APR, interrupts and page fails

All come from the schematics **[manual]** (MP00540); the drawing and the
chip numbers are also in the code. The interrupt system and the
condition INT OR ERR are in [`data-path.md`](data-path.md), "Interrupt
request" and "The cycle in the registers".

- **APR flags** (M8621-0-DPMB rev B). APR flags 24–31 are 74LS74
  flip-flops. `SPEC/APR FLAGS` loads them from DP 24–31 (DPM5 CLK APR
  FLAGS). DP RESET clears them (DPMA E23, E87). Asynchronous presets set
  them: 26 BUS AC LO, 27 NXM ERR, 28 BAD DATA ERR, 29 CORRECTED DATA, 31
  CSL4 INT 10. Flag 30 has no preset: the microcode sets it (inout,
  `TOCK`).
- **The 8080.** Flag 25 presets CSL4 E161, the interrupt of the 8080
  (M8616-0-CSL4 rev C). The model rings the doorbell of the 8080 when
  flag 25 goes to 1. A write of the 8080 to 116 gives CSL4 INT 10 L, a
  pulse through E171, E170 and E163, which presets flag 31.
- **APR enables.** `SPEC/APR EN` loads E123 and E132: the enables of
  flags 24–31, TRAP EN (DP 22), PAGE EN (DP 23) and DP 32. DPEB E173
  loads the level from DP 33–35 at the same word.
- **APR INT REQ** is a flag with its enable, or DP 32 (E131, E140, E135,
  E97). The decoder DPEB E166 puts it on BUS PI REQ of the level. Level
  0 selects an output with no connection, so it gives no request.
- **NXM ERR** (M8621-0-DPMC rev D, E4, E10). If MEM BUSY does not come
  within three bus cycles of a BUS MEM CYCLE (COM/ADR +2), NXM ERR sets
  (EK-OKS10-TM-002 5.6.5). An I/O cycle is no BUS MEM CYCLE (DPMC E39).
  NXM ERR holds until CLEAR MEM CYCLE, which is MEM WAIT AND SYNC (DPM5
  E54). RESET A gives MEM WAIT (DPM5 E8). NXM ERR presets APR flag 27
  (DPMB E139). The microcode reaches `HARD` with code 5 and clears NXM
  ERR with `ABORT MEM CYCLE` (itspag, `PFD`, `HARD`). The model takes
  no time for the three bus cycles ([`unknowns.md`](unknowns.md)). A
  memory cycle to a word at the size of main memory or above sets NXM
  ERR and page-fails in the same word (`Machine::nonexistent_memory`),
  as the core does at `MEM_WORDS` ([`pl-core.md`](pl-core.md),
  "Memory").
- **Memory errors** (M8621-0-DPMC rev D, E37, E4, E10, E23). Main memory
  gives each word with the result of its check bits
  ([`memory-word.md`](memory-word.md)). A corrected word presets APR
  flag 29. For bad data in a BUS MEM CYCLE, E4 gives BAD DATA EN, and
  E10 R0 loads it at T CLK J as BAD DATA ERR. BAD DATA ERR holds until
  CLEAR MEM CYCLE, as NXM ERR does. It presets APR flag 28 (DPMB E139),
  and BAD DATA EN gives INT OR ERR.
- **The word.** CSL5 E32 gives PAGE FAIL, which turns off the DPE/M
  clock (E54; M8616-0-CSL5 rev D). The CRA clock runs. CRA2 E34 moves
  the stack as for a CALL, so the stack holds the address of the word,
  and all bits of the next address are 1 (M8622-0-CRA2 rev B). The
  microcode at 3777 takes the interrupt, or updates the time and
  returns to the word with `RETURN [0]` (itspag, `PAGE-FAIL`, `PF-INT`,
  `PAGE-CONTINUE`).
- **VMA JUST LOADED** (DPMC E10) loads VMA EN AND SYNC at each T CLK J
  (M8621-0-DPMC rev D). It is 1 for one tick after a word that loads
  VMA. The model takes it as 0 in the word that completes a cycle: it
  does not delay a page fail ([`unknowns.md`](unknowns.md);
  [`pl-core.md`](pl-core.md), decision 33).
- **Page fail dispatch.** DBM input 0 gives the dispatch in bits 18–21
  (DPM6 E116, E115, E9, E47, E124, E41). PAGING OK enables the 74148
  E116. Its inputs are page not valid, USER of the page and of VMA
  differ, and a write test of a page that is not writeable. NXM ERR
  gives 1 in bit 19 (PF DISP 04), and BAD DATA ERR in bit 20 (PF DISP
  02; E115). The codes agree with the dispatch table of the microcode
  **[microcode]** (itspag, `PFD`: 12, 13, 10, and 11 for the 1 ms timer;
  1, 3, 5 for an interrupt, parity, NXM).

### The time base

The time base is that of [`time.md`](time.md): `time_ns` and the MSEC
counter with their remainders (`ks10_machine::time::TimeBase`, one
implementation for the model and the machine).

- In device time, each microcycle is one event of `ucycle_ns`
  (`Machine::set_ucycle_ns`, by default 40 ns). The `T` field and the
  waits for memory do not count.
- With `Machine::wall_clock` (`neoks10 run --pace normal`), the time
  base takes the events that fit in the host time instead. The model
  looks at the host clock at each instruction boundary, at most each
  4096 microcycles, and at `Machine::tick`. This run is not repeatable.
- The timing values of the I/O model are estimates
  ([`unknowns.md`](unknowns.md)).
- The bus semantics come from the microcode and the schematics, and the
  DEC diagnostics check them. The timing in microcycles is for the
  co-simulation of the model with the logic in `rtl/`.

#### Device time

- The device time (`Machine::now`) is `time_ns` in whole nanoseconds.
  Each device event of `ks10-machine` has a time in it.
- A carry out of the 12 bits of the MSEC counter is the 1 ms tick
  (`Machine::time_event`). DPMC E1 takes 1 MSEC EN at the end of the
  microcycle of the carry, after the copy E3 ← E1 and after `CLR 1
  MSEC` of the word ([`pl-core.md`](pl-core.md), decision 36). A tick in
  a word with `SPEC/CLRCLK` thus stays pending, and a tick can come
  inside a long instruction, for example a BLT.
- The timer clocks E1, not the DPE/M clock **[manual]**
  (M8621-0-DPMC rev D, E1; [`data-path.md`](data-path.md), "1 ms
  timer"). So the tick also sets E1 in a page fail and in a `MULTI
  SHIFT` word with FE SIGN 0. In these words only the copy E3 holds
  (decision 32 of [`pl-core.md`](pl-core.md) names the copy, not E1).
- Each `SPEC/NICOND` word counts one instruction. At that word, the CTY
  service of the 8080 and the devices first run to the device time.
  Then the count increases. A device event thus runs at the first
  instruction boundary at or after its time, as in
  `emu/ks10-core-soft`.
- An instruction that an interrupt stops and that starts again later
  (BLT: `CLEANUP AND TRAP`, itspag `PF-INT`) passes `SPEC/NICOND` again
  and counts twice. The 1 ms page fail does not: `PF-INT` updates the
  time and continues the instruction (`PAGE-CONTINUE`) **[microcode]**.
- DBM input 2 reads bits 24–33 of the MSEC counter
  ([`data-path.md`](data-path.md), "DBus and DBM").
- `Machine::idle` adds events of the time base while the processor
  clock is stopped. The 1 ms clock ticks, and the devices run at their
  times, as at an instruction boundary; no instruction counts.
- The model of the CSL board (`emu/ks10-csl`) calls `idle`, because the
  8080 starts the disk transfers of the boot before the KS10 clock runs
  ([`csl-model.md`](csl-model.md), decision 3). With `csl_model`,
  the 8080 program serves the CTY, and the CTY service of the model does
  not run.
- The waits of a script, the stamps of a record and `QUIET` count
  instructions ([`time.md`](time.md), "Records and checkpoints").

#### Interrupt timing

The microcode takes a request some clocks after it comes, at the page
fail of the next instruction fetch **[microcode]** (itspag, `PAGE-FAIL`,
`PF-INT`) **[manual]** (DPEB E167; [`data-path.md`](data-path.md),
"Interrupt request"). The instruction at which it takes the interrupt
thus depends on the microcycles of the instructions.
`emu/ks10-core-soft` takes a request at the next instruction boundary.

More values of the microcode depend on the microcycle of a tick or a
request:

- **The PC sample table.** The ITS microcode stores a PC word at each
  millisecond in a table **[microcode]** (itspag, `PF-INT`, `.IF/PCST`).
  It takes the sample in the 1 ms page fail, and backs up the PC if that
  cycle is not an instruction fetch. `emu/ks10-core-soft` samples at the
  instruction boundary.
- **The quantum counter of ITS.** `TOCK` adds a tick only if no PI level
  is in progress **[microcode]** (inout, `TOCK`).

#### Time and the boot of ITS

The model and `emu/ks10-core-soft` do not run in step (decision 4). The
instruction semantics of `emu/ks10-core-soft` do not follow each detail
of the model. Each processor boots ITS in its own test. The
single-instruction test compares them at each instruction ("Single
instructions"), with the cases of [`impldef.md`](impldef.md). The two
processors take a 1 ms tick and an interrupt at different instructions
("Interrupt timing").

**The idle loop.** The model has `Machine::step_idle`, as
`emu/ks10-core-soft` has (the loop `AOJA 0,17` of the ITS null job,
[emulator.md](emulator.md), "Time"; decision 8). ITS is idle for most
of its boot after "IN OPERATION". `step` stays the model for the RTL and
does no passes at once.

- At the end of an instruction, if the next one is a pass of the loop,
  `step_idle` does that pass one microcycle at a time. Then it checks
  that the pass changed only the AC (plus 1), the 2901 registers that
  take the new AC, the instruction count, the microcycles and the
  ticks, and that it wrote no memory and printed nothing.
- If so, it does the next passes at once: the same changes, as many
  times as there are passes, and the microcycles of the passes as
  events of the time base. It stops before the AC reaches
  377777,,777777 or 777777,,777777, before the microcycle of the next
  1 ms tick, before the device time at which the 8080 or a device can
  do something, and at the instruction limit of the caller.

### Loops at once

A wait of a system is a short loop that leaves the state as it is
until the clock, the CTY or a device changes something. The model runs
the passes of such a loop at once, for any microcode
(`Machine::step_idle`, `loop_passes`; decision 9). If a pass leaves the
state as it is, the passes at once give the state of `step`.

- At each instruction boundary, the model keeps the PC and the user
  flag in a ring of 32 entries. If the last two passes of 1 to 16
  instructions had the same PCs, it tries the loop.
- A pass A finds the memory words that the loop writes. A pass B must
  then leave all the state as it was: the 2901 registers, the RAM file,
  the page table, those memory words, the
  microsequencer, the latches, the APR, the PI system and the bus. It
  must write no other word, do no I/O cycle and print nothing.
- Then each later pass is the same as pass B. The model adds their
  instructions, microcycles, ticks and events of the time base. The
  passes end before the microcycle of the next 1 ms tick, before the
  device time of the first device deadline (the CTY, a device), and
  before the instruction limit of the caller. The record is that of the
  end of pass B, with the new counts.
- A pass that reads DBM input 2 (the MSEC counter, as `RDTIME` does)
  reads bits that change each 4 counts of 4.1 MHz (975.6 ns). Passes A
  and B can read the same value, and a later pass a new one. So if pass
  B reads DBM input 2, its value must not change in pass B. The passes
  at once then also end before its next change.
- Passes A and B are normal steps. If the limit of the caller would come
  in them, the model does a normal step and no try. A tick or a device
  event in them changes the state, and the try fails. After a failed
  try, it waits 256 instructions, twice as long after each next failure,
  up to 2^20.
- Not with the CSL model, the trace, or a stop of the operator.

The result is the run of `step` alone, at each instruction count:

- `tests/loop_idle.rs`: a wait loop, and a loop with `PUSHJ` and
  `POPJ` that writes the same word in each pass, go at once; two loops
  that count go one by one. Each run equals the run of `step` in the
  counts, the ACs, the record and the memory **[measured]** 2026-11-29.
  A wait for a change of `RDTIME` at 40, 10/3 and 1/25 ns for each
  microcycle also equals the run of `step` **[measured]** 2026-12-01.
  Without the limit at the change of DBM input 2, the run at 10/3 ns
  differs.
- `tests/tops10_tape.rs`: the TOPS-10 7.04 monitor to the question
  after "Why reload:", at 2000 ns for each microcycle, 8 million
  instructions: 1534407 at once, 4.04 s against 4.47 s **[measured]**
  2026-12-02 (the test alone, with other load on the host). The counts,
  the registers, the record, all memory, the time base and the CTY
  output agree with the run of `step`.
- The passes at once of the ITS idle loop stop at each 1 ms tick
  (each 999 024 ns) and at each poll of the DZ11 (each 1 000 000 ns).
  With the time base in instructions, the two came at the same
  instruction. In the workload of `make mips`, the passes at once
  stopped 244 187 times, against 121 271 times with the time base in
  instructions **[measured]** 2026-11-30 (a program outside the
  repository that runs the workload with `step_idle` and counts)
  ([`pl-core-results.md`](pl-core-results.md), "Step R2b").

**[measured]** 2026-11-29, with the time base in instructions:

- `neoks10` with the default rate: the wait of the monitor for an
  answer to "Why reload:" (61938173 instructions) took 60.95 s without
  this function and 3.39 s with it; 58731846 instructions went at once.
- `neoks10` with the ITS microcode, on two copies of the disk of
  `make its-build`: `MB` from `dskdmp.tape`, ESC G at MTBOOT, then
  DSKDMP and ITS to `IN OPERATION`. With and without the passes at once
  (`--no-idle`), both runs did 10335969 instructions, and the CTY output
  and the two disks are the same bytes. 1258826 instructions went at
  once: 8.17 s against 8.81 s.

### Functions for the ITS microcode only

Some functions work only with the ITS microcode (decision 10).

`Machine::its_microcode` is true if each word of `ucode` is in the
control RAM at its address. The other addresses do not count: the
microcode does not reach them, and a RAM file can have any words there.
The model keeps a count of the words that differ, at each CRAM write.
These functions need the ITS microcode:

- The processor state of a checkpoint (`processor_state`,
  `set_processor_state`). `spec/state.toml` gives the places where the
  ITS microcode keeps the state. With another microcode, both functions
  give an error.
- The passes of the ITS idle loop at once (`step_idle`): the `AOJA` of
  the ITS null job. With another microcode, only the loops of "Loops at
  once" go at once.

### The instruction record

The co-simulation of [`pl-core.md`](pl-core.md) compares the logic in
`rtl/` with the model at each microcycle. The logic also gives a record
at each completed instruction, and the model gives the same record.
`emu/ks10-core-uop/src/record.rs` defines it. `ks10_uop_step` also gives
a record of each microcycle ("The C interface").

- The model takes the record at the end of each microword with
  `SPEC/NICOND`, after all writes of that word.
- `pc` is the 2901 register PC. `INCPC` adds 1 to it at the start of an
  instruction, so at `NICOND` it holds the address of the next
  instruction (simple.42, `INCPC`; ks10, `DONE`) **[microcode]**.
- The record also has the instruction count, the microcycle count, the
  program flags and the 16 ACs of the current block.
- `writes` and `write_hash` cover the memory writes of the processor
  since the record before. The hash is FNV-1a over the address and the
  word of each write. A BLT can write many words, so the record does not
  keep the words.
- The console `JRST` of ST and BT has a record. The halt loop has none.
  The halt after the `JRST` of ST writes 19 words, which go into the
  record of the first instruction of the program.

### Start at an instruction boundary

`Machine::processor_state` and `Machine::set_processor_state` read and
set the processor state of a checkpoint ([`checkpoint.md`](checkpoint.md),
[`state.md`](state.md)). `spec/state.toml` gives the place of each field
in the ITS microcode: a 2901 register, a workspace word of the RAM file,
or a register of the hardware.

The boundary is the end of a `SPEC/NICOND` word, where the record is
taken. The 2901 register PC then holds the address of the next
instruction, and the fetch of that instruction has started (ks10,
`DONE`, `NEXT INST FETCH`) **[microcode]**. A load does not set up that
fetch. It starts as after a `NEXT INST` word without a fetch:

1. A new model gets a reset. The microcode then reaches the halt loop,
   and the 2901 and the RAM file hold the constants of the power-up.
2. The load sets the fields of the state. The hardware copies follow
   them: the APR enables are `WORK[APR]` (inout, `WRAPR`), the PI
   hardware is the value of `LOADPI`, and the AC blocks come from UBR.
3. A state of the model has the page table and the copy of the 1 ms
   flag (DPMC E3): the load sets them ([`checkpoint.md`](checkpoint.md),
   decision 4). A state of `ks10-core-soft` has neither: the page table
   then gets no valid entry, as after `CLRPT` and the sweep of the
   microcode.
4. The microcode continues at `NICOND` with the dispatch of NICOND 09 to
   11 (simple, `NICOND`). A trap that is due thus comes before the next
   instruction. In the usual case the dispatch goes to `START`, which
   fetches the instruction at PC.

A 1 ms tick that the microcode has not taken (the 1 ms flag is set) is a
tick that is due (`tick_due`). The load sets the 1 ms flag again.

The state has the time base: `time_ns`, the MSEC counter, their
remainders and `ucycle_ns`. The load starts at `START`, without a fetch.
If the saved model is at `XCTGO` with the fetch in progress (the
dispatch `NICOND-FETCH`), the loader runs the word `START` more. The
model then saves the time base of one event before, the copy of the
1 ms flag as the due tick, and the 1 ms flag that DPM6 E16 latched for
the fetch as the copy. The `START` word of the loader runs that event,
latches the same flag for its fetch, and reaches `XCTGO` with the state
of the saved model.

**[measured]** 2026-12-01 (`emu/ks10-core-uop/tests/resume.rs`, `make
microcode`): machine A boots ITS, logs in and lists `SYS;`. At 11
instruction counts, from the boot loader to the listing, a machine B
starts from the state of A. Three of these boundaries have a 1 ms tick
due. B has the other fill of the power-up state, and random values in
the 2901 registers HR, AR, ARX, BR, BRX, T0, T1 and Q, in SC, FE, MB and
in the microcode stack. A and B then run 300 000 instructions each. In
each case the PC, the flags, the ACs and the memory writes of each
instruction, the time base and the CTY output agree, and so do the
processor state and the memory at the end. Thus no register outside
`spec/state.toml` has an effect on the run at these points.

A model that ignores the page table and the copy of the 1 ms flag of the
state fails at each of the 11 points **[measured]** 2026-12-01 (a changed
copy of the model): the time base or the state at the end differs. A
model that takes the page table but not the copy fails at the point with
a tick due after 3 300 793 instructions: after the first instruction,
its time base is 32 microcycles ahead of A.

### The C interface

`emu/ks10-capi` is the C interface of the model, for the testbench of the
co-simulation. `spec/capi.toml` defines it; `make gen` writes the header
`tb/gen/ks10_capi.h` and the Rust types of the crate. Each function of the
crate has the function type of `spec/capi.toml`, so a function that
differs does not compile.

- `ks10_uop_new`, `ks10_uop_master_reset`, `ks10_uop_deposit` and
  `ks10_uop_start` make a model, run its power-up sequence, load a
  program and start it with ST.
- `ks10_uop_next_record` runs to the next instruction record, or stops
  after a number of microcycles (`KS10_LIMIT`, for example in the halt
  loop).
- `ks10_uop_step` runs one microcycle and writes a microcycle record
  (`ks10_ucycle`): the state after the microcycle, the writes of the
  microcycle, and the log of the bus and the devices (the answer to an
  I/O cycle, INT 10, the bus request lines, the device writes to main
  memory). For the I/O cycles of the microcycle, the record has the
  request and the answer (`io`, `io_address`, `io_word`,
  `io_write_address`, `io_data`). `bus` has I/O LATCH, its copy for
  `SKIP/-IO BUSY` and the pending read ("I/O cycles").
  `ks10_uop_take_record` gives the instruction record of the last step,
  and `ks10_uop_device_writes` the words of the device writes. The model
  keeps the log in `Machine::log` (`CycleLog`).
- The record also has `io_bus_req` and `io_deadline`: the bus requests
  of the devices and the deadline after the I/O cycles of the word and
  before its devices. The PS writes them as `BUS_REQ` and `DEADLINE` at
  an I/O stop ([`pl-core.md`](pl-core.md), decisions 44 and 54).
  `io_deadline` is 0 in a word without an I/O cycle. A word that does
  not reach the step of the data path (a page fail) has the requests
  from before the word.
- The functions of the device side ([`pl-core.md`](pl-core.md),
  decision 54): `ks10_uop_device_deadline` gives
  `Machine::device_deadline` and the watch of word 32 in the form of
  `CTY_WATCH` (ENABLE and address 32 while host input waits).
  `ks10_uop_bus_requests` gives `Io::requests`. `ks10_uop_cty_output`
  gives the CTY text. `ks10_uop_script_answer` and
  `ks10_uop_script_tick` are the `Script` of the console; a tick returns
  1 if the console got input. `ks10_uop_attach_disk` attaches a disk
  image for reading and writing. `ks10_uop_boot_disk_load` is the disk
  part of BT (`boot::boot_disk_load`) without the microcode load, the
  master reset and the start. `ks10_uop_set_console_data` sets the
  console data word for EXECUTE. Each runs no microcycle.
- `ks10_uop_ctrl_master_reset` does the clears of `CTRL.MASTER_RESET`
  without a microcycle ([`pl-core.md`](pl-core.md), decision 37). The
  caller then deposits all ones in word 0 and runs to HALT LOOP; that
  reaches the microcycle and the address of `ks10_uop_master_reset`.
- `ks10_uop_set_memory_words` makes the words at a size and above
  nonexistent; it cannot make main memory larger.
  `ks10_uop_page_table` and `ks10_uop_set_page_table` read and write an
  entry of the page table, as the port `PAGE_TABLE` of the core does.
- `ks10_uop_set_ucycle_ns` sets `ucycle_ns` as Q + R/D ns, and
  `ks10_uop_set_time` sets `time_ns`, the MSEC counter and their
  remainders. Each refuses a value outside the range of
  [`time.md`](time.md) with `KS10_BAD_ARG`. The microcycle record has
  the four counters after the microcycle and the bit `tick`: the MSEC
  counter carried at the end of the microcycle.
- A stop of the model gives `KS10_STOP`, and `ks10_uop_stop_text` gives
  its reason. A NULL pointer gives `KS10_NULL`. A panic does not cross
  the interface: it gives `KS10_PANIC`.

## Tests of the model

The tests are in `emu/ks10-core-uop/tests/`, unless the list says
otherwise. [`AGENTS.md`](../AGENTS.md), "Build and verification", gives
the make targets that run them.

- `power_up.rs`: the power-up sequence of the ITS microcode. Expected
  values: powers of ten that the test computes, and the comments of the
  sequence (simple, "POWER UP SEQUENCE"). **[measured]** 2026-11-27: the
  sequence runs from 0 to `PWRON` in 637 cycles. The table of the powers
  of ten equals 10^n for n from 0 to 21, and the microcode check of 10^21
  passes. MASK, XWD1, ONE, PC, USER and the trap flags have the values
  that the comments give. In 642 cycles the machine is in `HALTLP` with
  HALT LOOP set. Location 1 has PC 0.
- `ram_file.rs`: the generated control RAM and dispatch ROM against the
  RAM file on the disk and `spec/instructions.toml` ("The control RAM",
  "The dispatch ROM").
- `instructions.rs`: one instruction on the model against
  `ks10-core-soft` ("Single instructions").
- `console.rs`: expected values from the 8080 program, the PRM,
  `spec/devices.toml` and KSDEFS (`ksdefs.194`). **[measured]**
  2026-11-27, the ITS listing 262:
  - After the master reset, ST 1000 runs MOVEI and HALT. The halt code
    is 1, and the PC is the address of the HALT.
  - A program of IOWRI, IORDI, IOWRQ, IORDQ, IOWRBQ and IORDBQ on the
    status register of adapter 3 and the WC register of the disk RH11
    gives the ACs of the register formats.
  - A read of the memory status register.
  - `WRUBR` of a zero word ends with `SWEEP` (inout, `WRUBR`). It leaves
    all 512 entries of the page table not valid.
  - An APR interrupt on level 1 with a return by `JRST 12,@`. The ACs,
    the halt PC and the RDAPR and RDPI words have the values of the
    KSDEFS formats. The model takes the interrupt one instruction later
    than `ks10-core-soft`, as the two latches of DPEB E167 give.

  - **[measured]** 2026-12-02: an IOWRI and an IORDI of the status
    register of adapter 3 each pass through IOWAIT in the same 7 words,
    with both fills (`an_answered_io_cycle_passes_iowait_in_seven_words`;
    [`pl-core.md`](pl-core.md), decision 34). The model before decision
    34 took 10 words.
  - IORDI and IOWRI of 3,,100, an address with no device, leave I/O
    LATCH at 0 and give the page fail word 201203000100: `%PFNXI`,
    `%PFPHY`, `%PFIO` and the I/O address of ksdefs **[its]**
    (`an_io_cycle_with_no_answer_page_fails_with_pfnxi`).

  The unit tests of `machine.rs` check the copy of the latch (CRA2 E98)
  for `SKIP/-IO BUSY` (`skip_io_busy_reads_the_copy_of_the_latch`). One
  error of the I/O model does not show in these programs: a byte read
  that reads a word reads the same register, because the RH11 of
  `emu/ks10-machine` ignores the low bit of the register address
  (`rh11.rs`).
- `record.rs`: **[measured]** 2026-11-28: ST 1000 of MOVEI, MOVEM, AOS
  and HALT gives 4 records, with the PC values 1000 to 1003 and one
  write for each of MOVEM and AOS. Expected values: the instructions and
  the definition of the record, with a hash computed by the test ("The
  instruction record").
- `tb/capi/smoke.cpp`: `make check` builds it. It links the static
  library and runs the program of `record.rs` through the C interface
  ("The C interface"). **[measured]** 2026-11-28: it gets the same
  records.
- `resume.rs`: the start at an instruction boundary ("Start at an
  instruction boundary"). With the disk, the expected values are the
  run of machine A, which does not stop. The tests without the disk
  check that a state that the test sets comes back the same, that a
  state without the part of the model clears the page table, and that a
  trap that is due comes first (TRAP 1 at `NICOND`+3, TRAP 1 and 2 at
  `NICOND`+1), as the dispatch of NICOND 09 to 11 gives (simple,
  `NICOND`).
- `its_boot.rs`: BT loads the boot loader from the disk image of the ITS
  build and starts it at 1000. The test gives "its" and ESC G at the
  DSKDMP prompt (`tests/its-boot/boot.script`), logs in, and passes when
  the listing of `:listf sys;` shows the free blocks. **[measured]**
  2026-12-01, at 40 ns for each microcycle: "IN OPERATION" comes after
  15 893 175 instructions, the login after 520 476 095, and "FREE
  BLOCKS" after 520 610 247 instructions, 3 202 967 443 microcycles.
  ITS waits for times, so most of the instructions are passes of the
  idle loop.
- `idle.rs`: the boot of ITS to the listing of `SYS;`, once with `step`
  and once with `step_idle`, must end at the same instruction count with
  the same state, memory and CTY output. **[measured]** 2026-12-02: both
  ended at 520610247 instructions; 500923335 instructions were passes at
  once.
- `loop_idle.rs`: short loops go at once, or one by one if they change
  the state ("Loops at once"). Expected values: the run of `step` alone
  on the same program, in the counts, the ACs, the record and the
  memory.
- `boot_microcode.rs`: `BT` and `MT` load the control RAM, and `LB` and
  `MB` keep it ("Load"). The test makes the disk and the tape. Each
  microcode is the ITS microcode with a mark at an address that it does
  not use, and each pre-boot puts a number into AC 1. Expected values:
  the mark and the number that the test chose, at the places that the
  8080 program gives (`cmds.m80`, BTCMD, MTCMD, MEM2CRAM).
- `tops10_tape.rs`: `MT` with the TOPS-10 tape ("A DEC tape: TOPS-10
  7.04"). Expected values: the listing `T10KL.MCR` of KS10FPGA, the
  texts that the pre-boot and the monitor print, and the run of `step`
  for the loops at once.
- `nxm.rs`: a reference above 512 Ki words page-fails with code 5, and
  `HARD` makes the page fail word. Expected values: itspag (`PFD`,
  `HARD`) and KSDEFS.
- `programs.rs`: the program cases of the co-simulation
  (`cases::programs` and `cases::device_programs`,
  [`pl-core.md`](pl-core.md), "Verification") on the model, with both
  fills. The device programs: the CH11 interrupts twice through vector
  270, and its handler reads the host number 177002 from XMT (ITS
  config.202, MYCHAD; ch11.defs1). The DZ11 interrupts once through the
  transmitter vector 344, and CSR in the handler has TRDY, TIE and MSE
  (EK-DZ110-UG-002, 3.3.7). After the doorbell, the 8080 prints "A",
  clears word 33 and sets APR flag 31 (hcore.m80, CTYONLY, TTOCOM). A user program of ITS with page refills reads
  word 2000 (physical 4000), writes 124 at 2001 and traps at the write
  of 1777, a page that is read only. The page fail word has USER and the
  address 1777, and the PC is 103. A HALT with the halt status block at
  2000000 gives a page fail word with the bit NONEXISTENT MEMORY.
  Expected values: the ITS microcode sources (itspag, `PFMAP`,
  `PFTRAP1`, `HARD`; inout, `WRHSB`, `HALTED`).
- `ecc.rs`: bad data gives the page fail code 3; one wrong bit is
  corrected and sets APR flag 29; a write makes the word correct; the
  force check bits apply to the writes of the program. Expected values:
  the microcode, KSDEFS and the manual ([`memory-word.md`](memory-word.md)).
- `time.rs`: RDTIME with the MSEC counter at 1237 (octal) and the
  shortest `ucycle_ns` (1/65 535 ns), so that the counter does not
  change in the run. Expected value: the low word 1234, because DBM
  input 2 does not take the two low bits of the counter
  ([`data-path.md`](data-path.md), "DBus and DBM"; inout, `RDTIME`).
- Unit tests of the time base in `ks10-machine` (`time.rs`): the
  examples of [`time.md`](time.md), the limits of a setting, the same
  time in both increments for random settings, no drift against exact
  fractions over 3 million events, a tick each 999 024 ns at 40 ns,
  `RDTIME` that never goes back, and n events at once against n single
  events. Expected values: fractions that the tests compute with 128-bit
  integers.
- `trace.rs`: the trace of the main memory cycles
  ([`mem-path-experiment.md`](mem-path-experiment.md), "Part A"). A
  program reads a word, writes a word and loops, and the 8080 writes
  word 32. Expected values: these cycles of the program, at their
  physical addresses, and no AC reference.
- `deadline.rs`: the protocol of the PS for the device stops of the
  core ([`pl-core.md`](pl-core.md), decision 54), on `Stepper::step`. A
  microcycle with a device effect where the protocol predicts no stop is
  a miss. **[measured]** 2026-12-02, at 40 ns for each microcycle:
  - The ITS boot to IN OPERATION with the start of `tb_ks10
    --its-boot`: 15 893 175 instructions, 126 122 504 microcycles, 0
    misses. Stops: 51 371 I/O, 175 doorbell, 5803 deadline, 5 CTY.
    Without the watch: 1 miss, at microcycle 10 346 501, instruction
    1 150 223 (a CTY input character). Without a new deadline at the I/O
    stops: 461 misses.
  - DSKEC on V117 to "END PASS 1.": 0 misses with the DZ11 poll of 1 ms
    and of 50 ms. Without the doorbell stop: 0 misses with 1 ms, 331
    with 50 ms.
  - DSKAI on ITS to "END PASS 64.": 0 misses.

  In each run, the deadline of an I/O word without a device stop
  (`io_deadline`) equals the deadline after the word.
- `diag.rs` and `dsxla.rs`: the DEC diagnostics on the model, with the
  ITS microcode and with the DEC microcodes
  ([`verification.md`](verification.md), "Diagnostics").
- Unit tests in `machine.rs`: single memory cycles with hand-written
  words (a write, a cycle with READ and WRITE, and RPW CYCLE); the page
  fail dispatch gives the codes of `PFD`, and the byte dispatch the codes
  of `LDB1`; a read with CACHE EN goes to main memory; a device read of
  corrected data is in the log. An entry that nothing wrote page-fails
  with code 12 for both fills
  (`an_entry_that_nothing_wrote_page_fails`), a page write with VMA
  SWEEP and VMA 18 0 writes both halves, DISP 03, 23, 43 and 63 take their inputs as
  0, NXM comes at the size of main memory and not below it, and the
  master reset clears its list, PAGE WRITE EN included
  (`ctrl_master_reset_clears_its_list`,
  `the_master_reset_clears_page_write_en`). The tick sets E1 at the end of the
  microcycle in which the MSEC counter carries
  (`the_carry_of_the_msec_counter_is_the_tick`), a tick in a
  `SPEC/CLRCLK` word stays pending
  (`a_tick_in_a_clrclk_word_stays_pending`), and `idle` runs the clock
  and the devices but no instruction. Unit tests in `alu.rs` compare the
  carry chain with the chain slice by slice.

### Single instructions

The test puts the ACs into block 0 of the RAM file and PC into the 2901
register (decision 1). The console starts a program with EXECUTE of a
JRST (`cmds.m80`, `STCMD`, `EXINT`; inout, `CONT`).

The test then does what the console command `SI` does: it sets
CONTINUE without RUN ("I/O WRT 212/1") **[its]** (`cmds.m80`, `SICMD`;
`condef.m80`, `CPUCTL`). One 1 ms step with 1 MSEC EN 0 clears the 1 ms
flag first. The microcode then does one instruction, finds RUN 0 at
NICOND (code 5), and halts with the halt code 2 (`HALT/CSL`) in location
0 and PC in location 1 (inout, `HALTLP`, `CONT`, `HALTED`, `PWRON`,
`STOPC`). It also writes the halt status block at 500 (`WRTHSB`,
`DUMP`). The test checks PC, ONE, MASK, XWD1 and the halt code there.

The test compares the ACs, PC, the program flags and the words at 2000
and 2001 with `emu/ks10-core-soft`. Each case runs with both fills. The
cases are the lists of `all_cases` in `emu/ks10-core-uop/src/cases.rs`. The
counts are those of 2026-11-30:

- 52 cases (`cases`). Moves to and from memory and ACs, ADD and SUB with
  overflow and carries, ADDB, AND, IOR, SETZM, AOS (memory, AC
  destination, AC operand), HRRZ, HLL, CAIE, SKIPL, an indexed and an
  indirect MOVE, IMUL, MUL, IDIV, DIV. The test instructions TLNE,
  TRNN, TDZA and TSON. DPB of a 7-bit byte 1 to 4, and LDB of a 6-bit
  byte at P 1.
- The shifts, in the same list: ASH left and right, by 0 and with
  overflow in the first or the last step; ASHC both ways; LSH both ways
  and by 40 places; ROT both ways.
- 48 random left shifts with ASH and ASHC from a fixed seed
  (`random_shifts`). TRAP 1 after ASH is the overflow of the last step
  ([`discrepancies.md`](discrepancies.md), "Trap 1 and Trap 2: each flag
  word loads them").
- 53 cases that run twice with flags set (`flag_cases`): once with the
  two trap flags, once with all flags of executive mode except FPD. One
  more case starts with Overflow set. They test the words with
  `SPEC/FLAGS`, which load both trap flags (`AD FLAGS`, `JFCL FLAGS`,
  `SET AROV`, `SET PDL OV`, `NO DIVIDE`, `CLR FPD`), and the carry flags
  of DMOVN ([`discrepancies.md`](discrepancies.md), "Trap 1 and Trap 2:
  each flag word loads them" and "DMOVN: the carry flags of the
  complement"). They also run PUSHJ, JSR, JSP (DBus input 0), DMUL, the
  byte instructions, JFFO (the byte insertion of `[]_FE`), and FAD, FMP and DFAD
  (`SPEC/EXPTST`). A DPB of a 7-bit byte 5 into a word with bit 35 set
  keeps bit 35 (DBM input 1).
- 120 random floating point cases from a fixed seed (`random_floats`)
  run FAD, FADR, FSB, FSBR, FMP, FMPR, FDV, FDVR, FIX, FIXR, FSC, DFAD,
  DFSB, DFMP and DFDV.
  A third of the exponents are near 0 or 377, so that results overflow
  and underflow (`SPEC/EXPTST`).
- 42 DMUL cases: 40 have random double words, and two are the cases
  of [`discrepancies.md`](discrepancies.md), "DMUL: the carry flags of
  QMULT".
- 19 cases for words of the microcode that the lists above do not run
  (`coverage_cases`), so that the co-simulation of the logic compares
  them: ROTC, CIRC, LSHC, DDIV, HLLZ, HLLO, HRRO, XCT, SFM, BLTBU and
  BLTUB.
- 26 DDIV cases from a fixed seed (`random_ddivs`), with the signs of
  the dividend and the divisor mixed.

The test `the_flag_rules_of_the_microcode` checks these flag rules on
the model alone, with values from the reading of DPE9 and the microcode.

**Known differences.** The two processors can differ in a case of
[`impldef.md`](impldef.md) (decision 5): a case of level B, or of level
A with the state open ([`conformance.md`](conformance.md)). For a case
of the table with the value `mask` in this run, the test leaves out the
flags of the case; the other parts must agree (`pdp10::impldef`,
generated from `spec/impldef.toml`).

- **[measured]** 2026-11-28, with the lists of that date (42 cases in
  `cases`, 52 in `flag_cases`, no `coverage_cases` and no
  `random_ddivs`): 512 of the 714 runs agree, and 202 differ
  only in the masked flags. The masks apply to 140 runs for
  `trap-flags-clear`, 24 for `dmovn-carry` and 70 for `dmul-carry`.
  Without the mask of `dmul-carry`, 62 runs differ.
- `ks10-core-soft` follows the microcode in the cases
  `ash-trap-last-step` and `dmul-trap-old-overflow`, so they need no
  mask.
- The case "DMUL, with Overflow only" starts with Overflow set and the
  trap flags clear, so that `trap-flags-clear` does not hide the second
  one.

**[measured]** 2026-11-27: the run of that date executed these codes
(both fills, with the halt path). The table gives that run only.

| Field | Codes (octal) |
|---|---|
| `AD` | 0 1 2 5 11 21 22 23 24 25 30 31 32 33 34 35 36 37 40 41 42 44 45 46 47 50 51 55 57 65 70 72 73 74 |
| `DEST` | 0–7 |
| `SHSTYLE` | NORM, ROT, ASHC and LSHC left and right; ONES and DIV left |
| `SKIP` | 31 32 33 35 36 42 51 52 53 55 56 62 63 64 66 70 |
| `DISP` | 1 12 13 34 37 41 62 64 65 66 67 70 |
| `DBUS`, `DBM` | 0 1 2 3; 2 3 4 5 6 7 |
| `RAMADR` | 0 1 2 4 6 7 |
| `SCAD`/`SCADA`/`SCADB` | 1/1/0 2/0/0 2/0/1 3/0/1 3/1/0 3/1/3 3/3/3 4/0/1 4/1/0 4/1/1 4/1/2 5/1/0 6/0/0 7/1/0 7/3/0 7/7/0 |
| `SPEC` | 0 1 2 3 4 5 6 10 15 17 21 25 27 36 40 43 44 45 46 47 61 |

## Design decisions

1. 2026-11-27. The single-instruction test puts the ACs into block 0 of
   the RAM file and PC into the 2901 register ("Single instructions").
   Reason: a start through the console would add a JRST and its halt to
   each case, and the console start has its own test (`console.rs`).
2. 2026-11-28. The model decodes each word when it enters the control
   RAM ("The control RAM"). Reason: a microcycle then takes less host
   time, and the decoded values are the same information as the fields.
   **[measured]** 2026-11-28, the test `its_boot` of `ks10-core-uop`
   alone, release: 108.9 s before, 96.5 s after, with the same counts of
   instructions, microcycles and cache hits.
3. 2026-11-28. The model computes the arithmetic unit for the whole
   word, not slice by slice ([`data-path.md`](data-path.md), "Arithmetic unit"). Reason: the model is
   for the microcode, the result is the same, and it takes less host
   time. Before the change, a comparison with the loop over the slices
   on 20 million random cases found no difference. **[measured]**
   2026-11-28, the test `its_boot` of `ks10-core-uop` alone, release:
   224.6 s with the loop over the slices, 113.8 s with the whole word,
   and 108.9 s when the clock also takes F of D = 0 from the work before
   the clock. The three runs had the same counts of instructions,
   microcycles and cache hits.
4. 2026-11-28. The model and `emu/ks10-core-soft` do not run in step
   ("Time and the boot of ITS"). Reason: `emu/ks10-core-soft` does not
   run the microcode, and the microcode can have behaviour that is not
   intended.
5. 2026-11-28. In the single-instruction test, the two processors can
   differ in a case of [`impldef.md`](impldef.md) ("Single
   instructions"). Reason: they do not run in step
   (decision 4), so each can take its own choice in such a case.
6. 2026-11-29. The model loads any microcode into the control RAM, as
   the 8080 does ("DEC microcode"). Reason: the project does not exclude
   systems other than ITS, and TOPS-10 and TOPS-20 run on the DEC
   microcode.
7. 2026-11-29. The carry chain of a logic function is one addition
   ([`data-path.md`](data-path.md), "Arithmetic unit"). Reason: it gives the same carries in less host
   time. **[measured]** 2026-11-29: before the change, a counter in a
   copy of `its_boot` found 195 million microcycles that ran one by one.
   The rest of the 903 million were idle passes at once. With callgrind,
   `neoks10 run --cpu uop` with `tests/its-boot/boot.script` took about
   1520 host instructions for each of them. **[measured]** 2026-11-29,
   the test `its_boot` alone, release. The run had this change, the PI
   request as one mask, and no copy of the 2901 state for a byte loop
   that does not exist. Before: 23.44 s and 25.38 s. After: 20.06 s to
   21.66 s in three runs, with the same counts.
8. 2026-11-29. The model does the passes of the ITS idle loop at once
   with `Machine::step_idle` ("Time and the boot of ITS"). Reason: ITS is
   idle for most of its boot after "IN OPERATION". **[measured]**
   2026-11-29, the test `its_boot` alone, release: 96.5 s with `step`,
   24.7 s with `step_idle`, with the same counts of instructions,
   microcycles and cache hits.
9. 2026-11-29. The model runs the passes of a short loop at once, for
   any microcode ("Loops at once"). Reason: the systems wait in short
   loops, and the passes at once give the state of `step` in less host
   time.
10. 2026-11-29. Some functions work only with the ITS microcode
    ("Functions for the ITS microcode only"). Reason: they depend on the
    places where the ITS microcode keeps its state, and on the ITS idle
    loop.
11. 2026-11-30. The model takes the simplest definitions of step R2a of
    [`pl-core.md`](pl-core.md): no cache of the KS10 (decision 29), DP
    before the clock as Y with D = 0 and defined E603 lines (decision
    30), the number field for `RAMADR` 7 and `SPEC/FLAGS` (decision 31),
    the values before the clock (decision 32), DIAG ADR 0 outside the
    cleared word (decision 37), and `RAMADR` 1 as AC + ACN (decision 40).
    Reason: the hardware does not define these functions, or no supported
    microcode sees them, and the first core follows the model at each
    microcycle (decision 28). The stops of DP on the DBus, of the undriven
    E603 lines and of the byte loop go away. **[measured]** 2026-11-30,
    `make mips MIPS_CPU=uop`, three runs: 0.97 MIPS before (24.42 s to
    24.54 s), 1.33 to 1.34 MIPS after (17.72 s to 17.84 s), 23 715 098
    instructions in each run. The ITS boot of `its_boot` keeps its counts
    of instructions and microcycles, and the diagnostics of `make diag`
    keep their counts of instructions.
