# Verification

This document gives how each part of the project is tested, and the
current result of each test.
[`conformance.md`](conformance.md) gives the contract that the tests
check, and the definition of each comparison.
[`architecture.md`](architecture.md), "Verification", gives the levels.
[`AGENTS.md`](../AGENTS.md), "Build and verification", gives when each
test runs.

## Reference implementations

The ITS sources are at the pin of `3rdparty/its` (commit 83534677).
References name the file and the label in that tree. The reference
emulators are the submodules of the same tree:

| Emulator | Path | Pin | Use |
|---|---|---|---|
| sims `pdp10-ks` (Richard Cornwell) | `tools/sims` | [`oracle/sims.pin`](../oracle/sims.pin) | The ITS build of step 0 uses it (`Makefile`, variable `KS10`) |
| KLH10 | `tools/klh10` | [`oracle/klh10.pin`](../oracle/klh10.pin) | Second reference |

KS10FPGA is the submodule `3rdparty/KS10FPGA`
([`oracle/ks10fpga.pin`](../oracle/ks10fpga.pin), shallow;
[`.gitmodules`](../.gitmodules)).
It is a KS10 in Verilog with the data path of the DEC schematics: ten
am2901 slices, the SCAD, the dispatches and the microsequencer
(`fpga/ks10/cpu`). It is the reference for the data path of the
microcode-level model ([`emulator.md`](emulator.md), "Design
decisions", the decision on KS10FPGA). Its
console processor is a program on an ARM, not the 8080 program.

Step 0 built ITS with `make EMULATOR=pdp10-ks` on the host on 2026-11-26.
The machine configuration of that build is `DB` in
`build/pdp10-ks/config.202` of the ITS tree.

KS10FPGA has no license file at the top. Its Verilog files say LGPL 2.1
in their headers, and its microcode files have the DEC hobbyist license.
This project reads it as a reference only
([`AGENTS.md`](../AGENTS.md), "Tests").

## Tests

- Each instruction: random differential runs against the reference
  emulator; see [Differential runs](#differential-runs).
- The DEC KS10 diagnostics (`make diag`); see [Diagnostics](#diagnostics).
- The device side of the core in the PL: `tests/deadline.rs` of
  `emu/ks10-core-uop` runs the protocol of the PS for the device stops
  on the model alone, and must give no miss on the ITS boot (`make
  microcode`), DSKEC on V117 and DSKAI (`make diag-uop`). Three
  negative runs must give misses ([`pl-core.md`](pl-core.md), decision
  54; [`microcode-model.md`](microcode-model.md), "Tests of the
  model").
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
     processors ([`emulator.md`](emulator.md), "Checkpoints").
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
  **[measured]** 2026-12-01, x86-64 host, the tree of commit 9b98f04
  (step R2b): the soft core did 23384751 instructions at 25.90 to
  26.42 MIPS, and the model, at 40 ns for each microcycle, did 23975785
  instructions at 1.21 to 1.22 MIPS, in three runs each. The two
  processors do not run in step, so their counts differ.
  [`pl-core-results.md`](pl-core-results.md), "Step R2b", gives the
  rates before that step. Since step R2d (decision 34 of
  [`pl-core.md`](pl-core.md)), the model does 23982048 instructions, at
  1.27 to 1.29 MIPS **[measured]** 2026-12-02 (commit 11646b1;
  [`pl-core-results.md`](pl-core-results.md), "Step R2d").

  A comparison with SIMH `pdp10-ks` **[measured]** 2026-11-28, x86-64
  host: SIMH at the commit of `oracle/sims.pin`, `neoks10` after commit
  ce291d9. The `neoks10` row is older than the result of f550099
  above, so its rate is not the current rate of the soft core.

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

  - The `neoks10` row: 30.16 to 31.30 MIPS in three runs, after commit
    ce291d9. With `--no-idle`, the same run does 141760364
    instructions in 3.26 s, 43.4 MIPS.

  - The two programs do not run the same instructions. The clock of
    SIMH follows the host clock, so ITS gets other interrupt times and
    other I/O times.
  - A first run of the `-O2` build, with the counter but without the
    time, did the idle loop at 47 MIPS. Thus the rate of SIMH in the
    idle loop changes much with the build.
  - The run to `:KILL` takes 137.7 s on SIMH and 0.77 s on `neoks10`.
    In about 140 s of KS10 time, ITS waits (for the time from the
    network, for example). SIMH waits in host time. `neoks10` does the
    idle passes at once (see "The idle loop" in [Time](emulator.md#time)).
- `make its-build`: build ITS from source with the scripts of `its/`.

## Differential runs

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
   which the HALT of `emu/ks10-core-soft` writes. KLH10 does not write
   the block, so this hides a difference with no case yet.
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
  differ by 60 or less (`docs/unknowns.md`; for the exponents,
  `docs/discrepancies.md`, "FAD with a large exponent difference").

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

### Masks of the differential runs

`spec/gen_impldef.py` writes the processor cases of the table into
`emu/pdp10/src/impldef/table.rs`. `pdp10::impldef` has one Rust function
for each predicate of the table, with its own tests. Each run uses them
in this way:

- The runs against SIMH and KLH10 (`emu/ks10-core-soft/tests/oracle.rs`)
  do not compare a case with the value `skip`. For a case with `mask`,
  they leave out its flags in each PC word.
- The single-instruction test of `ks10-core-uop` against
  `ks10-core-soft` (`emu/ks10-core-uop/tests/instructions.rs`) leaves out
  the flags of each case with `mask`.
- If a case with `not-generated` matches an instruction of a run, the run
  fails: the table is wrong. A mask of a field that the run cannot leave
  out also fails the run.
- A predicate that needs a run, not the operands (`page_fail`,
  `unnormalized_operand`), does not match. Such a case has the value
  `not-generated` in each run.

The limits of the case generators in "Differential runs" are not cases
of the table. They belong to the coverage of each run.

## Diagnostics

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
   (2026-11-27, trace of the CTY output loop of `SUBSM`;
   [`emulator.md`](emulator.md), "Input without loss", has the number). Such a program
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
V123 and V130 ("DEC diagnostics on the DEC microcode" below). It also
boots the TOPS-10 tape ([`microcode-model.md`](microcode-model.md), "A
DEC tape: TOPS-10 7.04") and runs DSXLA ("The diagnostic magtape DSXLA"
below).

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
- `DSKEB` tests the cache. Its AC block test passes. The tests
  `PHYCHK`, `CACCHK`, `HOALIT`, `UECHEK` and `EUCHEK` tell a hit from a
  miss with `RDTIME` against a threshold (DSKEBM.MAC). The design has no
  cache of the KS10 ([`pl-core.md`](pl-core.md), decision 29), so these
  tests do not apply. The time base of the model also counts
  instructions, so a page takes the same time in each case
  ([DEC diagnostics on the model](#dec-diagnostics-on-the-model)).
  `LOALIT` checks only the data and the write-through, without
  `RDTIME` (DSKEBM.MAC, `LOALIT`).
- `DSKFA` prints the times of instructions and has no expected values.
  It is the only processor diagnostic that executes `RDIO` and `WRIO`
  (DSKFAM.MAC, an RH11). The design goal is not the timing of a KS10
  ([`architecture.md`](architecture.md), decision 2), so it does not
  apply. It is not in SMCPU.CMD.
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

### DEC diagnostics on the model

`emu/ks10-core-uop/tests/diag.rs` runs the programs of SMCPU.CMD on the
model, with the switches and pass criteria of `emu/ks10-core-soft`
([Diagnostics](#diagnostics)). The diagnostics are
recorded data of the machine (rank 2), so they check the microcode paths
and the data path without `emu/ks10-core-soft`. `make diag` runs them.
A program that reaches a function that the model does not have is
PENDING: it is neither a pass nor a failure.

**[measured]** 2026-11-27, the ITS listing 262:

- Pass: DSKAA to DSKAH (PASCNT), DSKAI to DSKAM, DSKCA to DSKCF and
  DSKBA ("END PASS n."). Under SUBSM, the instruction counts equaled
  those of `emu/ks10-core-soft` while the model counted device time in
  instructions. Since the time base of [`time.md`](time.md) (step R2b),
  the model counts about 5.4 million instructions more for each of
  DSKAI to DSKAM and DSKCA to DSKCF **[measured]** 2026-11-30 (for
  example DSKAI: 7 858 756 against 2 425 010), and DSKBA 1.7 million
  more (86 471 588 against 84 802 341). A probable cause is the
  CTY output delay of 1 ms of device time, because the programs wait for
  each character **[estimate]**. At 40 ns for each microcycle, the wait
  for one character is about 5300 instructions of the model, against
  1000 of `emu/ks10-core-soft` **[measured]** 2026-12-01: DSKAI under
  SUBSM, 355 gaps of 1.0 ms to 1.1 ms between two characters of the CTY
  output, median 5326 instructions, 4.69 microcycles for each
  instruction (a program outside the repository that counts the
  instructions and the device time between two characters).
- DSKCG runs tests 1 to 8 without an error, with the fixture of
  `emu/ks10-core-soft`, to the start of test 9 (035223). With the time
  base in instructions, the model counted 1 483 955 instructions and
  `emu/ks10-core-soft` 1 483 954. The model also counts the JRST with
  which the console starts the program. With the time base of
  [`time.md`](time.md), the model counts 3 040 181 **[measured]**
  2026-11-30; the probable cause is the same CTY output delay.
- Not run: DSKEA and DSKEC, for the reasons of `emu/ks10-core-soft`. On
  the DEC microcode they pass ("DEC diagnostics on the DEC microcode").
- Not run: DSKEB ("Which programs apply"). Five of its cache tests
  tell a hit from a miss by time: RDTIME before and after a page of
  JFCLs, against a threshold in ticks of the 4 MHz clock (DSKEBM.MAC,
  `PHYCHK`, `CACCHK`). The model has no cache of the KS10, and its time
  base counts instructions. **[measured]** 2026-11-28, with the cache in
  the model: under SUBSM with the switches 000100, the model fails the
  first cache test, "PHYSICAL EXEC CACHE CHECK, CACHE HITS WHEN MISSES
  EXPECTED". This run on the ITS microcode has not run again since the
  model lost its cache (step R2a).

### DEC diagnostics on the core in the PL

`make cosim-diag` runs the programs that run alone, DSKAA to DSKAH, and
DSKEC under SUBSM, on the Verilator model of the core of
[`pl-core.md`](pl-core.md). The model
runs beside it, and the two are compared at each microcycle
([`pl-core.md`](pl-core.md), "Verification"). The build has 3 clocks for
each microcycle and the fill 0, as `tests/diag.rs` has. The programs run
on the ITS microcode of the build. They run again on the DEC microcodes
V117, V123 and V130 of "DEC diagnostics on the DEC microcode" (the
variable `KS10_DIAG_COSIM_UCODES`). The testbench loads each through the
port of the PS into a build with an empty control RAM, and the model
gets the same words (`tb_ks10 --load-cram`).

**[measured]** 2026-12-02, the core of step R2d (PASCNT is octal):

| Microcode | DSKAA to DSKAG | Microcycles compared | DSKAH | Microcycles compared |
|---|---|---|---|---|
| ITS | Pass (PASCNT 100) | 3 428 249 | Pass (PASCNT 10), 952 WRU cycles | 1 471 411 |
| V117 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |
| V123 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |
| V130 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |

No microcycle differs. DSKAH has WRU cycles, and the testbench answers
each I/O stop of the core with the answer of the model. These programs
write no page table entry, so they do not test paging.
[`pl-core-results.md`](pl-core-results.md), "Step R2c" and "Step R2d",
gives the count of each program.

DSKEC, the paging diagnostic of the DEC microcode, runs on V117, V123
and V130 only (the variable `KS10_DIAG_COSIM_SUBSM`). It runs under
SUBSM with the switches of "DEC diagnostics on the DEC microcode", and
its pass criterion is "END PASS 1." on the CTY with no "ERROR". The
script of the CTY of the model answers the questions of SUBSM, and the
testbench serves the device stops of the core with the model
([`pl-core.md`](pl-core.md), decision 54).

**[measured]** 2026-12-02, the core of step R2e2, `make cosim-diag`:

| Microcode | Result | Instructions | Microcycles compared | Page writes (with VMA SWEEP) | Page fail words | Device stops: doorbell, deadline, CTY |
|---|---|---|---|---|---|---|
| V117 | "END PASS 1." | 2 729 156 | 18 140 835 | 576 659 (554 606) | 22 964 | 344, 1079, 8 |
| V123 | "END PASS 1." | 2 729 156 | 18 140 835 | 576 659 (554 606) | 22 964 | 344, 1079, 8 |
| V130 | "END PASS 1." | 2 841 586 | 18 127 347 | 576 659 (554 606) | 22 963 | 345, 1079, 8 |

No microcycle differs, and each device stop of the core is the stop
that the testbench predicts.

`make cosim-long` runs the long programs on one build of the core with
3 clocks, the fill 0 and 512 Ki words ([`pl-core.md`](pl-core.md),
decision 55). The SMCPU programs that run under SUBSM run on the ITS
microcode and on V117, with the switches and the ends of
`emu/ks10-core-uop/tests/diag.rs`: "END PASS n." for the iterations n
of SMCPU.CMD, and DSKCG on the ITS microcode up to test 9. DSKDA runs on
V117 with the right half of the switches 010000. The ITS boot runs to
"IN OPERATION" on a copy of the disk image.

**[measured]** 2026-12-02, the core of step R2e2, `make -j8 cosim-long`:

| Microcode | Programs | Result | Microcycles compared |
|---|---|---|---|
| ITS | The ITS boot | "IN OPERATION" | 126 122 504 |
| ITS | DSKAI to DSKCF (11 programs) | "END PASS 64." each, no "ERROR" | 469 053 171 |
| ITS | DSKCG | Tests 1 to 8, no "ERROR" | 18 065 341 |
| ITS | DSKBA | "END PASS 1.", no "ERROR" | 614 705 118 |
| V117 | DSKAI to DSKCF (11 programs) | "END PASS 64." each, no "ERROR" | 469 492 786 |
| V117 | DSKCG | "END PASS 64.", no "ERROR" | 319 200 830 |
| V117 | DSKBA, DSKEA | "END PASS 1.", no "ERROR" | 83 643 446, 50 667 541 |
| V117 | DSKDA, right half 010000 | "END PASS 1.", no "ERROR" | 906 534 873 |

No microcycle differs. [`pl-core-results.md`](pl-core-results.md),
"Step R2e2", gives the count of each job and the rate.

`ks10-pl lockstep` runs DEC diagnostics on the system `ks10_sys`: on the
board, or on its Verilator model with `--sim`
([`pl-core.md`](pl-core.md), decision 56, and "Verification", "The
lockstep mode"). The core runs at full speed with `RUN_LIMIT` 1000, and
the PS serves its stops with its own devices and its own `Console`. At
each stop the model steps to the same microcycle, and the cause, the
counts, `STOP_TIME`, the signature and the effects of the PS must be
those of the model. At each LIMIT stop and at the end of each program,
`TIME`, `TIME_REM`, `MSEC` and `MSEC_REM` of the core are compared with
the time base of the model. At the end of each program the state, all
guest memory, the page table and the CTY text of the PS are compared.
`make cosim-sys` runs three sessions on the Verilator model of the build
with 3 clocks and the fill 0, each from one power on. The third changes
the increment of both sides to 1000/3 ns after the power-up
(`--ucycle-ns`; [`pl-core.md`](pl-core.md), decisions 64, 68 and 69).

**[measured]** 2026-12-03, `make cosim-sys` on the fix commit of step
R2e3, b5ac61c4 (the times are those of the `.log` files):

| Session | Programs | Result | Microcycles | Stops for the PS: I/O, DOORBELL, DEADLINE, CTY | Time |
|---|---|---|---|---|---|
| `sys-lockstep-its.txt` | DSKAA to DSKAH, ITS microcode | Pass (PASCNT 100, DSKAH 10) | 4 898 000 | 952, 0, 196, 0 | 47.1 s |
| `sys-lockstep-v117.txt` | DSKAA to DSKAH, V117 | Pass (PASCNT 100, DSKAH 10) | 4 894 000 | 952, 0, 195, 0 | 47.5 s |
| The same session | DSKEC under SUBSM, V117 | "END PASS 1." | 18 143 000 | 1, 345, 1080, 8 | 140.0 s |
| The same session | DSKEA under SUBSM, V117 | "END PASS 1." | 50 634 000 | 70, 359, 2187, 8 | 372.2 s |

Each program passes, and each stop is equal. The microcycles of a
program count from the master reset before it to the stop at which its
end shows, a multiple of `RUN_LIMIT`. The time of a row is the sum of
its programs; the ITS session takes 48.8 s and the V117 session 561.5 s.

**[measured]** 2026-12-03, the same two sessions on the board, with the
bitstream of `BUILD` b5ac61c4 and the fill 0: each standard output is
equal, byte for byte, to the text of `make cosim-sys`. The ITS session
takes 90.8 s, and the V117 session 1350.5 s (DSKEC 331.7 s, DSKEA
928.2 s). [`pl-core-results.md`](pl-core-results.md), "Step R2e3", has
all the board sessions.

**[measured]** 2026-12-03, `make cosim-sys` on f107c53 (step R2f): the
texts of the two sessions of the table above are byte for byte those of
step R2e3.
The third session, `sys-lockstep-v117-u333.txt`, DSKEC under SUBSM on
V117 at 1000/3 ns: "END PASS 1.", 1 107 220 instructions, 10 658 000
microcycles, equal at 10 657 LIMIT stops; stops for the PS: I/O 1,
DOORBELL 345, DEADLINE 3821, CTY 8; 86.0 s. At the change, `TIME` is
25 640 ns, and the MSEC remainder 1240 of 10 000 becomes 3720 of
30 000.

### DEC diagnostics on the DEC microcode

`emu/ks10-core-uop/tests/diag.rs` runs SMCPU.CMD on V117, V123 and V130, with
the pass criteria of "DEC diagnostics on the model". The differences:

- SUBSM gets the left half switches 0. Paging and traps are on, as on a
  DEC system (`DSKAM.TXT`, section 4.0).
- DSKCG, DSKEA and DSKEC run under SUBSM to the end of a pass. DSKCG
  needs no fixture.
- A halt is HALT LOOP after the microcode cleared CONTINUE: the tag
  `HALTLP` is a symbol of the ITS microcode.
- DSKEB is not run, for the reason of "DEC diagnostics on the model".

**[measured]** 2026-11-30, instructions to the pass criterion, with the
time base of [`time.md`](time.md) at 40 ns for each microcycle:

| Program | V117 and V123 | V130 |
|---|---|---|
| DSKAA to DSKAG (64 passes) | 34763 to 121483 | 34763 to 121483 |
| DSKAH (8 passes) | 223426 | 223906 |
| DSKAI to DSKAM, DSKCA to DSKCE (`END PASS 64.`) | 7548881 to 7837861 | 7659200 to 7948258 |
| DSKCF (`END PASS 64.`) | 10867270 | 11121477 |
| DSKCG (`END PASS 64.`) | 30244826 to 30244832 | 30551377 |
| DSKBA (`END PASS 1.`) | 12011884 | 12217987 |
| DSKEA (`END PASS 1.`) | 5644698 to 5644699 | 5870369 |
| DSKEC (`END PASS 1.`) | 2733568 | 2846006 |

All 23 programs pass on the three microcodes. V117 and V123 give the
same count for each program, within 6 instructions: a 1 ms tick in an
instruction depends on its microcycles. Against the time base in
instructions, the counts of DSKAI to DSKAM and DSKCA to DSKCG grew by
5.4 to 5.6 million, and those of DSKBA, DSKEA and DSKEC by 1.5 to 1.7
million. DSKAH counts one instruction less. A probable cause is the
CTY output delay, as on the ITS microcode **[estimate]** ("DEC
diagnostics on the model"). Tests of the test, 2026-11-29:

- Without the page fail of a write test to a page that is not writable
  (`Machine::page_fails`, DPM6 E41), DSKEC printed an error message on
  V117. With the same change, all programs of the ITS microcode passed:
  with `INHPAG`, they do not use paging.
- With the V130 RAM file of KS10FPGA (bit 35 lost), DSKAA to DSKAH stop
  at the second instruction.

DSKEC test 22 takes its interrupt from APR flag 27 (NXM), not from the
1 ms clock **[measured]** 2026-11-30 (a run of the model). Test 4 sets
the flag, DSKEC does not clear it, and the NXM interrupt is on channel 1.
If the flag is cleared, the model fails test 22 ("UNEXPECTED TIMER
INTERUPT"). Test 22 is thus not a test of a tick inside an instruction.

DSKEC meets the 1 ms tick in a page fail at 40 ns: the refill of an
indirect pointer tests the tick (`PTRIND`, `SKIP/-1 MS`) and goes to
`PFTICK` **[measured]** 2026-11-30 (`dskec_takes_the_tick_in_a_page_fail`:
3, 3 and 2 microcycles at `PFTICK` on V117, V123 and V130).

DSKDA, the processor and memory reliability test, is not in SMCPU.CMD.
`tests/diag.rs` runs it on V117 under SUBSM, to `END PASS 1.`
(`DSKDA.TXT` of the KLAD sources, 3.2 and 3.3) **[measured]**
2026-11-29:

- With all switches 0, the model that ran the 1 ms clock at instruction
  boundaries ended the pass with one error message: "INTERRUPT DID NOT
  OCCUR DURING BLT". The test waits for a tick of the 1 ms clock,
  enables its interrupt, and expects the next tick in a BLT of 2001
  (octal) words (`DSKDAM.MAC`, `BLTTST`).
- With the time base of [`time.md`](time.md), the tick comes in the
  microcycle of the carry. With all switches 0, DSKDA fails at 40, 150,
  155 and 159 ns for each microcycle, and passes at 160 to 170 ns and at
  250 ns **[measured]** 2026-11-30 ([`time.md`](time.md), "DSKDA"). The run
  at 250 ns (`END PASS 1.` after 124576503 instructions) is the
  regression test of the time base in microcycles,
  `dskda_all_switches_0_at_250_ns`. A changed copy of the model that
  holds each tick until the `NICOND` word also passes it, so it is not
  a test of the tick inside an instruction ([`time.md`](time.md),
  "DSKDA"). Why that copy passes is not examined.
- With the right half switch `INHBLT` (010000, `DSKDAT.MAC`), which skips
  that test, DSKDA printed `END PASS 1.` with no error message after
  122497972 instructions at 40 ns **[measured]** 2026-11-30. Its random
  instructions, arithmetic, interrupt and memory tests passed. It ran at
  512 Ki words, so it skipped its NXM test (`DSKDAM.MAC`, `NXM256`).
- At 512 Ki words, DSKDA skips its NXM test NXMTST: the test runs only
  below 256 Ki words (`DSKDAM.MAC`, `NXMTST`). Below 256 Ki words the
  test fails on the model with "GOT NON-EX-MEM INTERRUPT WITHOUT NXM
  FLOP SET": the interval timer flag interrupts first. No source read
  shows that the data path of the model is wrong, and the case stays
  open ([`discrepancies.md`](discrepancies.md), "DSKDA: the NXM test
  below 256 Ki words"). So DSKDA runs with `INHBLT` and `INHNXM` (014000)
  below 256 Ki words.

### Second round: memory and device diagnostics

These programs of
`ks_diag_gs.tap.bz2` are not in SMCPU.CMD. Except DSKDA, no tape has
their documents, so each run starts from the questions that the program
asks. They ran on the microcode-level model with the DEC microcode V117,
under SUBSM with all switches 0, with an empty scratch RP06 image on
unit 0 and an empty scratch tape on transport 0 **[measured]**
(2026-11-29):

| Program | Function (its title) | State |
|---|---|---|
| DSKDA | CPU and memory reliability | Passes with `INHBLT` at 40 ns, and with all switches 0 at 160 to 170 ns and at 250 ns ([DEC diagnostics on the DEC microcode](#dec-diagnostics-on-the-dec-microcode)); `tests/diag.rs` |
| DSMMB | BLT and floating 1-0 memory exerciser | `END PASS 1.` after 76311075 instructions (2026-11-30, 40 ns), no error; `tests/diag.rs` |
| DSMMC | Fast AC diagnostic | `END PASS 1.` after 10425949 instructions (2026-11-30, 40 ns), no error; `tests/diag.rs` |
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
the DEC manuals before a change ([`machine.md`](machine.md), "Open items").

### The diagnostic magtape DSXLA

On a real KS10, the monitor `SMMAG`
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
  DSKEB fails its first cache test, "CACHE HITS WHEN MISSES EXPECTED".
  `SMMAG` halts. **[measured]** 2026-11-30, the model without the cache
  of step R2a: the same instruction count, and the same stop of DSKEB
  (`tests/dsxla.rs`).
- **[measured]** 2026-11-30, the time base of step R2b at 40 ns for
  each microcycle: the same programs pass, and DSKEB stops in the same
  way, after 21251827 instructions in total (`tests/dsxla.rs`).
- **[measured]** 2026-12-02, the I/O cycles of decision 34 of
  [`pl-core.md`](pl-core.md): the same programs pass, and DSKEB stops
  in the same way, after 21255049 instructions in total.
- A test of the test: without the check of the user bit of a page table
  entry (`page_fails`), the microcode did no instruction for 10 million
  microcycles in DSKEA, and the test failed. The test stops a run after
  10 million microcycles without an instruction, as `tests/diag.rs`
  does: without that limit, a run of this kind did not end.

A record of odd length has a pad byte in the SIMH format **[emulator]**
(sims 9556eca0, `sim_tape.c`, `sim_tape_wrrecf`). **[measured]**
2026-11-29, the first version of `tests/dsxla.rs`: without the pad byte,
the bootstrap read the tape out of step and halted at 1002.

### The tapes

`third-party.lock` lists the files from bitsavers.org and
pdp-10.trailing-edge.com, and `make references` copies them into
`references/`. The tapes (TOPS-10 BACKUP format; `t10backup` of `tools/tapeutils` in the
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
