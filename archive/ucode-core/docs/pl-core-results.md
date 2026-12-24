# Results of the first core in the PL

This document records the results of the steps of the first core in the
PL. [`pl-core.md`](pl-core.md) gives the design, the decisions and the
plan of the steps. A decision number is a decision of `pl-core.md`.

## Decisions 16 to 18

These notes belong to step R1. [`pl-core.md`](pl-core.md), "Decisions",
keeps one line for each under the same number.

16. **Values of decision 12 in step R1.**
    - A shift line of E603 that nothing drives takes a value. The model
      stops if a word reads such a line.
    - VMA, the APR enables and PI keep 36 bits, as in the model. The
      co-simulation then compares them without masks.
    - The I/O bus state stays at its power-on value 0, and the
      diagnostic address of the CRA is 0. Step R2 adds the I/O bus
      state; the core has no diagnostic address (decision 37).
    - The output `o_scope` shows a microcycle that leaves the scope of R1.
      Since step R1c it is a synthesized output: the register block stops
      a run on it (decision 24).
17. **The program flags have a test port.** The single-instruction
    programs set the flags between microcycles, as
    `emu/ks10-core-uop/tests/instructions.rs` does. The register `FLAGS`
    of version 2 of the register map is this port.
18. **The microcycle record shows more state.** `ks10_ucycle` has the
    console inputs with HALT LOOP, the latches of the data path, E603 and
    the word of a RAM file write (`spec/capi.toml`). Reason: an error in
    this state shows up only some microcycles later, or never.

## Step R1

**[measured]** 2026-11-29: `make cosim`, Verilator 5.054,
`tb/ks10/tb_ks10.cpp` against the model at the same commit.

- Builds: the fills 0 and `a5a5a5a5a5` (hex), each with `CYCLE_CLOCKS` 1
  and 3. Seeds 1, 2 and 3 of the memory wait clocks (0 to 4 clocks).
- Runs: the power-up sequence to HALTLP, then 415 single-instruction
  cases. Each case runs power-up again, then the console command SI.
  The cases are the fixed ones, the random ones from fixed seeds, those
  with flags set, and RDTIME.
- Result: in each build and with each seed, all 416 runs agree with the
  model at each microcycle. That is 322 899 microcycles for each run of
  the testbench. Power-up takes 642 microcycles from each fill.
- No run left the scope of R1, and the model did not stop in any run.
  In each build, IORDI ends with scope bit 1 and WRHSB with scope bit 2.
- The fields compared: each field of `ks10_ucycle`, with E603 where the
  model defines it. The fields of I/O and devices are 0 in the model; the
  core has no such state in R1.
- The runs use 755 addresses of the control RAM. The deepest stack is 5
  places. No word page-fails.
- Cases for words that no other case runs: ROTC and CIRC in both
  directions (shift style 7), LSHC with a negative count and a negative
  AC (style 5 on a right shift), DDIV (the words with MULTI PREC),
  HLLZ, HLLO, HRRO, XCT, SFM, RDTIME (different sources for the two
  halves), and BLTBU and BLTUB (a right shift of Q with the left half
  held). For each group, a mutant of the logic that changes only these
  words survives the earlier cases and dies with the new ones
  **[measured]** 2026-11-29 (`tb/mutate.py`, `test_ks10_mutant`).
- In the DDIV words with MULTI PREC, the word before each one has FUNC
  01 = 0: it is an ADD or a SUBS **[microcode]** (simple.42, DDIV5 to
  DDIV8A). So MULTI PREC cannot change their function; it changes only
  their CARRY IN, and the cases compare that. The pair LSRC 5 and RSRC 7 is in I/O words
  only (inout.50, IORD), outside the scope of R1.

Mutants **[measured]** 2026-11-29, with the 415 cases (`tb/mutate.py` of
`make mutate`, 20 mutants for each module, mutation seed 1; each mutant
ran all cases with `CYCLE_CLOCKS` 1 and the fill `a5a5a5a5a5`, and with
`CYCLE_CLOCKS` 3 and the fill 0). Step R1b mutated the other modules
again; their results are in "Step R1b".

| Module | Killed | Surviving mutants |
|---|---|---|
| `ks10_core_pkg` | 0 of 2 | Bit 35 of BYTES, which no user reads; PI level 1, no PI in the cases |
| `ks10_drom` | 0 of 0 | The module has no operator to mutate |
| `ks10_mem` | 17 of 20 | FORCE USER, PXCT, NXM ERR apart from BAD DATA ERR |
| `ks10_apr` | 13 of 20 | The power-on values of the MSEC COUNT state, which the tick before each case sets; SPEC/APR FLAGS with NXM ERR, TRAP EN, PI NEW |
| `ks10_seq` | 16 of 20 | Power-on and start values of the clock count, and the write strobe of a read: no change of the state |

The cases do not use these parts of the core: the page fail, the PAGE
FAIL dispatch, CRAM RESET and the diagnostic address, the program
interrupts, the user mode, PXCT ON, DBM inputs 0 and 1, and the
special functions APR FLAGS, PXCT EN (16) and CLR 1 MSEC
**[measured]** (`tb_ks10 --coverage`, the same runs). The diagnostics and
the ITS boot of step R2 use them.

The surviving mutants of `ks10_scad`, `ks10_cra`, `ks10_alu` and
`ks10_core` in step R1 show more parts that the cases do not reach: the
SCAD function A*2, the SCADA input PTR44, the skips TXXX and DP CRY1
with both inputs 1, the skip of an unused select value, the power-on
value of E603 FUNC 01, and the hold of INTERRUPT REQ in a MULTI SHIFT
word **[measured]** 2026-11-29 (`tb/mutate.py`, mutation seed 1, the
runs above). The first word of each case loads E603 before a word reads
it. The other E603 values are not defined at power on, and the model
stops if a word reads one (decision 16). The table of "Step R1b" gives
the current results of these modules.

## Step R1b

Step R1b gives the control RAM a port of the PS (decision 9), and removes
the forms of the logic that took values of the ITS microcode (decision
12): `RAMADR` 7 and `SPEC/FLAGS` take DBM, the DBus takes DP before the
clock as the model does (decision 5), and `o_scope` no longer reports
field values. The bits that the RAM file does not carry
(`CRAM_CARRIED`) do not reach the control RAM. The model keeps them in
its microword, but no function of the model reads them, so the results
are the same.

The C interface makes a model with a given control RAM
(`ks10_uop_new_cram`, `spec/capi.toml`): two values of 64 bits for each
microword, bits 107 to 64 of the 108-bit word in the first value.

**[measured]** 2026-11-29: `make cosim`, Verilator 5.054,
`tb/ks10/tb_ks10.cpp` against the model at the same commit. Builds: the
fills 0 and `a5a5a5a5a5` (hex), each with `CYCLE_CLOCKS` 1 and 3, once
with the ITS microcode as the initial contents and once with an empty
control RAM.

- The single-instruction suite of step R1 (power-up and 415 cases, seeds
  1 to 3) agrees at each microcycle in all 8 builds: 322 899 microcycles
  for each run of the testbench. In the builds with an empty control RAM,
  the testbench first loads the ITS microcode through the port, and the
  model gets the same words.
- 10 directed cases (`tb_ks10 --directed`) give the results of the model
  in each build with an empty control RAM. They are words that random
  words reach seldom: the byte insertion of DBM with a function that does
  not depend on D (OR with all ones, AND and NOT R AND S with 0), the byte
  loop of DBM in the `RAMADR` 7 address, and DBM APR with and without
  PAGING OK. The last one must end with scope bit 4.
- Random microwords (`tb_ks10 --fuzz`): 800 runs in each build, at most
  5000 microcycles each, the seeds 1 to 800 in the builds with an empty
  control RAM and 801 to 1600 in the others. 11 060 994 microcycles
  agree; no run differs.
- The fill sets the state at power on, so the two fills give different
  runs from the same words. `CYCLE_CLOCKS` 1 and 3 give the same
  microcycles.
- `make cosim` takes 2.5 to 4 minutes, with the builds of the
  testbenches.

**[measured]** 2026-11-29: `make cosim-fuzz`, 20 000 runs from seed
100001 in each of the four builds with an empty control RAM, at most 5000
microcycles each. 133 501 984 microcycles agree, and no run differs:
34 247 322 for each build with the fill 0 and 32 503 670 for each build
with the fill `a5a5a5a5a5`. The ends of the runs of one build of each
fill:

| End of the run | Fill 0 | Fill `a5a5a5a5a5` |
|---|---|---|
| The limit of 5000 microcycles | 6288 | 6219 |
| Scope bit 0, paging | 81 | 682 |
| Scope bit 1, I/O | 15 | 2775 |
| Scope bit 2, a nonexistent address | 1105 | 104 |
| Scope bit 3, the doorbell | 2507 | 94 |
| Scope bit 4, PF DISP with paging | 135 | 416 |
| The model has I/O or device events | 2584 | 155 |
| The 1 ms clock of the device time | 221 | 300 |
| Stop: DP depends on the DBus, which selects DP | 1787 | 478 |
| Stop: DISP/MUL while E603 QR 37 is not defined | 1726 | 455 |
| Stop: E603 FL 02, CARRY 02 or CARRY OUT is not defined | 1133 | 772 |
| Stop: SCAD, DBM 1 or DBM 2 needs DP, which depends on the DBus | 886 | 243 |
| Stop: an I/O read, WRU or vector cycle that the model does not answer | 1093 | 185 |
| Stop: a page table entry that nothing wrote (also in PF DISP), or a virtual I/O cycle | 367 | 6450 |
| Stop: a page fail in a word with SPEC/NICOND | 48 | 669 |
| Stop: a byte loop of DBM where DP is not D or has another use | 24 | 3 |

With the fill `a5a5a5a5a5`, PAGE EN and the VMA flags are 1 at power on,
so more runs reach the page table and I/O. In the runs of the fill 0,
the words that ran had `RAMADR` 7 with a DBM other than # in 5 078 816
microcycles, `SPEC/FLAGS` with a DBM other than # in 802 221, a source
with D and a `DEST` other than 0 in 9 549 647, and `MULTI SHIFT` in
6 908 685 (`tb_ks10 --fuzz --coverage`).

**The tests find the old forms.** **[measured]** 2026-11-29: the random
microwords (100 runs, the fill `a5a5a5a5a5`, `CYCLE_CLOCKS` 1) on cores
with one form of step R1 put back. # in place of DBM with `RAMADR` 7: 14
runs differ. # in place of DBM with `SPEC/FLAGS`: 18 runs. DP before the
clock as the A register or 0: 49 runs. No read of the control RAM while
the core is stopped: all runs differ at the first microcycle. The byte
insertion with DP of Y with D = 0 in each case: no run differs, but the
directed cases do.

**Mutants** **[measured]** 2026-11-29 (`tb/mutate.py` of `make mutate`,
mutation seed 1; each mutant runs with `CYCLE_CLOCKS` 1 and the fill
`a5a5a5a5a5`, and with `CYCLE_CLOCKS` 3 and the fill 0). First all
single-instruction cases; for a mutant that they do not kill, then the
directed cases and 200 runs of random microwords. "New lines" are
mutants only of the lines of step R1b (`--match`). The rows of
`ks10_core` ran with the 10 directed cases, the other rows with the
first 8 (without DBM APR).

| Module | Mutants | Killed by the cases | Killed only by the directed cases or the random microwords | Surviving |
|---|---|---|---|---|
| `ks10_alu` | 20 | 14 | 6 | 0 |
| `ks10_alu`, new lines | 20 | 5 | 15 | 0 |
| `ks10_cra` | 20 | 17 | 3 | 0 |
| `ks10_cra`, new lines | 7 | 2 | 4 | 1 |
| `ks10_scad` | 8 | 5 | 3 | 0 |
| `ks10_dbus` | 12 | 12 | 0 | 0 |
| `ks10_dbus`, new lines | 4 | 4 | 0 | 0 |
| `ks10_ramfile` | 2 | 2 | 0 | 0 |
| `ks10_flags` | 20 | 18 | 2 | 0 |
| `ks10_core` | 20 | 14 | 5 | 1 |
| `ks10_core`, new lines | 13 | 1 | 10 | 2 |

The surviving mutant of `ks10_cra` sets all bits of the empty control RAM
at power on: each test loads all words before the first microcycle.
The surviving mutants of `ks10_core` change the terms of `RAMADR` 7 and
`SPEC/FLAGS` in scope bit 4 (DBM APR with PAGING OK). No test takes DBM
APR in these two ways with PAGING OK. Step R2 adds the page table, and
this scope bit goes away.

**Questions on the model.** Two results of the model in words where DP
depends on D are not certain ([`unknowns.md`](../../../docs/unknowns.md), "The
microcode-level model"). The ITS microcode has no such word. The core
gives the results of the model there.

## Step R1c

Step R1c puts the core of step R1 on the PYNQ-Z2 and checks it there
against the model. [`pl-core.md`](pl-core.md), "Step R1c", gives the
design of the system, the program `ks10-pl` and the procedure on the
board.

**The sequence.** `ks10-pl dry-run` runs both passes of all 415 cases in
sequence for each fill **[measured]** 2026-11-29: no case leaves the scope
of R1, and the model does not stop. Pass `step` takes 55 827
microcycles after the 642 microcycles of the power-up.

**Host results** **[measured]** 2026-11-30, the RTL of the board build:

- `make cosim`: `tb_ks10` with CYCLE_CLOCKS 1 to 4 and both fills, seeds
  1 to 3: each run has 416 runs equal at each microcycle, 322 899
  microcycles, 1049 of them of the long form; the same after a load of
  the control RAM through the port. The directed cases: 11 in each build,
  10 microcycles of the long form. Random microwords: 800 runs in each
  build and set, no difference (fill 0, seeds 1 to 800: 1 461 433
  microcycles, 79 435 of the long form). Each microcycle takes the
  clocks of decision 26. IORDI and WRHSB end with their scope bit and the
  same event of the model in each build. The testbench of the guest
  memory: 20 000 requests for each of the seeds 1 to 3, each answer at
  its time. Then the quick system runs: the selftest of `tb_ks10_sys`
  (2 seeds) and the sessions of `ks10-pl`, in each of the 6 builds.
- `make cosim-sys`: 30 sessions in the 6 builds (CYCLE_CLOCKS 2, 3 and
  4, both fills). The sessions with 0 and 5 wait clocks and after a load
  of the control RAM have 830 cases equal each (both passes of 415
  cases), none NOT RUN. The sessions of IORDI and WRHSB have 104 cases
  equal each, and the scope case ends as expected.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS. The proof has
  no bound on the length of a microcycle, and the PL reset can come in
  any clock.

**Mutants** **[measured]** 2026-11-30 (`tb/mutate.py` of `make mutate`,
mutation seed 1). A mutant of a system module runs the selftest of
`tb_ks10_sys` and a session `ks10-pl cases --quick`, in the builds with
`CYCLE_CLOCKS` 2 and the fill `a5a5a5a5a5`, and with 3 and the fill 0.
For `ks10_gmem`, the testbench of the memory alone
(`tb/ks10/tb_ks10_gmem.cpp`, seeds 1 to 3) runs first. The other modules
run the co-simulation of step R1b. "Lines" names the mutated lines
(`--match`).

| Module | Lines | Mutants | Killed | Surviving |
|---|---|---|---|---|
| `ks10_regs` | PL reset of the AXI handshakes, `strobe` | 17 of 17 | 16 | 1 (killed in the next row) |
| `ks10_regs` | `awready`, `start_pending` | 9 of 9 | 7 | 2 |
| `ks10_regs` | all | 20 of 225 | 16 | 4 |
| `ks10_gmem` | all | 24 of 24 | 19 | 5 |
| `ks10_sig` | all | 3 of 3 | 1 | 2 |
| `ks10_seq` | read, write and long form (decisions 26 and 27) | 20 | 14 | 6 |
| `ks10_core` | the register of the long form | 20 | 17 | 3 |
| `ks10_ramfile` | the read port of the PS | 3 of 3 | 3 | 0 |

`ks10_dbus` has no mutable operator in the lines of decision 26. The
surviving mutants have no effect that the design defines:

- Power-on values that the design loads before each use: `ra`, `wa` and
  `hold_clocks` of `ks10_regs` (a read of RUN_CLOCKS_HI before a read of
  RUN_CLOCKS_LO has no defined value); `a_q`, `we_q`, `wd_q` and `count`
  of `ks10_gmem`; the register of the long form of `ks10_core`; the
  registers of `ks10_seq` that the step loads.
- `start_pending` set to 1 by the PL reset or at the end of a run in
  `ks10_regs`. The PL reset and the end of a run clear RUNNING. Only
  `step` and the end of a run read `start_pending`, both with RUNNING 1,
  and an accepted start sets it.
- `v64` of `ks10_regs` without a 64-bit offset: the read register then
  takes the other multiplexer.
- `take` of `ks10_gmem` as `state == IDLE || mem_req`: the core holds the
  address until the answer, so the data register gets the same value.
- The power-on contents of the trace and its power-on pointer in
  `ks10_sig`: the PS reads the trace relative to the pointer, and only the
  last min(MICROCYCLES, 1024) entries are defined (`spec/regmap.toml`).
- `mem_we = last | wq` in `ks10_seq`: no word reads and writes.

The tests that kill the new behaviour: the selftest of `tb_ks10_sys`
checks the AXI handshakes during and after a PL reset, FRESH after the
first write of each of the 7 ports from a new power on, and the clocks of
a run against the rule of "The run control" in
[`pl-core.md`](pl-core.md), "Step R1c". From one power on, 640
microcycles in one run must take 639 clocks fewer than 640 steps. The
testbench of the memory checks the time of each answer, its data and
`nxm` and `range` against the description of `ks10_gmem`.

**Timing** **[measured]** 2026-11-30. Method: `make synth-ks10` with
`KS10_SYNTH_CLOCKS` 3, 2 and 4, Vivado 2025.2.1, `xc7z020clg400-1`,
routed. The builds with 3 clocks are of commit b1fb54c with no changes,
so `BUILD` (b1fb54c1) identifies them. The builds with 2 and 4 clocks
are of the RTL before commit a6484cb. The slacks are those of `timing.rpt`; the core path is the worst path
between two cells of the multicycle set STATE (`report_timing` on the
routed design); the paths into the register block, the signature and the
guest memory are in `paths_ps.rpt`.

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | Core path (slack) | Into the PS side (slack) |
|---|---|---|---|---|---|
| 3, 0 | +0.507 ns | +0.032 ns | Write beat to a RAM file write enable, 8.87 ns | 28.28 ns (+1.09 ns) | +1.16 ns |
| 3, a5a5a5a5a5 | +0.262 ns | +0.036 ns | Write beat to a RAM file write enable, 9.19 ns | 29.04 ns (+0.30 ns) | +1.67 ns |
| 4, 0 | +0.463 ns | +0.033 ns | Write beat to a RAM file write enable, 8.90 ns | 32.15 ns (+7.10 ns) | +1.68 ns |
| 4, a5a5a5a5a5 | +0.176 ns | +0.036 ns | Write beat to a RAM file write enable, 9.20 ns | 32.85 ns (+6.55 ns) | +1.34 ns |
| 2, 0 | −2.313 ns | +0.084 ns | Core path | 21.61 ns (−2.31 ns) | −0.62 ns |
| 2, a5a5a5a5a5 | −2.018 ns | +0.034 ns | Core path | 21.42 ns (−2.02 ns) | −0.38 ns |

- With 3 clocks, the core path runs from the control RAM through the RAM
  file address, the RAM file, the DBus, the D input, the 40-bit sum, SCAD
  and the SCAD 00 dispatch to the address of the control RAM: two sums.
- The register of the long form: 6.2 ns from the sequencer to its clock
  enable (one clock), and 25.0 ns from it to the control RAM address
  (3 clocks), in the build of commit a6484cb with 3 clocks and fill 0.
- With 2 clocks, the paths into the signature and the trace also miss
  one clock by up to 0.62 ns.
- `exceptions.rpt` has only the multicycle paths of decision 13 (STATE
  to STATE, to the counts and to the write data of the guest memory).
- Before the changes of decisions 22, 26 and 27, the same system missed
  timing with 2, 3 and 4 clocks: the PS read of the RAM file at the write
  address was timed as one clock from the control RAM (−8.8 to −13 ns).
- Resources (3 clocks, fill 0): 5574 LUTs (1636 of them distributed RAM),
  10.5 % of the part.

**On the board** **[measured]** 2026-11-30: the PYNQ-Z2, the bitstreams
of `make synth-ks10` with 3 clocks (fill 0 from b403f66 with no changes,
`BUILD` b403f668, setup slack +0.605 ns; fill a5a5a5a5a5 with the same
RTL, `BUILD` 528707fc), `ks10-pl` of `make cross`, the procedure of
[`pl-core.md`](pl-core.md), "Step R1c", without `--build`. Each session
gave exit status 0, and its standard output was equal to the text of
`make cosim-sys`:

| Session | Result on the board |
|---|---|
| fill 0, `cases` (after `info` and `rom`) | 830 equal, 0 differ, 0 not run: each microcycle of the step pass, and the signature and the state of the fast pass |
| fill 0, `cases --mem-wait 5` | 830 equal |
| fill 0, `cases --load-cram` | 830 equal |
| fill 0, `--quick --scope-case IORDI` | 104 equal, the scope case as expected |
| fill 0, `--quick --scope-case WRHSB` | 104 equal, the scope case as expected |
| fill a5a5a5a5a5, `cases` | 830 equal |

- In the fast pass, the 55 827 microcycles of the 415 cases took
  237 831 clocks: 4.26 clocks for each microcycle, with the idle clock,
  the long form and the memory answers.
- The first run, with the bitstream of b1fb54c, read 0 from each word of
  the control RAM (`ks10-pl rom`). The block RAM of the control RAM had
  no initial contents: Vivado kept the initializer 0 of the declaration
  and not the file of `$readmemh`, while Verilator took the file. Commit
  b403f66 removes the initializer, and `build.tcl` now stops a build
  whose control RAM has no 1 bit.

## Step R2a

Step R2a changes the model and the core together to the simplest
definitions of decision 28. Commit 5323ab9 changes the model, and commit
14153bf changes the core:

- No cache of the KS10 (decision 29). The RAM file takes a write only at
  the end of an AC write, and bit 3 of the writes of `ks10_ucycle` is
  always 0. CACHE EN still loads and gives no hit.
- DP before the clock is Y with D = 0 in each word (decision 30). The
  model loses the stops of DP on the DBus, of the undriven E603 lines and
  of the byte loop, and the test with D of all ones. The core loses
  `early_ok` and the gate of the byte insertion. The lines of E603 are
  0 at power on, and the comparison and the signature take all 5 bits.
- `RAMADR` 7 and `SPEC/FLAGS` take the number field for each DBM
  (decision 31). The long form keeps only its first case (decision 26).
- The values before the clock (decision 32): VMA takes USER and PCU
  before the flag load, TRAP CYCLE takes NICOND before the clock, and a
  `MULTI SHIFT` word with FE SIGN 0 holds the copy of the 1 ms flag,
  PAGE WRITE EN and the page table write. The core has one clock enable
  for all parts: not a page fail, and not `MULTI SHIFT` with FE SIGN 0.
- DIAG ADR reads 0 outside the cleared word of the model (decision 37).
  `load_cram` no longer sets the diagnostic address.
- The core does not count the ticks (decision 38). Version 3 of the
  register map removes `TICKS_LO` and `TICKS_HI`; the other offsets stay.
  Word 2 of the trace holds E603 bits 1 to 4 in bits 29 to 26.
  `ks10-pl` no longer prints the ticks, so the expected texts of
  `make cosim-sys` changed.
- `RAMADR` 1 is always AC + ACN (decision 40). `cram::warnings` is the
  check of decision 40, without the class of the E603 lines.
- The random words of `tb_ks10` lose their bias away from D sources, and
  the biases that only avoided the stops of the old model (ACALU, DIVIDE
  and MULTI PREC in word 0, DISP/MUL). The runs of odd seeds set TRAP EN
  and 1 MSEC EN, and give both sides a tick of the 1 ms timer before 1
  in 16 microcycles.

**The model** **[measured]** 2026-11-30, commit 5323ab9:

- `make check`: pass, 408 tests, no SKIPPED; SIMH 1935 and KLH10 2001
  cases with 0 differences. `make microcode`, `make diag`, `make
  its-boot` and `make csl` with the disk: pass.
- The ITS boot of the model has the same 137 370 648 instructions and
  903 022 444 microcycles as the parent commit. The instruction counts of
  `make diag-uop` (ITS, V117, V123, V130), of DSXLA under SMMAG
  (17 494 651) and of `tops10_tape` are equal to those of the parent
  commit. Only the count of the cache hits (13 882 333 in the ITS boot)
  is gone.
- `make mips MIPS_CPU=uop`, three runs: before, 0.97 MIPS (24.42 s,
  24.46 s, 24.54 s); after, 1.33 to 1.34 MIPS (17.72 s, 17.80 s,
  17.84 s). Each run has 23 715 098 instructions and 118 045 268 more as
  idle passes at once.
- `make cosim` failed as expected before the core changed: at
  microcycle 639 (upc 3563), writes model 2, core 13.
- `cram::warnings` gives no warning for ITS 262, V117, V123 and V130.

**The core** **[measured]** 2026-11-30, commit 14153bf:

- `make check`: pass, as for the model.
- `make cosim` (`CYCLE_CLOCKS` 1 to 4, both fills): pass. The
  single-instruction cases: 416 equal in each build and seed (1 to 3),
  with and without the load of the control RAM, 322 899 microcycles in
  each run, 1049 of them of the long form. The directed cases: 16 of 16
  in each build, 757 microcycles, 8 of the long form. IORDI and WRHSB
  end with their scope bit. `make cosim-sys-quick`: pass.
- Random microwords: 800 runs in each of the 8 builds and 2 sets (seeds
  1 to 800 with an empty control RAM, 801 to 1600 with the ITS
  microcode), 12 800 runs, none differs. 29 994 600 microcycles agree,
  7 279 820 of them (24.3 %) of the long form. In step R1c, the runs of
  seeds 1 to 800 with the fill 0 had 1 461 433 microcycles, 79 435 of
  the long form; now they have 2 176 261, 504 055 of the long form. The
  stops that decision 30 removed ended many runs early.
- `make cosim-sys`: pass, each session equal: 830 cases in the full
  sessions, 104 in the quick and scope sessions.
- `make formal MODULE=ks10_regs`: cover PASS, prove PASS.

The ends of the runs of seeds 1 to 800, `CYCLE_CLOCKS` 1, empty control
RAM:

| End of the run | Fill 0 | Fill `a5a5a5a5a5` |
|---|---|---|
| The limit of 5000 microcycles | 404 | 300 |
| Scope bit 0, paging | 3 | 32 |
| Scope bit 1, I/O | 4 | 83 |
| Scope bit 2, a nonexistent address | 58 | 3 |
| Scope bit 3, the doorbell | 125 | 7 |
| Scope bit 4, PF DISP with paging | 4 | 8 |
| The model has I/O or device events | 77 | 9 |
| The 1 ms clock of the device time | 21 | 22 |
| Stop: an I/O read that no controller answers | 53 | 4 |
| Stop: an I/O read of controller n other than the console and memory status registers | 1 | 0 |
| Stop: a WRU or vector cycle with no PI level in progress | 8 | 5 |
| Stop: a page table entry that nothing wrote | 23 | 250 |
| Stop: a page fail dispatch with an entry that nothing wrote | 4 | 12 |
| Stop: a virtual I/O cycle with PAGE EN | 1 | 40 |
| Stop: a page fail in a word with SPEC/NICOND | 14 | 25 |

In the same runs, TRAP CYCLE is 1 after 13 518 microcycles with the
fill 0 and after 1 363 023 with the fill `a5a5a5a5a5`. The 1 ms flag is
1 while its copy is 0 in 889 and 1356 microcycles
(`tb_ks10 --fuzz 1 --runs 800 --coverage`).

**The tests find the old forms** (commit 14153bf). The testbench of step
R2a with the core of step R1 fails each new directed case, with the fill
0. The first differences: the byte insertion with D OR A, the RAM file
(the model has ones in one half, the core 0); `RAMADR` 7 and
`SPEC/FLAGS` with DBM 6, `r[5]`; VMA USER and TRAP CYCLE, the flags;
the page write in `MULTI SHIFT`, the writes (model 0, core 4); the copy
of the 1 ms flag in `MULTI SHIFT`, the latches (model 2, core 6); the
long form, the clock of the load. Mutants of single rules on the new
core are each killed by their own directed case with both fills:
TRAP CYCLE after the clock, the copy of the 1 ms flag or PAGE WRITE EN
outside the clock enable, the page write without the clock enable, the
VMA flags after the clock, `SPEC/FLAGS` from MB with DBM 6, and a
changed `RAMADR` 7 address. `RAMADR` 1 = ACN is killed with the fill
`a5a5a5a5a5` and by the random words with both fills; with the fill 0,
AC is 0 in that case.

**Long form** **[measured]** 2026-11-30 (`tb_ks10 --long-words`, the
rule of decision 26 with one case):

| Control RAM | Words that are not 0 | Words of the long form |
|---|---|---|
| ITS, `rtl/gen/ks10_cram.mem` | 1980 | 92 |
| V117 | 2010 | 92 |
| V123 | 2023 | 92 |
| V130 | 2024 | 92 |

The counts are those of the rule with two cases: the second case
selected no word of these control RAMs.

**Mutants** **[measured]** 2026-11-30 (`make mutate`, `--match` on the
changed lines; for `ks10_ramfile` the whole module, because the changed
lines have no operator to mutate):

| Module | Mutants | Killed | Surviving |
|---|---|---|---|
| `ks10_alu` | 20 | 20 | 0 |
| `ks10_mem` | 18 | 18 | 0 |
| `ks10_apr` | 4 | 4 | 0 |
| `ks10_flags` | 2 | 2 | 0 |
| `ks10_dbus` | 9 | 9 | 0 |
| `ks10_cra` | 10 | 10 | 0 |
| `ks10_ramfile` | 2 | 2 | 0 |
| `ks10_core` | 20 | 18 | 2 |

The two survivors of `ks10_core` set the power-on value of the register
of the long form (`dp_q`, `scad_q`) to ones. The D input takes the
register only in a word of the long form, and the register loads in
that word before the read.

`ks10_sig` and `ks10_sys` have no row. Their changed lines (the E603
bits 1 to 4 in the trace entry and the signature, the port of E603)
have no operator to mutate: `tb/mutate.py` finds 0 candidates with
`--match e603` **[measured]** 2026-11-30. The E603 compare of the
lockstep of `ks10-pl` checks bits 0 to 4 (its unit test changes each
bit), and `make cosim-sys` compares the trace entries.

**Timing** **[measured]** 2026-11-30. Method: `make synth-ks10` with
`KS10_SYNTH_CLOCKS` 3, Vivado 2025.2.1, `xc7z020clg400-1`, routed, the
RTL of commit 14153bf. The builds ran before the commit, so `BUILD` is
5323ab9c and does not identify them.

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | LUTs (as memory) | Registers | Block RAM tiles |
|---|---|---|---|---|---|---|
| 3, 0 | +0.923 ns | +0.035 ns | `regs/wa_q` to a RAM file write enable, one clock | 5497 (1636) | 1398 | 28.5 |
| 3, a5a5a5a5a5 | +0.490 ns | +0.034 ns | `regs/ra` to `regs/rmux`, one clock | 5346 (1636) | 1399 | 28.5 |

- The bitstream of step R1c on the board (fill 0, `BUILD` b403f668)
  had a setup slack of +0.605 ns, and the record of step R1c gives 5574
  LUTs for 3 clocks and the fill 0. With the fill 0, step R2a gains
  0.32 ns and 77 LUTs.
- No path of the 20 worst is a multicycle path of the core. The timing
  exceptions are only those of decision 13.
- The builds with 2 clocks did not run in this step.
- A second run after the review fixes, with the same RTL and `BUILD`
  267c9f3f: setup slack +1.096 ns (fill 0) and +0.631 ns (fill
  `a5a5a5a5a5`), hold slack +0.036 ns and +0.034 ns, 5490 and 5338
  LUTs (1636 as memory), 1398 and 1399 registers, 28.5 block RAM tiles.
  The worst paths start at the same registers. The set of the sequencer
  counts has 129 cells in both builds, as before the removal of the
  filter term of the old tick counter from `fpga/ks10/build.tcl`.

**Workload and Part A again** **[measured]** 2026-11-30. On the model
without the cache of the KS10, the ITS boot has 1.43 and 1.39 main
memory reads for each active instruction (to `IN OPERATION`, and to the
listing of `SYS;`), the values that "Workload" of
[`pl-core.md`](pl-core.md) estimated. 83 % of the reads complete in the
microcycle after the start. `make mem-trace` gives 26 891 139 reads, and
0.56 % misses for the PL cache of decision 11, about the same number of
misses as with the cache of the KS10 ([`mem-path-experiment.md`](../../../docs/mem-path-experiment.md),
A1). The estimate of "Speed" stays.

**The fixes after the review** **[measured]** 2026-11-30, on the head
of the step:

- The class "DP depends on D" of `cram::warnings` takes SCADB only for
  SCAD 1 to 5. SCAD 0 (A*2), 6 (A-1) and 7 (A) do not read SCADB
  (`Machine::scad`). Before the fix, a word with SCAD 7, SCADA # and
  SCADB SHIFT gave a false warning; the extended unit test failed on
  it. The check still gives no warning for ITS 262, V117, V123 and V130.
- A new unit test of the model has a word in which DP depends on D,
  the DBus takes SCAD of DP (DBM 1), and SC and FE load. It fails on
  the model of step R1, which stops with "SCAD needs DP, which depends
  on the DBus". A mutant that loads SC from SCAD of Y with D = 0 fails
  it too.
- The unit test of the signature now sets E603 bits 2 and 4. It fails
  if the width of the field in the signature goes back to 1 bit.
- The commit of the core did not run `make microcode`, `make diag`,
  `make its-boot` or `make csl`. On the head of the step, `make -j
  verify` with the disk passes: 408 Rust tests in `make check`, 0
  failed, no SKIPPED;
  SIMH 1935 and KLH10 2001 cases with 0 differences; the ITS boot and
  its replays; `IN OPERATION` after 11 022 654 instructions on the
  model; DSXLA under SMMAG with 17 494 651 instructions. `make csl` with
  the disk passes, with no SKIPPED. `make cosim` passes again: the
  directed cases 16 of 16 in each of the 8 builds, the random words
  with 0 differences, and `make cosim-sys-quick`.

Not done in this step: a run on the board, the builds with 2 clocks.

## Step R2b

Step R2b builds the time base of decision 36 ([`time.md`](../../../docs/time.md)) in
the model, the emulator and the core. Three commits, and fixes after
a review:

- f6aeeef, the model and `ks10-machine`. `ks10_machine::time` is the
  one implementation of `time_ns` and the MSEC counter with their
  remainders. Each microcycle of the model is one event of `ucycle_ns`
  (default 40 ns). The carry of the MSEC counter sets E1 at the end of
  the microcycle, after the copy and `CLR 1 MSEC`. DBM input 2 reads
  the counter. The model loses its rate and its register of the last
  tick. The idle passes and the loops at once stop before the
  microcycle of a tick or of a device event. The device delays are in
  nanoseconds. `ks10-core-soft` counts 1000 ns for each instruction and
  keeps its rate and its ticks. The C interface gets
  `ks10_uop_set_ucycle_ns`, `ks10_uop_set_time` and the counters and the
  tick in `ks10_ucycle`, and loses `ks10_uop_millisecond`. The
  checkpoint has the time base (format 3).
- 9b98f04, `neoks10`, `ks10-csl` and the checkpoints of the model.
  `run --ucycle-ns` and `[machine] ucycle_ns` set the model, and each
  processor refuses the setting of the other. A record of the model has
  the input `ucycle_ns`; a replay refuses a record without it. The
  checkpoint of the model has its page table and the copy of the 1 ms
  flag ([`checkpoint.md`](../../../docs/checkpoint.md), decision 4). `ks10-csl`
  counts the stopped time of the typist at 1000 ns for each
  instruction.
- bad95ba, the core. `ks10_time.sv` has the counters, outside the set
  STATE of decision 13. `ks10_apr` sets E1 at the tick outside the
  DPE/M clock enable, and DBM input 2 reads a copy of the counter that
  loads at the end of each microcycle. `ks10_sys` runs the core in
  device time at 40 ns from its parameters, until the registers of step
  R2f. `tb_ks10` compares the counters and the tick after each
  microcycle, and gives each random run a random `ucycle_ns` and random
  counters. It has new directed cases and the check `--wall`.
- 4712859, fixes of the model and of the load of `ks10-core-soft`. A
  loop that reads DBM input 2 goes at once only up to the next change
  of the bits that it reads ([`microcode-model.md`](../../../docs/microcode-model.md),
  "Loops at once"). `ks10-core-soft` takes a tick that is due in a
  checkpoint of the model before its next instruction, also below
  `per_ms` instructions.

**The model and the emulator** **[measured]** 2026-11-30, commit
f6aeeef:

- `make gen`: no change. `make check`: pass, no SKIPPED. `make -j
  verify` with the disk: `make microcode`, `make diag` and `make
  its-boot` with `make its-checkpoint` pass; its job of `make check`
  failed on the format only, and passed after the format.
- The 24 instruction counts of `make diag-soft` are those before the
  step. The CTY output of the ITS boot on `ks10-core-soft` and of its
  replay are the same bytes as before the step. So the runs of
  `ks10-core-soft` do not change.
- `make cosim` failed, as expected before the core changed: with the
  fill `a5a5a5a5a5`, at microcycle 643 (upc 0005), latches model
  1705000054, core 1705000050 (the copy of the 1 ms flag).
- DSKDA with all switches 0 at 250 ns passes (`END PASS 1.` after
  124 576 503 instructions). The model before the step fails it with
  "INTERRUPT DID NOT OCCUR DURING BLT". [`time.md`](../../../docs/time.md), "DSKDA",
  gives the limit of `ucycle_ns` and the copy of the model that holds
  the tick until the `NICOND` word.
- DSKEC at 40 ns reaches `PFTICK` in 3, 3 and 2 microcycles on V117,
  V123 and V130 (`dskec_takes_the_tick_in_a_page_fail`).

**Neoks10 and the checkpoints** **[measured]** 2026-12-01, commit
9b98f04:

- `make gen` writes `state.rs` and `state.md` from the new
  `spec/state.toml`. `make check`: pass, no SKIPPED, SIMH and KLH10
  with 0 differences. `make -j verify` with the disk: pass. `make csl`
  with the disk: pass, 50 tests, no SKIPPED.
- `tests/resume.rs`: the 11 forks give the same run, with the time base
  and the memory writes compared after each instruction. A copy of the
  model that ignores the part of the model in the state fails all 11
  forks. A copy that takes the page table but not the copy of the
  1 ms flag fails the fork with a tick due after 3 300 793 instructions
  ([`microcode-model.md`](../../../docs/microcode-model.md), "Start at an instruction
  boundary").
- `make its-checkpoint`: `soft-soft` and `uop-uop` give the CTY output,
  the state hash and the disk of the first run; `soft-uop` and
  `uop-soft` list `SYS;` ([`emulator.md`](../../../docs/emulator.md), "Checkpoints").
- A record of the model without `ucycle_ns` is refused. The test of
  this fails on a copy without the check.
- The 24 counts of `make diag-soft`, and the CTY output of the soft ITS
  boot and of its replay, are again those before the step.

**The core** **[measured]** 2026-12-01, commit bad95ba:

- `make gen`: no change. `make check`: pass, no SKIPPED, 435 Rust
  tests, SIMH 1935 and KLH10 2001 cases with 0 differences.
- `make cosim` (`CYCLE_CLOCKS` 1 to 4, both fills): pass. The
  single-instruction cases: 416 equal in each build and seed (1 to 3),
  with and without the load of the control RAM, 322 899 microcycles in
  each run, 415 of them with a tick: in all 48 runs 15 499 152
  microcycles and 19 920 ticks. IORDI and WRHSB end with their scope
  bit. The directed cases: 22 of 22 in each build, 1057 microcycles, 56
  with a tick. `make cosim-sys-quick`: pass. The selftest of
  `tb_ks10_sys`: 298 checks in each build.
- `tb_ks10 --wall`, 10 runs in each build: 0 failures. The builds
  compared 37 440 936 clocks with 7 743 424 carries, and E1 was set in
  99 246 microcycles. With 3 clocks and the fill 0: 4 695 117 clocks,
  971 031 carries, 13 013 microcycles.
- Random microwords: 800 runs in each of the 8 builds and 2 sets (seeds
  1 to 800 with an empty control RAM, 801 to 1600 with the ITS
  microcode), 12 800 runs, half with TRAP EN and 1 MSEC EN, none
  differs. 30 954 976 microcycles agree, 7 643 168 of them with a tick.
- `make cosim-sys`: pass, 30 sessions, each equal, none NOT RUN.
- `make formal`: not run; `ks10_regs` did not change.

**The fixes after the review** **[measured]** 2026-12-01, commit
9fa16e2 (the tree of 4712859 with changes of the documents only):

- `make gen`: no change. `make -j verify` with the disk: pass, no
  SKIPPED, 462 tests pass and 2 are ignored. The counts of `make diag`
  (both processors and the DEC microcodes), of the ITS boot of the
  model (`FREE BLOCKS` after 520 597 343 instructions), of DSKDA,
  DSXLA and TOPS-10 are those above. The 11 forks of
  `tests/resume.rs` give the same run. `make its-checkpoint`:
  `soft-soft` and `uop-uop` give the CTY output, the state hash and the
  disk of the first run.
- `make csl` with the disk: pass, 50 tests, no SKIPPED.
- `make cosim`: pass, with the totals above. `make cosim-sys`: pass, 30
  sessions, each equal, none NOT RUN.
- `make formal MODULE=ks10_regs`: cover and prove pass.

The ends of the random runs, all 16 builds of `make cosim` together:

| End of the run | Runs |
|---|---|
| The limit of 5000 microcycles | 5988 |
| Stop: a page table entry that nothing wrote | 2164 |
| Scope bit 3, the doorbell | 1028 |
| Scope bit 1, I/O | 764 |
| The model has I/O or device events | 736 |
| Scope bit 2, a nonexistent address | 540 |
| Stop: a virtual I/O cycle with PAGE EN | 368 |
| Stop: an I/O read that no controller answers | 364 |
| Scope bit 0, paging | 272 |
| Stop: a page fail in a word with SPEC/NICOND | 272 |
| Stop: a WRU or vector cycle with no PI level in progress | 108 |
| Scope bit 4, PF DISP with paging | 100 |
| Stop: a page fail dispatch with an entry that nothing wrote | 88 |
| Stop: an I/O read of controller n other than the console and memory status registers | 8 |

No run ends at the 1 ms clock of the device time, the end of step R2a.
In the runs of seeds 1 to 800 with the seed file, `CYCLE_CLOCKS` 3 and
the fill 0, 588 512 microcycles have a tick: 27 488 in a `SPEC/CLRCLK`
word, 57 638 in a word with a page fail, and 18 254 in a `MULTI SHIFT`
word with FE SIGN 0 (`tb_ks10 --coverage`). With 1 clock and the fill
`a5a5a5a5a5`: 386 025, 15 674, 89 124 and 9291.

**The tests find the old forms** **[measured]** 2026-12-01 (commit
bad95ba, `tb_ks10 --directed`, 3 clocks, the fill 0). The old core cannot run in the new testbench: it
has no ports of the time base. A copy of the new core stands for it:
it has no tick from the time base, and its DBM input 2 reads 0. That is
the behaviour of the old core in these cases, which have no `NICOND`
word.

| Directed case | Old core | Other copies that fail it |
|---|---|---|
| A tick in a `SPEC/CLRCLK` word stays pending | Fails | `CLR 1 MSEC` after the tick; the tick before the copy |
| A tick in a word with a page fail | Fails | The tick held by the DPE/M clock enable; the tick before the copy |
| A tick in a `MULTI SHIFT` word with FE SIGN 0 | Fails | The tick held by the DPE/M clock enable |
| DBM input 2 across a tick (250 ns, from 07740) | Fails | DBM after the event; `>` in place of `>=` on the MSEC remainder; a write of the PS that does not load the copy of DBM; `CLR 1 MSEC` after the tick; the tick before the copy |
| `ucycle_ns` 999 024 ns | Fails | `CLR 1 MSEC` after the tick; the tick before the copy |
| `ucycle_ns` 10/3 ns, both remainders at their carries, `TIME` 7 ns before its wrap | Fails | `>` in place of `>=` on either remainder; `CLR 1 MSEC` after the tick; the tick before the copy |
| `MULTI SHIFT` with FE SIGN 0 holds the copy (the case of step R2a) | Fails | The tick before the copy |

**Mutants** **[measured]** 2026-12-01:

- `make mutate MODULE=ks10_time`: 29 mutants, 26 killed (18 by the
  cases, 8 only by the directed cases, `--wall` or the random words),
  3 survive. Two survivors set a bit above the width of a difference
  that is cut to 16 or 30 bits. The third sets the power-on value of
  the pending tick; outside wall clock the first clock clears it, and
  no microcycle comes before that clock.
- `ks10_apr` and `ks10_core`: `tb/mutate.py` has no operator for the
  new lines. The copies of the table above, and a copy without the load
  of the copy of DBM at a write of the PS, are each killed by
  `--directed`. A copy without the command `TICK` of the PS is killed by
  a session of `ks10-pl` (`tb_ks10_sys`, 2 clocks, fill `a5a5a5a5a5`,
  case MOVE, the latches differ).
- `ks10_sys`: `make mutate` with `--match` on the new lines: 1 of 1
  killed. Copies with B + 1, with `TICK_MODE` off and with `TICK_MODE`
  wall clock survived the sessions of `ks10-pl`. The selftest of
  `tb_ks10_sys` now kills them: two runs of 60 000 microcycles with DBM
  input 2, compared with the arithmetic of 40 ns across a carry.

**Timing** **[measured]** 2026-12-01. Method: `make synth-ks10` with
`KS10_SYNTH_CLOCKS` 3, Vivado 2025.2.1, `xc7z020clg400-1`, routed. The
builds ran before the commit, so `BUILD` is 9b98f04a and does not
identify them. The files of `rtl/ks10/` and `fpga/ks10/` did not change
after the builds started, so the builds are of the RTL of commit
bad95ba.

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | LUTs (as memory) | Registers | Block RAM tiles |
|---|---|---|---|---|---|---|
| 3, 0 | +0.513 ns | +0.033 ns | `i_time/msec_rem_reg[0]` to `i_apr/one_ms_reg`, one clock, 9.302 ns, 19 levels (13 CARRY4) | 5749 (1636) | 1625 | 28.5 |
| 3, a5a5a5a5a5 | +0.383 ns | +0.036 ns | `regs/wa_q` to `regs/rmux`; the worst path of the time base is `inc_b` to `one_ms`, +0.699 ns | 5599 (1636) | 1626 | 28.5 |

- Step R2a (the second run): +1.096 ns and +0.631 ns, 5490 and 5338
  LUTs, 1398 and 1399 registers. With the fill 0, the time base costs
  0.58 ns of slack, 259 LUTs and 227 registers.
- `ks10_time` has 265 LUTs and 123 flip-flops. Most of the other new
  registers are the increments in `ks10_sys`.
- `DONT_TOUCH` keeps the increments, `TICK_MODE` and `TIME`. Without
  it, Vivado makes the adders constant, removes the path of the wall
  clock, and removes `TIME`, which nothing reads yet. With it, the
  build is near the design of step R2f.
- `paths_ps.rpt`: +1.756 ns and +1.754 ns. The new report
  `paths_time.rpt` has the paths from the time base and the increments;
  the path of `TIME` is `inc_r` to `ns_q`, +1.880 ns.
- `exceptions.rpt` has only the sets of decision 13, and the set STATE
  excludes `sys/core/i_time/*`. No path of the 20 worst is a multicycle
  path. So all adders of the time base meet 100 MHz in one clock.
- A form of the MSEC sum with a carry select gave the same slacks and
  LUTs. The commit keeps the simple form.
- `fpga/ks10/build.tcl` reads the set STATE again before
  `paths_ps.rpt`. The first build stopped in `report_timing`, because
  the list of cells was old after `phys_opt`.

**Speed** (`make mips`, three runs each, x86-64 host):

| Processor, tree | Instructions | Idle passes at once | Rate |
|---|---|---|---|
| `ks10-core-soft`, before the step (2026-11-30) | 23 384 751 | 118 375 613 | 24.85 to 25.20 MIPS |
| `ks10-core-soft`, 9b98f04 (2026-12-01) | 23 384 751 | 118 375 613 | 25.90 to 26.42 MIPS |
| The model, before the step (2026-11-30) | 23 715 098 | 118 045 268 | 1.31 to 1.32 MIPS (17.96 to 18.14 s) |
| The model, f6aeeef (2026-11-30) | 23 975 785 | 502 143 016 | 1.16 MIPS (20.61 to 20.67 s) |
| The model, 9b98f04 (2026-12-01) | 23 975 785 | 502 143 016 | 1.21 to 1.22 MIPS (19.71 to 19.75 s) |

**[measured]** on the dates of the table. The counts of
`ks10-core-soft` do not change; its rates differ by about 4 % between
the two days with the same counts. On the model, a microcycle costs
about 4 % more: 75 ns against 72 ns, over 12 million instructions of
the boot with the same microcycles **[measured]** 2026-11-30 (a program
outside the repository). The passes at once of the idle loop also stop
twice as often ([`microcode-model.md`](../../../docs/microcode-model.md), "Loops at
once"). The cause of the gain from f6aeeef to 9b98f04 is not examined.

**Counts that changed** **[measured]**, at 40 ns for each microcycle.
At that time, an instruction of the model is about 246 ns of device
time, against 1000 ns before the step. ITS and the diagnostics wait for
times, so they run more instructions, most of them in wait loops:

| Run | Before the step | Step R2b |
|---|---|---|
| ITS boot of the model to `FREE BLOCKS` (`its_boot`) | 137 370 648 instructions, 903 022 444 microcycles | 520 597 343 instructions, 3 203 042 453 microcycles (2026-11-30) |
| `IN OPERATION` in that boot | 11 022 654 | 15 886 585 (2026-11-30) |
| `make mips MIPS_CPU=uop` | 23 715 098 | 23 975 785 (2026-11-30) |
| DSKDA with `INHBLT` | 121 372 078 | 122 497 972 (2026-11-30) |
| DSXLA under `SMMAG` to DSKEB | 17 494 651 | 21 251 827 (2026-11-30) |
| TOPS-10 7.04 to `Why reload:` | 687 836 | 982 175 (2026-11-30) |
| `make csl`: `IN OPERATION` through the 8080 program | 101 910 387 states, 12 000 354 instructions | 118 762 261 states, 16 492 419 instructions (2026-12-01) |
| ITS boot of `neoks10 --cpu uop` and its replay | 137 370 648 | 520 597 475 (2026-11-30) |

- The DEC diagnostics: [`verification.md`](../../../docs/verification.md), "DEC
  diagnostics on the model" and "DEC diagnostics on the DEC microcode".
  All programs still pass. The CTY output delay of 1 ms is now about
  5300 instructions of the model, against 1000 **[measured]**
  2026-12-01 (DSKAI, [`verification.md`](../../../docs/verification.md), "DEC
  diagnostics on the model"). The programs wait for each character, so
  this is a probable cause of the larger counts **[estimate]**.
- The ITS boot of the model prints "Fair share = 90%", against 77 %
  before the step and on `ks10-core-soft`.
- The limits of the ITS boot tests are 10^9 instructions, and the forks
  of `tests/resume.rs` are at the new counts. `tests/mips/mips.script`
  waits for `DELRNM` with `--steps 1000000000`.

Not done in this step: the registers of the time base in the register
map (step R2f), a run on the board, the builds with 2 clocks.

## Step R2c

Step R2c builds the page table of decision 33, the nonexistent memory at
`MEM_WORDS` and the master reset of decision 37 in the model and in the
core. Two commits:

- 755ecd3, the model. An entry of the page table has 14 bits (VALID,
  WRITEABLE, USER, the page), with no CACHEABLE bit and no mark for an
  entry that nothing wrote. Each entry is invalid at power on for each
  fill, so the two stops for an entry that nothing wrote go away. DISP
  03, 23, 43 and 63 take EU1, FE2, FL2 and FS2 as 0, and their stop goes
  away. VMA JUST LOADED already did not delay a page fail.
  `Machine::ctrl_master_reset` does the clears of `CTRL.MASTER_RESET`,
  now with PAGE WRITE EN, and `console_reset` uses it.
  `Machine::set_memory_words` sets the size of main memory. The C
  interface gets `ks10_uop_ctrl_master_reset` and
  `ks10_uop_set_memory_words`. `uop_page_table` of `spec/state.toml` has
  14 bits ([`checkpoint.md`](../../../docs/checkpoint.md), decision 4).
- 0272297, the core, the system and the checks. `ks10_mem` has the page
  table in distributed RAM with a port for the PS, the page fail, PF DISP
  and NXM at `MEM_WORDS`. `ks10_seq` loads the page fail and NXM at the
  step (decision 27), and DISP group 10 input 3 gives 0. CTRL.MASTER_RESET
  clears the list of decision 37. Version 4 of the register map has
  `PAGE_TABLE`, `CTRL.MASTER_RESET`, `MEM_WORDS` of 64 Ki words and a
  `GUEST` memory of 64 Ki words. The scope bits of paging, of a
  nonexistent address, of PF DISP with paging and of a word above
  `MEM_WORDS` go away, and so does `STATUS.NXM`; `STATUS.SCOPE` keeps an
  I/O cycle (bit 0) and the doorbell (bit 1). The C interface gets
  `ks10_uop_page_table` and `ks10_uop_set_page_table`. `tb_ks10` gets the
  compare of the page table, random entries, the program cases and
  `--diag` (`make cosim-diag`). `ks10-pl` runs the program cases after
  master resets, and WRHSB is no longer a scope case.

**The model** **[measured]** 2026-12-01, commit 755ecd3:

- `make gen` writes `state.rs`, `state.md`, `capi.rs` and
  `ks10_capi.h`. `make check`: pass, no SKIPPED. `make -j verify` with
  the disk: pass, no SKIPPED. `make csl` with the disk: pass, no
  SKIPPED.
- These new tests fail on the parent commit and pass on 755ecd3:
  `an_entry_that_nothing_wrote_page_fails` (both fills: a page fail at
  7777, code 12), `the_page_fail_dispatch_inputs_are_0`,
  `the_master_reset_clears_page_write_en` and
  `a_page_table_value_has_14_bits` (`tests/resume.rs`). The tests of new
  functions (`nxm_at_the_size_of_main_memory`,
  `ctrl_master_reset_clears_its_list`,
  `a_page_write_with_vma_sweep_writes_both_halves`) fail with a mutant
  of their code.
- Each count of `make diag-uop` is that of the parent commit, line for
  line: ITS, V117, V123 and V130, with DSKAA to DSKAH, DSKEC, DSKDA and
  DSMMB. No program is PENDING. The ITS boot of the model is also the
  same: 520 597 343 instructions and 3 203 042 453 microcycles to `FREE
  BLOCKS`, `IN OPERATION` after 15 886 585. Before the step, these runs
  never stopped for an entry that nothing wrote, so they read only
  written entries, and the power-on value cannot change them. After
  decision 29, nothing reads CACHEABLE, and no word of the four control
  RAMs has DISP 03, 23, 43 or 63 (decision 33).
- `make cosim` with the core of step R1: pass. That core ends a run at
  its scope (paging, a nonexistent address) before the new behaviour of
  the model can show.

**Speed** (`make mips MIPS_CPU=uop`, three runs each, x86-64 host,
2026-12-01):

| Tree | Instructions | Idle passes at once | Rate |
|---|---|---|---|
| Before the step (2cccd05) | 23 975 785 | 502 143 016 | 1.20 to 1.22 MIPS (19.58 to 20.02 s) |
| 755ecd3 | 23 975 785 | 502 143 016 | 1.21 to 1.22 MIPS (19.64 to 19.81 s) |

The two ranges overlap, so the change has no measurable effect on the
speed of the model.

**The core** **[measured]** 2026-12-01, commit 0272297:

- `make gen` writes the files of the register map version 4 and of the
  C interface. `make check`: pass, no SKIPPED. `make -j verify` with the
  disk: pass, no SKIPPED, with the counts of the model above.
- `make cosim` (`CYCLE_CLOCKS` 1 to 4, both fills): pass. The cases:
  418 equal in each build and seed (1 to 3), with and without the load
  of the control RAM: the 416 single-instruction cases and the 2 program
  cases. Each run compares 325 487 microcycles with the fill 0 and
  325 551 with the fill `a5a5a5a5a5`; 1074 and 1080 of them have the
  long form, and 415 a tick. The directed cases: 28 of 28 in each build,
  1400 microcycles. IORDI ends with scope bit 0 in each build.
  `tb_ks10_gmem` with 64 Ki words: 3 seeds of 20 000 requests, pass.
  The selftest of `tb_ks10_sys`: 307 checks in each build. `make
  cosim-sys-quick`: pass.
- Random microwords: 800 runs in each of the 8 builds and 2 sets, 12 800
  runs, none differs. 44 888 164 microcycles agree, 10 936 680 of them
  of the long form and 10 745 092 with a tick. In each build, seeds 1
  to 800 with an empty control RAM compare 2 859 413 microcycles with
  the fill 0 and 2 819 101 with the fill `a5a5a5a5a5`; seeds 801 to
  1600 with the ITS microcode compare 2 861 367 and 2 682 160. In step
  R2b the 16 builds compared 30 954 976 microcycles: the stops for an
  entry that nothing wrote and the scope of paging ended many runs
  early.
- `make cosim-sys`: pass, 24 sessions, each equal, none NOT RUN: 836
  cases in each full session (both passes over all cases and the
  programs), 110 in each session of IORDI.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS. The cover
  reaches the master reset and a write of the page table. A new
  property: `STATUS.SCOPE` is 0 from a start to the first step.

The ends of the random runs, all 16 builds of `make cosim` together:

| End of the run | Runs |
|---|---|
| The limit of 5000 microcycles | 8868 |
| Scope bit 1, the doorbell | 924 |
| Scope bit 0, I/O | 880 |
| The model has I/O or device events | 624 |
| Stop: a page fail in a word with SPEC/NICOND | 596 |
| Stop: a virtual I/O cycle with PAGE EN | 552 |
| Stop: an I/O read that no controller answers | 264 |
| Stop: a WRU or vector cycle with no PI level in progress | 88 |
| Stop: an I/O read of controller n other than the console and memory status registers | 4 |

In step R2b, 5988 runs reached the limit. The ends of paging, of a
nonexistent address and of an entry that nothing wrote are gone.

**Paging in the random runs** **[measured]** 2026-12-01 (`tb_ks10
--fuzz 1 --runs 800 --limit 5000 --seeds tests/ks10-fuzz-seeds.txt
--coverage x`, 3 clocks, the fill 0, empty control RAM), in
microcycles:

| Event | Microcycles |
|---|---|
| A page write | 47 958 |
| A page write without VMA SWEEP, the left half | 17 457 |
| A page write without VMA SWEEP, the right half | 6 533 |
| A page write with VMA SWEEP and VMA 18 0 (both halves) | 17 883 |
| A page write with VMA SWEEP and VMA 18 1 (the right half) | 6 085 |
| A page fail with paging, code 12 (not valid) | 10 758 |
| A page fail with paging, code 13 (USER differs) | 1 600 |
| A page fail with paging, code 10 (write test) | 760 |
| A page fail of NXM | 2 319 |
| A page fail of INT OR ERR | 356 865 |
| DBM 0 (PF DISP) with PAGING OK | 127 |
| DISP 03, 23, 43 or 63 | 104 462 |

**DEC diagnostics in co-simulation** **[measured]** 2026-12-01 (`make
cosim-diag`: `tb_ks10 --diag`, 3 clocks, the fill 0, about 27 s). Each
program starts with its PC set and CONTINUE and RUN, not with ST, so
its instruction count differs a little from `tests/diag.rs`:

| Program | Result | Instructions | Microcycles compared |
|---|---|---|---|
| DSKAA | Pass, PASCNT 100 | 109 129 | 628 575 |
| DSKAB | Pass, PASCNT 100 | 121 481 | 694 303 |
| DSKAC | Pass, PASCNT 100 | 81 289 | 457 855 |
| DSKAD | Pass, PASCNT 100 | 96 905 | 526 751 |
| DSKAE | Pass, PASCNT 100 | 65 801 | 376 543 |
| DSKAF | Pass, PASCNT 100 | 85 449 | 492 383 |
| DSKAG | Pass, PASCNT 100 | 34 761 | 251 839 |
| DSKAH | NOT RUN at its first I/O cycle (upc 3553, microcycle 101 116) | 15 824 | 101 115 |

DSKAH needs the I/O cycles of step R2d. With the fill `a5a5a5a5a5`,
these programs halt early on the model too, because they read memory
that they do not load as 0; so the target uses the fill 0 only.

**The tests find the old forms** **[measured]** 2026-12-01
(`tb_ks10 --directed`, 3 clocks, both fills). The core of step R2b
cannot run in the new testbench: it has no `PAGE_TABLE` port and no
master reset. Changed copies of the new core stand for the old forms.
Each new directed case fails on at least one copy:

| Directed case | Copy of the core | First difference |
|---|---|---|
| An entry that nothing wrote page-fails, in the word after the VMA load | The fill in the page table at power on | Page table entry 0 at the power-on compare (fill `a5a5a5a5a5` only) |
| The same | VALID ignored | upc: model 7777, core 10 |
| A page write with VMA SWEEP writes both halves | No sweep in the write enable | Page table entry 401: model 34005, core 0 |
| The same | No paged address | upc: model 14, core 7777 |
| Entries from the port of the PS: a paged read and a write test | The write of the port lost | Page table entry 1: model 34003, core 0 |
| The same | The write test ignored | upc: model 7777, core 15 |
| NXM at `MEM_WORDS`, and the word below it | `>` in place of `>=` | The core asks for the word 200000 |
| The same | PF DISP without NXM ERR | The RAM file (an AC) |
| The master reset clears PAGE WRITE EN with a page write pending | The reset keeps PAGE WRITE EN | Writes: model 0, core 4 |
| The same | The reset keeps HALT LOOP | `CSL`: model 110, core 310 |
| DISP 63 gives the page fail inputs 0 | An input that is not 0 | upc: model 100, core 101 |

The case "DBM APR with paging" ended at scope bit 4 in step R2b. It now
runs to its limit.

**Mutants** **[measured]** 2026-12-01 (`make mutate`, `--match` on the
new lines):

| Module | Mutants | Killed | Surviving |
|---|---|---|---|
| `ks10_mem` | 30 | 30 (27 by the cases, 3 only by the directed cases or the random words) | 0 |
| `ks10_apr` | 8 | 8 (3 by the cases, 5 only by the directed cases or the random words) | 0 |
| `ks10_seq` | 2 | 2 (by the directed case of the master reset) | 0 |
| `ks10_regs` | 20 | 17 by `tb_ks10_sys`, 2 more by the formal proof | 1 |
| `ks10_gmem` | 9 | 5 | 4 |

- `ks10_seq`: the 2 mutants survived until `tb_ks10` checked the settle
  time after the master reset: `settled` must come after
  `CYCLE_CLOCKS` − 1 clocks.
- `ks10_cra`: no line with `master_reset` has an operator to mutate.
  The directed case of the master reset and the routed design check
  the reset of the microcode address (below).
- `ks10_regs`: the formal proof fails with each of the 2 mutants (a
  start that sets `scope_st` to ones, and `running || ce_q` at the load
  of `scope_st`) at the new property. The survivor sets the power-on
  value of the read register of `PAGE_TABLE`, which loads in each clock.
- `ks10_gmem`: the 4 survivors set the power-on values of the address,
  the counter, the write enable and the write data of port A. A request
  loads each of them before its use.

**Timing** **[measured]** 2026-12-01. Method: `make synth-ks10` with
`KS10_SYNTH_CLOCKS` 3, Vivado 2025.2.1, `xc7z020clg400-1`, routed. The
builds ran before the commit, so `BUILD` is 755ecd3c and does not
identify them. The files of `rtl/ks10/` and `fpga/ks10/` did not change
after the builds started, so the builds are of the RTL of commit
0272297.

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | LUTs (as memory) | Registers | Block RAM tiles |
|---|---|---|---|---|---|---|
| 3, 0 | +0.735 ns | +0.057 ns | `i_cra/cram_reg_0` to `i_seq/wq_reg`, one clock, 8.899 ns, 4 levels | 6170 (1956) | 1676 | 82.5 |
| 3, a5a5a5a5a5 | +0.419 ns | +0.034 ns | `regs/ra` to `regs/rmux`, one clock | 6093 (1956) | 1677 | 82.5 |

- Step R2b: +0.513 ns and +0.383 ns, 5749 and 5599 LUTs (1636 as
  memory), 1625 and 1626 registers, 28.5 block RAM tiles.
- The page table is 80 RAM64M cells: 320 LUTs as memory in `ks10_mem`.
  The guest memory of 64 Ki words takes 72 RAMB36 (`utilization_hier.rpt`).
  The guest memory of 16 Ki words took 18 RAMB36 before step R2c: the
  report of a routed build of 2026-11-30 gives 18 for `ks10_gmem`. This
  agrees with the 28.5 tiles of step R2b less the 10.5 tiles of the core
  and `ks10_sig`.
- With the fill 0, the paths into the registers of the step have one
  clock: `nxm` +1.234 ns and `page_fail` +1.809 ns from the control
  RAM, and +2.874 ns from the page table into `i_seq` (+2.578 ns with
  the fill `a5a5a5a5a5`).
- Each of the 12 flip-flops of the microcode address is an FDRE with
  the master reset at R and the next address at D (a Tcl query of the
  routed design, both fills): the master reset adds no multiplexer to
  the address path (decision 37). The path from
  the register block to R has +3.190 ns (+2.516 ns with the fill
  `a5a5a5a5a5`).
- `paths_ps.rpt`: +1.500 ns and +1.756 ns.
- `exceptions.rpt` has only the sets of decision 13 (STATE 2546 and
  2547 cells). The registers `page_fail` and `nxm` are outside STATE,
  so each path into them has one clock.

**The fixes after the review** **[measured]** 2026-12-01, commit
a108be5. Two model tests did not test all of their item:

- `wrubr_invalidates_the_page_table` passed with no page write at all,
  because every entry is invalid at power on. It now sets all 512
  entries valid before WRUBR, and it fails with that mutant.
- `ctrl_master_reset_clears_its_list` passed without the clear of RUN,
  CONTINUE and EXECUTE, of 1 MSEC EN and CACHE EN, of HALT LOOP or of
  the microcode address. It now sets each item of the list first. Each
  of these 4 mutants, and the mutants without DP RESET or the clear of
  PAGE WRITE EN, now fails it.

The commit also removes the copies of the `cosim-diag` loops from `make
cosim-sys`, and counts a sweep with VMA 18 1 apart in the coverage of
`tb_ks10` (the table above). After a failed settle-time check of the
master reset, `tb_ks10` now gives that reason. `make mutate
MODULE=ks10_seq` with the match of the table above: 2 of 2 killed,
with "the master reset: settled after 0 clocks". The RTL changed only
in a comment of `ks10_mem`.

The rows on the head of the step, a108be5:

- `make gen`: no change. `make check`: pass, no SKIPPED. `make -j
  verify` with the disk: pass, no SKIPPED; each count of `make
  diag-uop` is that of 755ecd3, and so is the ITS boot of the model. `make
  csl` with the disk: pass, no SKIPPED.
- `make cosim`: pass, with the numbers of 0272297 above: 20 064 runs of
  the cases equal and 0 differ, and the 16 runs of IORDI end at scope
  bit 0; 28 directed cases in each build; 12 800 random runs, 0 differ;
  307 checks of the selftest of `tb_ks10_sys` in each build.
- `make cosim-sys`: pass, 24 sessions: 836 cases equal in each full
  session, 110 in each session of IORDI. `make cosim-diag`: pass, the
  table above, line for line.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS.
- `make synth-ks10` (3 clocks, routed, `BUILD` a108be59):

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | LUTs (as memory) | Registers | Block RAM tiles |
|---|---|---|---|---|---|---|
| 3, 0 | +0.355 ns | +0.034 ns | `regs/wa_q` to the write enable of the RAM file, one clock, 8.939 ns, 8 levels | 6171 (1956) | 1676 | 82.5 |
| 3, a5a5a5a5a5 | +0.224 ns | +0.033 ns | `mem/a_q` (a copy) to the address of a block RAM of the guest memory, one clock, 9.198 ns, 0 levels (8.742 ns of route) | 6089 (1956) | 1677 | 82.5 |

  The RTL is that of 0272297, except a comment. Only the constant of
  `BUILD` changed, and the place and route moved the worst paths. Both
  builds meet 100 MHz. `paths_ps.rpt`: +1.696 ns and +1.568 ns.
  `exceptions.rpt` has the same sets of decision 13 (STATE 2546 and
  2547 cells).

**DEC diagnostics on the DEC microcodes in co-simulation**
**[measured]** 2026-12-01. `make cosim-diag` also runs the programs on
the DEC microcodes V117, V123 and V130, in the build with an empty
control RAM (3 clocks, the fill 0). `tb_ks10 --diag IMAGE --load-cram
CRAM` writes the control RAM of the core through the port of the PS,
and the model gets the same words (`ks10_uop_new_cram`). The files are
those of `make diag-uop`: KS10.RAM of the diagnostic tape (V117), KS10.RAM
of the microcode tape BB-M917A-BK (V123), and the listing of V130 in
KS10FPGA. `examples/cram_mem.rs` writes the control RAM files.

The start is the same as on the ITS microcode: the PC in 2901 register
1, then CONTINUE and RUN from the halt loop at 0005. V117 and V130 have
`HALTLP` at 0005 and `A/PC=1` **[microcode]** (KS10.MCR of the
diagnostic tape and of KS10FPGA, the tag `HALTLP` and the field `A/`).
The tape of V123 has no listing. Word 0005 is the same in the control
RAM files of ITS, V117, V123 and V130 **[measured]**.

| Program | Microcode | Result | Instructions | Microcycles compared | Run time |
|---|---|---|---|---|---|
| DSKAA | V117, V123, V130 | Pass, PASCNT 100 | 109 129 | 628 474 | 4.3 s |
| DSKAB | V117, V123, V130 | Pass, PASCNT 100 | 121 481 | 694 194 | 4.8 to 4.9 s |
| DSKAC | V117, V123, V130 | Pass, PASCNT 100 | 81 289 | 457 782 | 3.2 s |
| DSKAD | V117, V123, V130 | Pass, PASCNT 100 | 96 905 | 524 462 | 3.6 s |
| DSKAE | V117, V123 | Pass, PASCNT 100 | 64 457 | 374 946 | 2.6 s |
| DSKAE | V130 | Pass, PASCNT 100 | 65 801 | 374 946 | 2.6 s |
| DSKAF | V117, V123, V130 | Pass, PASCNT 100 | 85 449 | 492 306 | 3.4 s |
| DSKAG | V117, V123, V130 | Pass, PASCNT 100 | 34 761 | 253 462 | 1.7 s |
| DSKAH | V117 | NOT RUN at its first I/O cycle (upc 3652, microcycle 101 100) | 15 816 | 101 099 | 0.7 s |
| DSKAH | V123 | NOT RUN at its first I/O cycle (upc 3667, microcycle 101 100) | 15 816 | 101 099 | 0.7 s |
| DSKAH | V130 | NOT RUN at its first I/O cycle (upc 3666, microcycle 101 100) | 15 824 | 101 099 | 0.7 s |

- The run time is the host time of one run of `tb_ks10`, with the
  power-up and the load of the control RAM, on an x86-64 host. The
  target `cosim-diag` takes about 100 s with the build of the testbench.
- The 21 passes compare 10 276 878 microcycles with no difference. The
  core and the model differ in no microcycle, so the step needs no fix.
- The instructions are the count of the model: the `SPEC/NICOND`
  words. On DSKAE, V130 and the ITS microcode count 65 801, and V117
  and V123 count 64 457, which is 1344 fewer in the same microcycles
  on the DEC microcodes. The cause is JSR. In V117, its last word goes
  to `START` with no `SPEC/NICOND`. V130 and the ITS microcode go to
  `DONE` (edit 127, "MUST NICOND TO CLEAR TRAP CYCLE") **[microcode]**
  (KS10.MCR of V117 and V130, SIMPLE, `JSR`; `simple` of the ITS
  microcode, `JSR`). Both words take one microcycle. On V117 the model
  counts a JSR and the next instruction as one instruction. DSKAE runs
  21 JSR in each pass, 1344 in 64 passes **[measured]** 2026-12-01 (the
  model on DSKAE, V117 against V130: the words after JSR and the count
  of `SPEC/NICOND` words). The tape of V123 has no listing; its count
  is that of V117.
- These programs do not use paging: no microcycle of the 24 runs, and
  none of the runs on the ITS microcode, writes the page table. Each
  run has page fail words (upc 7777): 10 to 27 in a run that passes,
  5 in DSKAH.
  Their count is that of the 1 ms ticks in the run time of the guest
  (628 474 microcycles at 40 ns is 25 ms in DSKAA, which has 25)
  **[estimate]**.
- The rows of the change (the testbench and the `Makefile` only): `make
  check`: pass, no SKIPPED. `make cosim-diag`: pass, the table above and
  the table of the ITS microcode, line for line. `make cosim`: pass,
  with the numbers of a108be5.

**DSKEC in co-simulation** **[measured]** 2026-12-01. DSKEC is the
paging diagnostic of the DEC microcode ("KL paging"). It needs 32 Ki
words and the subroutines SUBSM in memory (DSKEC.TXT of the KLAD
sources, 2.1 and 3.1) **[manual]**. It runs under SUBSM, as in
`tests/diag.rs` on the DEC microcodes: the left half switches 0, the
right half switches of SMCPU.CMD (0), one pass. On the ITS microcode it
does not apply (`ks10_machine::diag::how`). Its pass criterion is that
of `tests/diag.rs`: the text "END PASS 1." on the CTY, with no error
message.

`make cosim-diag` runs it on V117, V123 and V130 (`KS10_DIAG_COSIM_SUBSM`).
`examples/diag_image.rs --subsm 000000` writes the words of SUBSM.SAV
and DSKEC.SAV, and the line `subsm`. With that line, `tb_ks10 --diag`
cannot pass the program: the CTY needs the doorbell of the 8080, and
the core has no doorbell before step R2e. The run must end as NOT RUN
at the first doorbell.

| Microcode | Result | Instructions | Microcycles compared | Page writes (with VMA SWEEP) | Page fail words | Run time |
|---|---|---|---|---|---|---|
| V117 | NOT RUN at the first doorbell (upc 3501, microcycle 4681) | 484 | 4680 | 514 (514) | 0 | 0.07 s |
| V123 | NOT RUN at the first doorbell (upc 3515, microcycle 4681) | 484 | 4680 | 514 (514) | 0 | 0.07 s |
| V130 | NOT RUN at the first doorbell (upc 3513, microcycle 4680) | 491 | 4679 | 514 (514) | 0 | 0.07 s |

- No microcycle differs. The run ends in the initialization of SUBSM,
  at its first character to the CTY: word 33 has 401 (the flag 400 and
  the character 001). DSKEC has not started a test: PASCNT is 0.
- Each page write of the three runs has VMA SWEEP: they are two sweeps
  of the page table. Before its first output, SUBSM clears EBR (`CONO
  PAG`) and UBR (`DATAO PAG`) **[manual]** (KLAD sources, `SUBSMM.MAC`,
  `$CPLII`). Each of these two instructions (at 3016 and 3023) makes
  257 page writes on V117 **[measured]** 2026-12-01 (the model, the
  page writes by PC). No run has a page refill or a page fail.
- On the model, DSKEC passes on the three microcodes: "END PASS 1."
  after 2 733 568 instructions on V117 and V123, and 2 846 006 on V130
  (`tests/diag.rs`, `dskec_takes_the_tick_in_a_page_fail`). The
  co-simulation thus compares less than 0.02 % of the instructions of
  the pass.
- So the paging cases on a DEC microcode stay open. DSKEC can pass in
  co-simulation when the core has the doorbell and the testbench has
  the CTY of the 8080 (step R2e).

**The check of the start with `--load-cram`** (review of b7409eb).
The runs start from the halt loop at `HALTLP` of the case file. The
case file now has the word of the ITS microcode at `HALTLP`
(`haltlp_word`, `examples/cosim_cases.rs`). With `--load-cram`,
`tb_ks10` compares the loaded word at `HALTLP` with it before the first
run. If they differ, it stops with the two words **[measured]**
2026-12-01 (the control RAM of V117 with the least significant bit of the
RAM file word 0005 set):

```text
FATAL: V117-bad5.mem: the loaded control RAM has the word 00492300087c8071b0000000001 at HALTLP 0005, the case file the word 00492300087c8071b0000000000: the runs start from the halt loop of the case file
```

A power-up that does not reach the halt loop now gives that reason, in
place of "no end after 100000 microcycles" (the control RAM of V117
with word 0000 set to 0):

```text
... FAIL; ... 100000 microcycles compared ...: the power-up: the loaded control RAM did not reach the halt loop at HALTLP 0005 of the case file in 100000 microcycles
```

`make cosim-diag` needs the tape of V123 only if
`KS10_DIAG_COSIM_UCODES` has V123.

The rows of this change (the testbench, the examples, the `Makefile`
and the documents; `rtl/` and the libraries of `emu/` did not change):
`make check`: pass, no SKIPPED. `make cosim-diag`: pass, the tables
above, line for line. `make cosim`: pass, 20 064 runs of the cases
equal and 0 differ, 28 directed cases in each build, 12 800 random
runs with 0 differ, and the sessions of `ks10-pl --sim` equal.

**On the board** **[measured]** 2026-12-01: the PYNQ-Z2, the bitstreams
of `make synth-ks10` with 3 clocks from a108be5 (`BUILD` a108be59, fill
0 and fill a5a5a5a5a5), `ks10-pl` of `make cross` from e892911 (the
program and the libraries that it uses did not change after a108be5),
the procedure of [`pl-core.md`](pl-core.md), "Step R1c". The bitstream
loaded again through JTAG before each session. Each session gave exit
status 0, and its standard output was equal to the text of `make
cosim-sys`:

| Session | Fill 0 | Fill a5a5a5a5a5 |
|---|---|---|
| `info` | VERSION 4, `BUILD` a108be59, FRESH 1 | The same |
| `cases` | 836 equal, 0 differ, 0 not run | 836 equal |
| `cases --mem-wait 5` | 836 equal | 836 equal |
| `cases --load-cram` | 836 equal | 836 equal |
| `--quick --scope-case IORDI` | 110 equal, the scope case as expected | The same |

- Each `cases` session includes the two programs (ITS paging, and NXM in
  the halt status block), each after `CTRL.MASTER_RESET`.
- In the fast pass, the 59 057 microcycles of the cases took 251 017
  clocks: 4.25 clocks for each microcycle (5.00 with `--mem-wait 5`).
- A full `cases` session takes about 17 s: 15.6 s for the step pass and
  1.3 s for the fast pass.

Not done in this step: the paging cases on a DEC microcode (DSKEC needs
the CTY of step R2e), the builds with 2 clocks.

## Step R2d

Step R2d builds decisions 6 and 34 and the I/O path of decision 39 in
the model and in the core: each I/O cycle stops the core, and the PS
answers with the word and one bit, "sets I/O LATCH". Four commits, and
the fixes after the review ("Fixes after the review" below):

- 7f64bdc, the model. `Machine::bus_clock` copies I/O LATCH into the
  copy of CRA2 E98 and then applies `CLR IO LATCH`. A write that a
  controller takes, and an answer with I/O DATA CYCLE, set the latch at
  the clock of the word. The I/O BUSY time, the data cycle and each
  effect of `CLR IO BUSY` go away. `ks10_machine::bus` gives the
  answers: `bus::read` the word and the bit, `bus::write` whether a
  controller takes the word. The memory status register takes each
  write (decision 39). The microcycle record gets the request and the
  answer of each I/O cycle (`io`, `io_address`, `io_word`,
  `io_write_address`, `io_data`) and the pending read in `bus` bit 2.
- 8ab29b1, the core, the system and the checks. `ks10_bus.sv` has I/O
  LATCH, its copy, the pending read, the request and the data of a
  write. A read, WRU or vector cycle stops the core after the edge of
  the word that starts it; a write stops it before the edge of the word
  that completes it ("Stops inside a microcycle" of
  [`pl-core.md`](pl-core.md)). Version 5 of the register map has
  `IO_REQUEST`, `IO_DATA`, `IO_REPLY`, `STATUS.IO_WAIT`, `S_BUS` and the
  causes IO_READ, IO_WRITE, WRU and VECTOR. `STATUS.SCOPE` bit 0 is 0.
  `tb_ks10` answers each I/O stop with the answer of the model, and
  `ks10-pl` answers it with its own devices (`psbus.rs`). DSKAH moves
  into `KS10_DIAG_COSIM`; `KS10_DIAG_COSIM_IO` goes away. The doorbell
  replaces IORDI as the case at the edge of the scope.
- 8fd64f7: the selftest of `tb_ks10_sys` starts a vector cycle and
  checks CAUSE VECTOR and the request. No session of `ks10-pl` has a
  vector cycle.
- 11646b1: a directed case loads the copy of the latch in a page fail
  word. `IO_REQUEST.LEVEL` is not defined for a write, and `ks10-pl`
  takes 0 there. The logic does not change: `git diff 8ab29b1 11646b1
  -- rtl fpga` is empty.

**The model** **[measured]** 2026-12-01. Method: counters added for
this run only to a copy of the model outside the repository, at the I/O
cycles and at each entry into IOWAIT, on the parent commit 970cd30 and
on the model change. The ITS boot of `tests/its_boot.rs`, fill 0, 40 ns
for each microcycle:

| Point of the boot | Before: instructions, microcycles | After: instructions, microcycles |
|---|---|---|
| `IN OPERATION` | 15 886 585, 126 167 623 | 15 893 175, 126 122 504 |
| The login | 520 466 227, 3 201 590 009 | 520 476 095, 3 201 496 790 |
| `FREE BLOCKS` | 520 597 343, 3 203 042 453 | 520 610 247, 3 202 967 443 |

| To `FREE BLOCKS` | Before | After |
|---|---|---|
| I/O reads, writes, WRU and vector cycles | 46 712, 24 001, 11 702, 1166 | 49 008, 23 986, 11 763, 1226 |
| Entries into IOWAIT | 70 712 | 72 993 |
| Microcycles in the words of IOWAIT to IOW5 | 707 120 (10 each) | 510 951 (7 each) |

- Each pass through IOWAIT takes 3 microcycles less. For the 70 712
  passes of the old model, that is 212 136 microcycles, 0.007 % of the
  boot (decision 34).
- Before `IN OPERATION`, the model makes more I/O cycles: 35 936 reads
  in place of 33 627. The cause is not isolated. The I/O timing is the
  only change of the model, so the other counts change with it.
- The CTY output of the ITS boot (`uop.out` of `make its-boot`) is the
  same as before, byte for byte, and so is that of `ks10-core-soft`.
- Each count of `make diag-uop` is that of the parent commit, line for
  line: the programs of ITS, V117, V123 and V130, with DSKAA to DSKCG,
  DSKDA, DSMMB and DSKEC **[measured]** 2026-12-02. `ks10-core-soft`
  does not use the module `bus`.
- Other counts that change **[measured]** 2026-12-02: `dsxla`, 21 255 049
  instructions in place of 21 251 827; `tops10_tape`, 986 698 in place
  of 982 175, and 1 534 407 passes at once in place of 1 537 073;
  `idle.rs`, 500 923 335 passes at once to the listing of `SYS;`.
- New tests: `an_answered_io_cycle_passes_iowait_in_seven_words` and
  `an_io_cycle_with_no_answer_page_fails_with_pfnxi` (`tests/console.rs`),
  and the latch tests of `machine.rs`. The model before the change
  takes 10 words in each pass through IOWAIT (the counters above).

**Speed** (`make mips MIPS_CPU=uop`, three runs each, x86-64 host with
other load, back to back, 2026-12-02):

| Tree | Instructions | Idle passes at once | Rate |
|---|---|---|---|
| Before the step (970cd30) | 23 975 785 | 502 143 016 | 1.19 to 1.20 MIPS (20.05 to 20.10 s) |
| 11646b1 | 23 982 048 | 502 146 616 | 1.27 to 1.29 MIPS (18.63 to 18.95 s) |

The model of step R2d is faster by 6 % to 8 %. The 3 microcycles less
in each pass through IOWAIT are 0.007 % of the boot, so they do not
explain it. The cause is not isolated.

**The core** **[measured]** 2026-12-02, the tree of 11646b1 (the logic
of 8ab29b1):

- `make gen` and `make check`: pass, no SKIPPED. `make cross`: pass.
  `make -j verify` with the disk, on the tree of 8fd64f7 (11646b1 does
  not change the model): pass, no SKIPPED, with the counts of the model
  above.
- `make cosim` (`CYCLE_CLOCKS` 1 to 4, both fills): pass. The cases:
  422 equal in each build and seed (1 to 3), 10 128 runs: the 416
  single-instruction cases and 6 program cases. Each run compares
  329 506 microcycles with the fill 0 and 329 698 with the fill
  `a5a5a5a5a5`. The runs after a load of the control RAM pass by their
  exit status; 02396c2 puts their summary lines into the output of
  `make cosim`. The directed cases: 41 of 41 in each build, 2050
  microcycles. The doorbell case ends with scope bit 1 in each build.
  The selftest of `tb_ks10_sys`: 328 checks in each build. `make
  cosim-sys-quick`: pass.
- Random microwords: 800 or 801 runs in each of the 16 builds (8 with
  the ITS microcode, 8 with an empty control RAM), 12 808 runs, none
  differs. 49 244 660 microcycles agree. Seed 360 once differed: a
  page fail word kept the copy of the latch. It is in
  `tests/ks10-fuzz-seeds.txt`.
- `make cosim-sys` on the tree of 8ab29b1: pass, 24 sessions, each
  equal, none NOT RUN. Each full session has 844 cases (both passes over
  all cases and the programs), each session of the doorbell 118. The
  later commits change `ks10-pl`, the testbenches and a description in
  `spec/regmap.toml`, not the logic. `make cosim` ran the quick sessions
  on 11646b1: each equal, none NOT RUN.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS, 14 cover
  statements reached. The new property P10: the answer reaches the core
  only in the clock after a write of `IO_REPLY_HI` while an I/O cycle
  waits. The first attempt failed: a held stop request survived a
  master reset without an I/O wait. `ks10_regs` now clears it.

The ends of the random runs, all 16 builds of `make cosim` together:

| End of the run | Runs |
|---|---|
| The limit of 5000 microcycles | 9760 |
| Stop: an I/O read that no controller answered, at the word that completes it | 724 |
| Scope bit 1, the doorbell | 700 |
| Stop: a virtual I/O cycle with PAGE EN | 528 |
| Stop: a page fail in a word with SPEC/NICOND | 436 |
| Stop: an I/O read of controller 0 other than the console and memory status registers | 384 |
| Stop: a WRU or vector cycle with no PI level in progress | 276 |

In step R2c, 8868 runs reached the limit. The ends of scope bit 0 and
of "the model has I/O or device events" are gone. No run ended as a
memory error.

**I/O cycles in the random runs** **[measured]** 2026-12-02 (`make
cosim`, the I/O counts of each run, all CYCLE_CLOCKS and both sets of
seeds):

| | Fill 0 | Fill `a5a5a5a5a5` |
|---|---|---|
| I/O reads (answered; set the latch) | 12 080 (9504; 4296) | 15 428 (15 372; 896) |
| WRU cycles | 37 168 | 4880 |
| Vector cycles (none answered) | 3332 | 76 |
| I/O writes (taken) | 40 920 (3960) | 11 264 (2848) |
| `SKIP/-IO BUSY` with the copy 0, with the copy 1 | 916 344, 16 576 | 978 040, 156 |
| `CLR IO BUSY` | 782 844 | 897 304 |
| `CLR IO LATCH` | 263 232 | 375 156 |

With the fill `a5a5a5a5a5`, few reads set the latch and few skips see
the copy 1. No vector cycle has an answer. An answered vector cycle,
and a WRU answer with the bit of an adapter, need a device that
requests an interrupt (step R2e).

`tb_ks10` counts the words with `SKIP/-IO BUSY`, `CLR IO BUSY` and
`CLR IO LATCH` only from a control RAM that the run loads: the random
words, the directed cases and the runs of `--load-cram`. The case runs
of the builds with the ITS microcode have no copy of the words, so
their line printed 0 for these counts, and the runs of the same 422
cases after `--load-cram` printed 412, 22, 14 and 47. The I/O counts of
both sets are equal: 9 reads, 1 WRU cycle and 5 writes in each build.
Since 9260468, the line of a run without a load says "not counted"
**[measured]** 2026-12-02 (`make cosim`).

**DEC diagnostics in co-simulation** **[measured]** 2026-12-02 (`make
cosim-diag`, 3 clocks, the fill 0). DSKAA to DSKAG give the results and
the counts of step R2c, line for line, on each microcode. DSKAH now
passes (PASCNT is octal):

| Microcode | DSKAH | Instructions | Microcycles compared | WRU cycles | Page fail words |
|---|---|---|---|---|---|
| ITS | Pass, PASCNT 10 | 223 905 | 1 471 411 | 952 | 1010 |
| V117, V123 | Pass, PASCNT 10 | 223 424 | 1 470 110 | 952 | 1010 |
| V130 | Pass, PASCNT 10 | 223 904 | 1 470 110 | 952 | 1010 |

DSKEC on V117, V123 and V130 ends at the first doorbell as in step R2c:
484 instructions and 4680 microcycles (491 and 4679 on V130). It needs
the doorbell and the CTY of step R2e.

**The tests find the old forms** **[measured]** 2026-12-02 (`tb_ks10
--directed`, the builds with 3 clocks and the fill 0 and with 1 clock
and the fill `a5a5a5a5a5`). Changed copies of the new core stand for
the wrong forms. Each new directed case of 8ab29b1 fails on at least
one copy, in both builds:

| Directed case | Copies on which it fails |
|---|---|
| An answered read sets the latch at the command; `SKIP/-IO BUSY` reads the copy | The skip reads the latch; an answer does not set the latch; the completing word keeps the pending read |
| A read with no answer leaves the latch at 0 | Each answer sets the latch |
| A WRU cycle sends PI CURRENT and does not set the latch | Each answer sets the latch; PI CURRENT from the wrong levels; the pending read kept |
| `CLR IO BUSY` has no effect; `CLR IO LATCH` clears | `CLR IO BUSY` clears the latch |
| A write sets the latch only if a controller takes it | Each write sets the latch; a write does not wait |
| The console register with I/O DATA CYCLE 0 | Each answer sets the latch |
| The console register with I/O DATA CYCLE 1 | The skip reads the latch; an answer does not set the latch |
| The memory status register: a read, a write and a read | MB takes the memory data; a write does not wait; the skip reads the latch |
| A vector cycle with no answer | No VECTOR flag; each answer sets the latch; PI CURRENT from the wrong levels |
| The PI level of a WRU cycle is PI CURRENT before `SPEC/LOAD PI` of the word | Each answer sets the latch; PI CURRENT from the wrong levels |
| One word completes a write and starts a read | `IO_DATA` loads at the clock enable; a write does not wait; no command in a write word |
| The master reset clears the latch, the copy and the pending read | The reset keeps the latch; an answer does not set the latch |

The case of 11646b1, the copy of the latch in a page fail word, comes
from seed 360.

**Mutants** **[measured]** 2026-12-02 (`tb/mutate.py --match` on the
new lines, `--jobs 3`, on the tree of 8ab29b1; `ks10_bus` on all
lines):

| Module | Mutants | Killed | Surviving |
|---|---|---|---|
| `ks10_bus` | 20 | 20 (16 by the cases, 4 only by the directed cases or the random words) | 0 |
| `ks10_seq` | 20 of 40 | 17 (by the cases) | 3 |
| `ks10_mem` | 20 of 28 | 20 (by the cases) | 0 |
| `ks10_regs` | 20 of 64 | 17 by `tb_ks10_sys` and `ks10-pl` | 3 |
| `ks10_core` | 3 of 3 | 3 (2 by the cases, 1 only by the directed cases) | 0 |

- `ks10_seq`: the 3 survivors change power-on values in one
  declaration. The step loads these registers before their use.
- `ks10_regs`: one survivor is the VECTOR bit of `IO_REQUEST`; the
  selftest of 8fd64f7 now checks that bit. One survivor sets the
  power-on value of `resume_q` to 1. The register loads 0 in each clock
  without an answer, and the formal proof of `ks10_regs` passes on the
  changed file (prove PASS). One survivor changes the clear of the held
  stop requests at a stop (`&&` to `||`). The formal proof of
  `ks10_regs` kills it: P4c fails (**[measured]** 2026-12-02, `sby
  prove` on a copy of the changed file).
- Two hand mutants of `ks10_bus` change the PI level of the request
  **[measured]** 2026-12-02 (`tb_ks10 --directed`, the cases after
  `--load-cram` with seed 1, and 800 random runs; 3 clocks with the fill
  0 and 1 clock with the fill `a5a5a5a5a5`). M14, the level from PI
  after the edge, fails the directed case of the PI level of a WRU
  cycle in both builds. M14b, `level_q` loaded at each edge and not only
  at the command, passes all three. M14b is equivalent at the interface:
  both forms load the same level at the edge of the command, and no
  edge comes before the answer, because the register block gives no
  step while a read, WRU or vector cycle waits (P2 of the proof).
  `IO_REQUEST.LEVEL` is not defined while IO_WAIT is 0 or for a write
  (`spec/regmap.toml`). So no test of the interface can kill M14b.

**Timing** **[measured]** 2026-12-02. Method: `make synth-ks10` with
`KS10_SYNTH_CLOCKS` 3, Vivado 2025.2.1, `xc7z020clg400-1`, routed, from
e4f6a35 (`BUILD` e4f6a358, the logic of 142cca8). These bitstreams
replace those of 8ab29b1:

| CYCLE_CLOCKS, fill | Setup slack | Hold slack | Worst path | LUTs (as memory) | Registers | Block RAM tiles |
|---|---|---|---|---|---|---|
| 3, 0 | +0.485 ns | +0.029 ns | `i_time/msec_rem` to `i_apr/one_ms`, one clock, 9.305 ns, 19 levels | 6281 (1956) | 1792 | 82.5 |
| 3, a5a5a5a5a5 | +0.624 ns | +0.058 ns | `regs/ra` to `regs/rmux`, one clock, 9.278 ns, 7 levels | 6146 (1956) | 1793 | 82.5 |

- The same logic from 9260468 (`BUILD` 92604680): +0.307 ns and
  +0.156 ns setup slack, 6264 and 6181 LUTs. Only `BUILD` differs, so
  the place and route alone moves the slack by up to 0.47 ns.
- The logic of 8ab29b1: +0.490 ns and +0.350 ns setup slack, 6272 and
  6159 LUTs, 1792 and 1793 registers. The fix adds no register to the
  count. Step R2c (a108be5): +0.355 ns and +0.224 ns, 6171 and 6089
  LUTs, 1676 and 1677 registers.
- `paths_ps.rpt`: +1.501 ns with the fill 0, from `i_mem/vma` to the
  trace, and +1.550 ns with the fill `a5a5a5a5a5`, from `i_mem/mb` to
  the trace.
- `exceptions.rpt` has only the sets of decision 13. STATE has 2588
  cells with the fill 0 and 2589 with the fill `a5a5a5a5a5` (step R2c:
  2546 and 2547). In `state_cells.txt`, STATE has the 43 cells of
  `ks10_bus` (`cmd_wait`, `latch`, `skip`, `pending`, `level_q` and
  `io_data`). The counts of the sequencer have 129 cells, the write
  data of the memory 36 cells, and the time base has 123 cells outside
  STATE. The answer of the PS reaches `ks10_bus` from registers of the
  register block, one clock path each, with no new exception.

**Fixes after the review.** The commits:

- 7a6dc11 and ad2a542: `spec/regmap.toml` states what CTRL.MASTER_RESET
  does while an I/O cycle waits. It ends a read, WRU or vector wait, and
  CAUSE keeps its value; in a write wait it is lost. These commits also
  found that `ks10_regs` lost CTRL.STOP and CTRL.HALT_NOW in some clocks
  of a run ("STOP and HALT_NOW in a run" below).
- 36ba50a: a directed case of `tb_ks10` and a step of the selftest of
  `tb_ks10_sys` give the master reset in place of an answer.
- f5ac423: the tests of `ks10-pl` check the writes of `PlCore::reply`
  and count the answers of the PS that differ from the model.
- e55fa80: the latch test of the model compares MB with PIH and PIL of
  the adapter, not with the logged answer.
- 02396c2: `make cosim` shows the summary of each run after a load of
  the control RAM.
- 1dd89b5: `make its-build` failed after 11 s: the script of
  `its/build/neoks10` and `build/ks10/include.tcl` of the ITS tree use
  the same variable `cpu`, so `neoks10` started with `--cpu ks10`. The
  variable of the script came with 612bfaf.

The tests find the old forms **[measured]** 2026-12-02 (changed copies
outside the repository):

| Changed copy | Result |
|---|---|
| `ks10_bus` keeps the wait at a master reset | The new directed case fails (3 clocks, fill 0); the selftest fails at the master reset in a read. Before, the cases, the directed cases and the random words passed |
| `ks10_regs` gives VECTOR 0 in `IO_REQUEST` | The selftest fails at the vector cycle (8fd64f7) |
| `PlCore::reply` inverts LATCH | 4 tests of `ks10-pl` fail |
| `bus::read` clears bits 0 to 5 of an adapter answer | The new form of the latch test fails; the old form passed |

**STOP and HALT_NOW in a run** (142cca8, eebdd6d). `ks10_regs`
lost a CTRL.STOP or CTRL.HALT_NOW in some clocks of a run, without
BAD_WRITE. The PS cannot know in which clock its write arrives, so the
interface must not depend on it (design decision of 2026-12-02). Now a
request from an accepted RUN or STEP to the end of the run waits, I/O
stops and waits included. The existing stop conditions then apply it
after the answer. The clocks of a run, before and after the fix:

| Clock of the run | RUNNING, microcycle, IO_WAIT | STOP before | HALT_NOW before | STOP and HALT_NOW now |
|---|---|---|---|---|
| In a microcycle | 1, 1, 0 | Waits | Waits | Wait |
| The clock in which a write stops the run (`io_write_stop`) | 1, 1, 1 | Waits | Waits | Wait |
| After the edge of a microcycle with no I/O stop; before the first microcycle of a run; after the answer to a read | 1, 0, 0 | Waits; if the run stops in that clock, the request stays until the next start | Ends the run at once | STOP waits, or goes with the run that stops in that clock; HALT_NOW ends the run at once |
| After the edge of a microcycle whose read, WRU or vector cycle stops the run | 1, 0, 1 | Waits | Lost | Wait |
| A read, WRU or vector cycle waits, up to the clock of the answer | 0, 0, 1 | Lost | Lost | Wait |
| A write waits, up to the clock of the answer | 0, 1, 1 | Lost | Lost | Wait |
| After the answer to a write, to the edge | 1, 1, 0 | Waits | Waits | Wait |
| No run | 0, 0, 0 | No effect | No effect | No effect |

- After the answer to a read, WRU or vector cycle, a waiting HALT_NOW
  stops the run at once, with no further microcycle. After the answer
  to a write, it stops the run at the end of the microcycle of the
  write. A waiting STOP stops the run at the next SPEC/NICOND word or in
  the halt loop, the word of the I/O cycle included. If the microcycle
  has another stop condition, CAUSE is the first of the I/O cycle,
  SCOPE, HALT, LIMIT, OPERATOR and STEP (`spec/regmap.toml`,
  STATUS.CAUSE).
- A master reset that ends a read, WRU or vector wait clears the
  requests, also when the same write of CTRL has STOP or HALT_NOW.
- The register layout does not change, so VERSION stays 5. Versions 3,
  4 and 5 came with new registers and fields. The text fixes of
  a108be5, 7a6dc11 and ad2a542 kept the number, and no bitstream of
  version 5 had run on the board before this change.
- `FakeKs10` of `ks10-pl` follows the same rules. Before, it ignored
  STOP and HALT_NOW, and a master reset did not end its I/O stop.

The tests fail on the old forms **[measured]** 2026-12-02 (changed
copies outside the repository):

| Test | Old form | Result |
|---|---|---|
| Proof of `ks10_regs`: P4c, a request only while RUNNING is 1 or an I/O cycle waits | The `ks10_regs` of ad2a542, with `stop_req` added to `dbg` only | Fails at step 19: a STOP in the clock of a stop stays after the run |
| P4d: a HALT_NOW in an I/O wait, or in the clock of a read stop, waits | The same, with STOP out of P4c | Fails at step 8 |
| P4d: a STOP in an I/O wait waits | The same, also without the HALT_NOW line of P4d | Fails at step 11 |
| P4d | The waits fixed, the clock of the read stop not fixed | Fails at step 8 |
| P4c | The clear of the master reset before the holds; or without the clear of STOP | Fails at step 9 |
| Selftest of `tb_ks10_sys`: HALT_NOW in a read wait, then the answer | The `ks10_regs` of ad2a542 | Fails: no CAUSE OPERATOR after the answer |
| Selftest: STOP in a read wait | STOP as in ad2a542, HALT_NOW fixed | Fails |
| Selftest: STOP in a write wait | STOP held except in a write wait | Fails |
| Selftest: HALT_NOW in a write wait | HALT_NOW held except in a write wait | Fails |
| Selftest: HALT_NOW at each clock of a run with a vector cycle | The waits fixed, the clock of the read stop not fixed | Fails at 22 clocks after RUN (3 clocks, fill 0): CAUSE LIMIT after the answer |
| `ks10-pl`: STOP and HALT_NOW at the first I/O stop of the program of the ITS I/O instructions | The `FakeKs10` of ad2a542 | Fails: CAUSE STEP, not OPERATOR |
| `ks10-pl`: the master reset at an I/O stop | The same | Fails: IO_WAIT stays 1 after the master reset of a read |

- The selftest writes HALT_NOW at each clock of a run from power on, k
  clocks after the write of RUN, with a master that has no random
  delays. The run has the microwords of the vector cycle. With 2, 3 and
  4 clocks, it covers 24, 30 and 36 values of k: 14, 19 and 24 stop the
  run before the vector cycle, and 10, 11 and 12 after its answer.
- The proof has 22 cover statements, 8 of them new: HALT_NOW in the
  clock of a read stop, HALT_NOW and STOP in each wait, the answer with
  a waiting request, and the master reset with a waiting STOP.
- The clear of a waiting STOP at the master reset has no effect that
  the PS can see: no answer can come after the reset, and an accepted
  RUN or STEP clears the request. Only the proof sees it, through P4c.

**Mutants of the fix** **[measured]** 2026-12-02 (`make mutate
MODULE=ks10_regs MATCH=in_run`): 7 mutants of the three new lines.
The selftest kills 6. The survivor, `running || !stop_here` in
`in_run`, sets a request also outside a run; an accepted RUN or STEP
clears it before the next run. The proof kills it: P4c fails at step 4
(`sby prove` on a copy). The two mutants of the clear at the master
reset (the order, and no clear of STOP) pass the selftest; the proof
kills both (table above).

**Text fixes after the review of the hold** (e4f6a35). The header of
`ks10_regs` and `docs/pl-core.md` listed only three clocks in which
STOP waits, but `in_run` holds it in each clock of the run. The table
of the clocks of a run gave IO_WAIT 0 in the clock in which a write
stops the run. `io_wwait` makes it 1, so that clock now has its own
row. The logic does not change.

**The head of the branch** **[measured]** 2026-12-02, the rows of
`AGENTS.md` on the code of e4f6a35 (the logic of 142cca8). `make
cosim-diag` and `make cross` ran on 9260468, which differs from
e4f6a35 only in comments and documents:

- `make gen`: no change. `make check`: pass, 0 SKIPPED.
- `make cosim`: pass. 48 runs of the cases, 24 of them after a load of
  the control RAM: each 422 equal, 20 256 runs and 15 820 896
  microcycles in all. The directed cases: 42 of 42 in each of the 8
  builds, 2100 microcycles each. Random microwords: 12 808 runs, none
  differs, 49 244 660 microcycles. The doorbell case ends with scope bit
  1 in each build. The selftest of `tb_ks10_sys`: 356 checks in each of
  the 6 builds, seeds 1 and 2, and HALT_NOW at each clock of a run.
- `make cosim-sys`: 24 sessions, none differs and none is NOT RUN; each
  full session 844 equal, each session of the doorbell 118 equal. Its
  texts in `build/tb/ks10/` are the expected texts of the board.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS, 22 cover
  statements reached.
- `make cosim-diag` with the disk: the results and the counts of the
  table above, line for line.
- `make cross`: pass.
- `make synth-ks10`: both fills meet timing ("Timing" above).
- `make -j verify` and `make csl` with the disk passed on the tree of
  02396c2, with 0 SKIPPED and the counts of the model above. `make
  its-build` with the disk (`--cpu soft`) passed on 1dd89b5 in 21 min.
  They did not run again: the later commits do not change
  `emu/ks10-core-uop`, `ks10-machine`, `ks10-core-soft` or the
  microcode.

**On the board** **[measured]** 2026-12-02: the PYNQ-Z2, the bitstreams
of `make synth-ks10` with 3 clocks from e4f6a35 (`BUILD` e4f6a358, fill
0 and fill a5a5a5a5a5), `ks10-pl` of `make cross` after eebdd6d (the
last commit that changes `emu/`), the procedure of
[`pl-core.md`](pl-core.md), "Step R1c". The bitstream loaded again
through JTAG before each session. Each session gave exit status 0, and
its standard output was equal to the text of `make cosim-sys`:

| Session | Fill 0 | Fill a5a5a5a5a5 |
|---|---|---|
| `info` | VERSION 5, `BUILD` e4f6a358, FRESH 1 | The same |
| `cases` | 844 equal, 0 differ, 0 not run | 844 equal |
| `cases --mem-wait 5` | 844 equal | 844 equal |
| `cases --load-cram` | 844 equal | 844 equal |
| `--quick --scope-case DOORBELL` | 118 equal, the scope case as expected | The same |

- Each `cases` session answers the I/O cycles of the cases from the PS
  through `ks10_machine::bus`.
- In the fast pass, the 63 076 microcycles of the cases took 267 626
  clocks: 4.24 clocks for each microcycle (4.96 with `--mem-wait 5`).
- A full `cases` session takes about 15 s: 13.2 s for the step pass and
  1.3 s for the fast pass.

Not done in this step: the stop for an ECC event (step R3), and DSKEC
(the doorbell and the CTY of step R2e).

## Step R2e

Step R2e builds decisions 41 to 57 of [`pl-core.md`](pl-core.md) in
three sub-steps, R2e1 to R2e3 ("Plan" there). Steps R2e1 and R2e2 are
built ("Step R2e1" and "Step R2e2" below). This section also has the measurements that the
decisions use. A decision cites a row by its label, for example M8.

### Design measurements

**[measured]** 2026-12-02 on copies of the tree at dfa77fc, on the model
at fill 0 and 40 ns for each microcycle, unless a row says otherwise.
The programs of the methods are not in the repository:

- **Counters.** Counters added to a copy of the model for these runs
  only. At each `SPEC/NICOND` word, they compare the device effects of
  the model with the deadline D of the PS: the minimum of
  `Console::deadline` and `Io::deadline` at the last stop of the PS.
  A violation is a device effect at a NICOND word with a device time
  below D and no pending hit of the watch of word 32 (decision 47).
- **Protocol.** A program on `Stepper` of `ks10-core-uop` that keeps D,
  the watch and the bus requests as the PS of decision 54 keeps them. A
  miss is a microcycle in which the record has a device effect and the
  protocol predicts no stop. It steps whole microcycles, so it has no
  point before or after the edge of a word.
- **Stop counts.** Counters at each stop of the rule of decisions 42, 46
  and 47, and at each I/O cycle, in the ITS boot with `step_idle`.
  "Active" instructions exclude the passes of the idle loop that the
  model did at once.
- **64 Ki words.** `tests/diag.rs` in a changed copy: the memory size
  through `Machine::set_memory_words`, and the start of `tb_ks10 --diag`
  in place of EXECUTE (the words, then PC through the 2901 register,
  then the console bits 073).
- **Rate.** Builds of `tb_ks10` that run `--diag DSKAH`, with the user
  CPU time of each run.

| # | Quantity | Value | Method and end point |
|---|---|---|---|
| M1 | ITS boot: instructions and microcycles | 15 893 175 and 126 122 504 to IN OPERATION; 520 610 247 and 3 202 967 443 to FREE BLOCKS | Counters and protocol. Equal to the counts of "Step R2d" |
| M2 | Stops of the exact rule, ITS boot to the login (128.06 s of device time) | 217 451: I/O read 49 004, I/O write 23 986, WRU 11 690, vector 1226, deadline 130 498, doorbell 1021, processor write of word 32 22, request 4 | Stop counts |
| M2a | Stops to IN OPERATION, and to the login | To IN OPERATION: 57 359 stops, 174.1 active instructions for each stop, 11 370 stops in each second of device time. To the login: 90.2 active instructions for each stop, 1698 stops in each second | Stop counts |
| M2b | Deadline stops at which only the DZ poll is due and no device acts | 127 936 of the 217 451 stops to the login (58.8 %). In the quiet ITS after the login, 1000 of 1131 stops in each second | Stop counts |
| M3 | Violations, with the watch | 0 in each run: the ITS boot to IN OPERATION and to FREE BLOCKS; DSKDA on V117 at 40 ns and at 250 ns; DSXLA; the TOPS-10 tape boot; the SMCPU programs on ITS (21) and on V117, V123 and V130 (23 each); DSMMB and DSMMC | Counters |
| M4 | Violations without the watch | 1, in the ITS boot: instruction 1 150 222, microcycle 10 346 500, device time 413 860 000 ns, D = 414 832 720 ns. A CTY input character, INT 10 and a device write came 972 720 ns before D | Counters. The protocol gives microcycle 10 346 501: it counts from 1 |
| M5 | Misses of the protocol | 0 for the ITS boot to IN OPERATION, DSKEC on V117, DSKAI on ITS, and at 512 Ki words DSKDA, DSMMB on V117 and DSKBA on ITS | Protocol |
| M6 | Processor writes of word 32: all, and with host input pending | IN OPERATION 8 and 5; FREE BLOCKS 34 and 28; each SUBSM program 12 and 8; DSKDA 17 and 13; DSXLA 54 and 9; TOPS-10 8 and 5 | Counters |
| M7 | Words that no run had | A NICOND word with an I/O cycle or with a write of word 32; a doorbell while a CTY service is pending; DZ receive input; IMP effects; an I/O read that changes the bus requests | Counters and protocol |
| M8 | D at or before the device time when the PS computes it again; deadline stops at `TIME` − D = 0 | 31 and 545 to IN OPERATION; 76 and 2763 to FREE BLOCKS | Counters |
| M9 | Device events to FREE BLOCKS | Disk 985, DZ 293, Chaos 246. 1 401 669 device words written at 1777 stops | Counters |
| M10 | Changes of `Io::requests` by source, to IN OPERATION and to FREE BLOCKS | Devices at a NICOND word 303 and 1147; I/O write 268 and 644; vector cycle 317 and 915; I/O read 0 and 0 | Counters; the protocol gives the same 888 microcycles to IN OPERATION |
| M11 | E167 latched before `io_command`, in a changed model | E167 differs in 317 words to IN OPERATION. The PI system is off in each of them, and INTERRUPT REQ and PI NEW of the next word do not differ. The end state is equal (IN OPERATION; the 21 SMCPU programs on ITS) | Counters |
| M12 | `Console::deadline` without word 32, and a retry of the input after `INPUT_GAP`, without the watch | 0 violations (the ITS boot, the 21 SMCPU programs on ITS, DSXLA). The character "g" of the boot comes at instruction 1 154 627, 4405 instructions later. The end state is equal | Counters, `uop` only |
| M13 | Sensitivity of the miss count | DSKEC on V117 without the doorbell stop: 0 misses with `CHAR_TIME` 1 ms, 331 misses with 50 ms. ITS boot without a new D after the I/O stops: many misses | Protocol |
| M14 | I/O cycles to the console register (0,,200000) | Reads: one for each start of a program (ITS boot 1; SMCPU 21 or 23). Writes: 0 in every run | Stop counts |
| M15 | WRU and vector cycles | ITS boot to the login: 11 690 WRU (5.4 % of the stops), 1226 vector (0.6 %), 100.9 WRU and vector cycles in each second of device time. From the login to FREE BLOCKS: 73 WRU in 0.059 s (1241 in each second). Quiet ITS: 66 in each second. DSKDA on V117: 35 252 WRU, 972 in each second. 89.6 % of the WRU cycles to FREE BLOCKS have a zero answer | Stop counts |
| M16 | Page writes | ITS boot to IN OPERATION 605 694; DSKEC 576 659; DSKEA 3 147 627; DSKCG on V117 4 341 953 | Protocol |
| M17 | `tb_ks10 --diag DSKAH` (1 471 411 microcycles, 0 page writes), user CPU time on a quiet host (load 2 to 8) | The build of `make cosim-diag` (3 clocks, `-O1`, all compares): 9.91 s, 148 500 microcycles/s. `-O3`: 8.67 s, 169 700/s. `-O3`, public arrays in place of the read ports of the 2901 registers, the stack and the page table, with the compares of the Q port, index 17 and the RAM file port: 5.50 s and 5.47 s, 268 500/s; without those compares 5.35 s. 1 clock, `-O3`, without the compare of the stack and the 2901 registers: 2.07 s, 711 000/s. On a loaded host (load 19 to 53), about 1.9 times slower | Rate |
| M17a | Microcycles of the programs, with the master reset before each | DSKAI to DSKCF (64 passes): ITS 469.1 M, V117 469.5 M. DSKCG: ITS 18.1 M (tests 1 to 8), V117 319.2 M. DSKBA: ITS 614.7 M, V117 83.6 M. DSKEA V117 50.7 M; DSKEC V117 18.16 M; DSKDA V117 906.5 M; DSMMB V117 566.0 M | `tests/diag.rs` on the model. Its DSKAH (223 907 instructions, 1 471 474 microcycles) differs from the table of "Step R2d" (223 905, 1 471 411) because of the master reset |
| M18 | 64 Ki words on the model | V117: every SMCPU program (DSKEB not run), DSMMB and DSMMC pass. V123 and V130: every SMCPU program passes; DSKEC prints "END PASS 1." after 2 729 156 (V123) and 2 841 586 (V130) instructions. DSKDA with the right half 010000 fails at 64 Ki and at 128 Ki words ([`discrepancies.md`](../../../docs/discrepancies.md), "DSKDA: the NXM test below 256 Ki words"), and passes with 014000 after 22 383 968 instructions. The SUBSM programs on ITS make no progress below 112 Ki words ([`unknowns.md`](../../../docs/unknowns.md)). With the EXECUTE start, every V117 program stops at 1065 at 64 Ki words | 64 Ki words |
| M19 | The Verilator model of `ks10_sys` through `plio::sim` | One CTRL.RUN of 2 000 000 microcycles: 126.9 s (15 800 microcycles/s), with 929 713 reads of STATUS. The fast pass of `ks10-pl cases` (415 cases, 55 827 microcycles): 9.4 s | A script on the pipe protocol of `plio::sim` |

**[estimate]** M20, the register time of a stop. Basis: the medians of
"Stop cost" in [`pl-core.md`](pl-core.md) (a read 150 ns, a write 120
ns) and the accesses of decisions 41 to 48:

- A deadline stop has 5 reads and 3 writes (`DEADLINE_LO`, `DEADLINE_HI`,
  `DEV_REPLY`): about 1.1 µs.
- A doorbell stop has 3 reads and 3 writes: about 0.8 µs.
- An I/O stop has 6 reads (`STATUS`, `STOP_TIME`, the block of
  `IO_REQUEST`) and 2 writes of the reply: about 1.1 µs. With all four
  device registers changed, it takes about 1.6 µs.
- With the counts of M2, the ITS boot to the login takes about 1.9 to
  2.2 ms of register time in each second of device time; to IN
  OPERATION, about 12.5 to 18 ms in each second; the quiet ITS, about
  1.2 to 1.4 ms in each second.
- After a gap of more than 30 µs, the PS waits for the interrupt. This
  is about 3.2 % of the stops to the login and 3.1 % in the quiet ITS.
  Almost all of them come from the DZ poll.

Two methods give different values for some counts. The decisions do not
use them as equal:

- Deadline stops with no effect to IN OPERATION: 4943 (counters; a
  change of the last DZ poll counts as no effect) and 4976 (protocol).
- I/O reads to IN OPERATION: 35 936 (counters) and 35 935 (protocol).
- Deadline stops of DSKEC: 1081 (protocol) and 1078 (counters).

### Step R2e1

The model and the C interface for the device side (decisions 53 and 54).
The core and `tb_ks10` do not change.

- The model: `Machine::device_deadline` is public. The record of a
  microcycle has `io_bus_req` and `io_deadline`, taken after the I/O
  cycles and before the devices of the word. The model takes the
  requests once in each word for both E167 and the record, and the
  deadline only in a word with an I/O cycle.
- `Stepper` has the script of the CTY, the deadline and the watch, the
  disk, the disk part of BT and the console data word. The C interface
  has `ks10_uop_device_deadline`, `ks10_uop_bus_requests`,
  `ks10_uop_cty_output`, `ks10_uop_script_answer`,
  `ks10_uop_script_tick`, `ks10_uop_attach_disk`,
  `ks10_uop_boot_disk_load` and `ks10_uop_set_console_data`, and the
  status codes `KS10_FILE` and `KS10_BOOT`.
  [`microcode-model.md`](../../../docs/microcode-model.md), "The C interface", gives
  them.
- `boot::boot_disk_with` is the microcode load, the master reset,
  `boot::boot_disk_load` and the start.
- `ks10-machine`: the sums of device times wrap (decision 53), and the
  DZ11 has the test setting of its receive poll.
- `emu/ks10-core-uop/tests/deadline.rs` and the device programs
  (`cases::device_programs`, `tests/programs.rs`).

**Results** **[measured]** 2026-12-02, at 40 ns for each microcycle and
the fill 0:

| Run of `tests/deadline.rs` | Microcycles | Misses of the protocol of the PS | Negative runs |
|---|---|---|---|
| ITS boot to IN OPERATION (`make microcode`) | 126 122 504 | 0 | Without the watch: 1 miss, microcycle 10 346 501 (M4). Without a new D at the I/O stops: 461 misses |
| DSKEC on V117, DZ11 poll 1 ms (`make diag-uop`) | 18 158 981 | 0 | Without the doorbell stop: 0 misses |
| DSKEC on V117, DZ11 poll 50 ms | 18 158 981 | 0 | Without the doorbell stop: 331 misses (M13) |
| DSKAI on ITS | 39 532 938 | 0 | — |

- The stops of the protocol of the PS: the ITS boot 51 371 I/O, 175
  doorbell, 5803 deadline and 5 CTY stops; DSKEC (1 ms) 1 I/O, 345
  doorbell, 1081 deadline and 8 CTY stops; DSKAI 1250 doorbell, 2842
  deadline and 8 CTY stops.
- The ITS boot starts as `tb_ks10 --its-boot` will: power on, the master
  reset, the disk part of BT, EXECUTE of JRST 1000, then RUN. It reaches
  IN OPERATION after 15 893 175 instructions and 126 122 504
  microcycles, the counts of M1.
- In each run, `io_deadline` of an I/O word without a device stop equals
  the deadline after the word.
- The device programs pass on the model with both fills: the CH11
  interrupts twice through vector 270, the DZ11 once through vector 344,
  and the CTY prints "A" with INT 10.

A test that fails without its change **[measured]** 2026-12-02:

- Each sum of decision 53 near 2^64 ns panicked with "attempt to add with
  overflow" in the dev profile: `console.rs` 77 and 154, `ch11.rs` 141,
  `dz11.rs` 192, 216 and 299, `rh11.rs` 472 and 485, `tm03.rs` 530 and
  542, each seen in turn.
- Without the default of the poll period, a restored DZ11 had the
  period 0.
- Without the drain of the device log in `Stepper::boot_disk_load`, the
  next step reported 3072 device writes.
- Without the requests from before a word in the record, the ITS boot
  had 394 misses: page fail words while a request was pending.
- A copy of `Io::vector` in which the vector does not drop the transmit
  request of the DZ11 gave 66 interrupts in the DZ11 program, not 1.
- The CH11 program writes TCL with TEN, so its first interrupt does not
  depend on TDN at reset. With TEN alone and TDN 0 before the start,
  `ch11_program_sets_tdn_itself` found no end after 200 000
  microcycles.

DSKDA below 256 Ki words: the sources read (the V117 and ITS listings,
the PRM and EK-OKS10-TM-002) show no error of the data path of the
model ([`discrepancies.md`](../../../docs/discrepancies.md), "DSKDA: the NXM test
below 256 Ki words"). The model and the core do not change. The case
stays open, and the narrowed check applies: 512 Ki words in `make
cosim-long`, INHNXM below 256 Ki words on the board.

Rows: `make gen` (the C header and `capi.rs` change; `rtl/gen` does
not), `make check` with 0 SKIPPED, `make -j verify` and `make csl` with
the disk, and `make cosim`. The counts of `make -j verify` and `make
csl` are those before the step, line for line, and the CTY output of the
ITS boot of `make its-boot` is the same, byte for byte, for both
processors. `make mips MIPS_CPU=uop` with `nice -n 19`, 3 runs each, the
same 23 982 048 instructions: 1.27 to 1.29 MIPS before the step (8704ec7),
and after it (e732513) 1.18, 1.29 and 1.29 MIPS in a first set that
started at a load average of 8.7, and 1.30 to 1.31 MIPS in a second set.

### Step R2e2

The core and `tb_ks10` for the device side (decisions 41 to 47, 50, 54
and 55). The register map stays at version 5: `ks10_sys` ties
`DEADLINE` to all ones, `BUS_REQ` to 0 and the watch off, and gives the
doorbell stop to the run control as SCOPE.

- `ks10_seq` loads `STOP_TIME` at the step, compares TIME with the
  deadline at each clock, and has the flag of a served device stop.
- `ks10_apr` splits E167 into the APR part and the device part. The
  device part loads `BUS_REQ` at each edge and at the end of a wait for
  the PS. The doorbell is a rise of APR flag 25 in a word that is not a
  page fail. INT10 of `DEV_REPLY` presets APR flag 31.
- `ks10_core` has the inputs of the device side, the compare of the
  watch, and the outputs of the stop causes, the flag and `STOP_TIME`.
  `ks10_mem` does not change: decision 47 allows the compare of the
  watch in `ks10_core`.
- `tb_ks10` plays the PS with the effects of the model, with the stop
  check and the effect check ([`pl-core.md`](pl-core.md),
  "Verification", "The device side"). The CH11, DZ11 and CTY output
  programs of `cases::device_programs` are program cases of its case
  file. The NOT RUN case (an I/O read of 0,,100) is in a second case
  file. The random words have no bias against `SPEC/APR FLAGS`.
- 23 new directed cases, 65 in all, each with its counts of device stops
  by cause.
- `tb_ks10 --its-boot` and `make cosim-long` (decision 55). The long
  build reads the arrays of the 2901 registers, the stack and the page
  table through `tb/ks10/cosim_long.vlt`. `examples/diag_image.rs`
  writes the images of `tests/diag.rs` on the ITS microcode (`--its`)
  and of DSKDA (`--rh`, `--iterations`). The fixture and the end of
  DSKCG on the ITS microcode are constants of `ks10_machine::diag`.

**Results** **[measured]** 2026-12-02:

- `make cosim`: in each build, 426 runs of the cases, each equal at each
  microcycle (384 594 microcycles at the fill 0, 384 882 at the fill
  a5a5a5a5a5). The 4 new runs are the doorbell case and the three device
  programs. The cases of each build have 2 doorbell and 4 deadline
  stops: 1 with INT 10, 1 with new requests, and 1 device write. They
  have 3 vector cycles, and each has an answer (before the step: 0). The
  random microwords have no answered vector cycle. The 65
  directed cases pass in each build with an
  empty control RAM. The NOT RUN case ends as NOT RUN with exit status 1
  in each build. The random microwords give no difference, for example
  3 038 459 microcycles at the fill 0 and 1 clock. The end "scope bit 1,
  the doorbell" is gone, and no new end appears.
- `make cosim-diag`: DSKAA to DSKAH pass on ITS, V117, V123 and V130 as
  in step R2d. DSKEC under SUBSM ends "END PASS 1." with no "ERROR" on
  V117, V123 and V130 ([`verification.md`](../../../docs/verification.md), "DEC
  diagnostics on the core in the PL").
- `make cosim-sys`: the 24 texts of the sessions are the same as before
  the step, byte for byte.
- `make cosim-long` at `-j8`: 29 jobs, each equal at each microcycle. The
  table gives the result of each job. The rate is the microcycles
  compared in each second of CPU time. The jobs that ended after the
  ITS boot shared the host with the runs of `make cosim`, `make
  cosim-diag` and `make cosim-sys` (load average 10 to 12).

| Job | Microcode | End | Instructions | Microcycles | Page writes | Device stops: doorbell, deadline, CTY | Microcycles/s |
|---|---|---|---|---|---|---|---|
| DSKDA | V117 | "END PASS 1." | 122 497 966 | 906 534 873 | 2 162 726 | 804, 36910, 13 | 216 408 |
| DSKBA | ITS | "END PASS 1." | 86 471 590 | 614 705 118 | 514 | 384, 24979, 8 | 230 848 |
| ITS boot | ITS | "IN OPERATION" | 15 893 175 | 126 122 504 | 605 694 | 175, 5803, 5 | 211 812 |
| DSKAI | ITS | "END PASS 64." | 7 858 752 | 39 532 862 | 514 | 1250, 2842, 8 | 209 611 |
| DSKAJ | ITS | "END PASS 64." | 7 769 338 | 39 921 314 | 514 | 1250, 2857, 8 | 210 113 |
| DSKAK | ITS | "END PASS 64." | 7 911 465 | 41 083 616 | 514 | 1255, 2909, 8 | 209 177 |
| DSKAL | ITS | "END PASS 64." | 7 942 252 | 41 506 318 | 514 | 1255, 2926, 8 | 210 014 |
| DSKAM | ITS | "END PASS 64." | 7 852 513 | 39 668 188 | 514 | 1256, 2853, 8 | 208 120 |
| DSKCA | ITS | "END PASS 64." | 7 737 079 | 39 013 903 | 514 | 1242, 2813, 8 | 210 236 |
| DSKCB | ITS | "END PASS 64." | 7 652 017 | 38 563 763 | 514 | 1242, 2795, 8 | 209 936 |
| DSKCC | ITS | "END PASS 64." | 7 732 535 | 39 161 647 | 514 | 1242, 2819, 8 | 210 922 |
| DSKCD | ITS | "END PASS 64." | 7 822 260 | 41 656 225 | 514 | 1242, 2918, 8 | 211 905 |
| DSKCE | ITS | "END PASS 64." | 7 742 001 | 42 110 643 | 514 | 1242, 2936, 8 | 212 739 |
| DSKCF | ITS | "END PASS 64." | 11 113 494 | 66 834 692 | 514 | 1273, 3956, 7 | 206 562 |
| DSKCG | ITS | PC 035223 (test 9) | 3 040 180 | 18 065 341 | 514 | 358, 1091, 8 | 209 575 |
| DSKAI | V117 | "END PASS 64." | 7 753 224 | 39 571 317 | 1 604 | 1249, 2842, 8 | 184 858 |
| DSKAJ | V117 | "END PASS 64." | 7 664 194 | 39 964 271 | 1 601 | 1249, 2858, 8 | 185 180 |
| DSKAK | V117 | "END PASS 64." | 7 805 802 | 41 120 546 | 1 607 | 1254, 2909, 8 | 184 845 |
| DSKAL | V117 | "END PASS 64." | 7 837 857 | 41 551 500 | 1 608 | 1254, 2926, 8 | 180 068 |
| DSKAM | V117 | "END PASS 64." | 7 746 839 | 39 701 016 | 1 604 | 1255, 2853, 8 | 171 825 |
| DSKCA | V117 | "END PASS 64." | 7 633 110 | 39 057 710 | 1 601 | 1241, 2814, 8 | 170 531 |
| DSKCB | V117 | "END PASS 64." | 7 548 868 | 38 625 615 | 1 598 | 1241, 2796, 8 | 171 746 |
| DSKCC | V117 | "END PASS 64." | 7 627 789 | 39 202 732 | 1 601 | 1241, 2819, 8 | 172 169 |
| DSKCD | V117 | "END PASS 64." | 7 716 630 | 41 644 455 | 1 607 | 1241, 2917, 8 | 174 849 |
| DSKCE | V117 | "END PASS 64." | 7 638 989 | 42 153 851 | 1 605 | 1241, 2937, 8 | 175 608 |
| DSKCF | V117 | "END PASS 64." | 10 867 266 | 66 899 773 | 1 609 | 1272, 3958, 8 | 188 437 |
| DSKCG | V117 | "END PASS 64." | 30 244 813 | 319 200 830 | 4 341 953 | 1242, 13960, 8 | 202 585 |
| DSKBA | V117 | "END PASS 1." | 12 011 883 | 83 643 446 | 1 635 | 382, 3738, 8 | 190 311 |
| DSKEA | V117 | "END PASS 1." | 5 644 704 | 50 667 541 | 3 147 627 | 359, 2188, 8 | 148 570 |

- The ITS boot reaches IN OPERATION after 15 893 175 instructions and
  126 122 504 microcycles, the counts of M1. Its device stops are those
  of the protocol of the PS in step R2e1: 175 doorbell, 5803 deadline
  and 5 CTY stops, and 51 371 I/O stops. It had 303 device stops with
  new requests, 181 with INT 10, and 726 965 device writes.
- The rate of the ITS boot is 211 812 microcycles in each second (595 s
  of CPU time), with the 8 jobs of the target on the host (a load average
  of 10.8 at its end). A run of the same build with 4 other runs (load average 3
  to 4) took 479 s, 263 069 microcycles in each second. The design
  estimate was 268 500 on DSKAH (M17).
- The counts of the SMCPU programs are near M17a, not equal: `tb_ks10
  --diag` starts without the master reset of `tests/diag.rs`. For
  example DSKAI to DSKCF on ITS have 469 053 171 microcycles (M17a:
  469.1 M) and DSKCG on ITS 18 065 341 (M17a: 18.1 M).
- The target took 70 min 19 s of wall time and 14 746 s of user CPU
  time (4.1 hours) for 3 057 485 610 microcycles. The design estimated
  about 56 min and 3.2 CPU hours on a quiet host (decision 55). DSKDA
  was the longest job: 4217 s of wall time. So no job needs the fallback
  of 1 clock.
- DSKDA runs at 512 Ki words, so it skips its NXM test
  ([`discrepancies.md`](../../../docs/discrepancies.md), "DSKDA: the NXM test below
  256 Ki words").

The array compare of the long build finds a fault **[measured]**
2026-12-02. In four copies of the RTL, one hand mutant each, `tb_ks10
--cases` on the long build fails at the first changed word:

| Hand mutant | First difference |
|---|---|
| `r` of `ks10_alu`: bit 2 inverted at each write of register 7 | "r[7] model 4 core 0" in the power-up |
| `stack` of `ks10_cra`: bit 0 of the return address inverted | "stack[1] model 60 core 61" in the power-up |
| `pt_left` of `ks10_mem`: bit 0 of each written entry inverted | "page table [1]" in 4 program cases |
| `pt_right` of `ks10_mem`: the same | "page table [401]" in the same 4 cases |

Mutants of the new lines (`tb/mutate.py --match`, `--count 100`, on a
copy of the tree of the core part, d3a0ea5):

| Module | Mutants | Killed by the cases | Killed only by the directed cases | Survived |
|---|---|---|---|---|
| `ks10_seq` | 4 | 3 | 1 | 0 |
| `ks10_apr` | 6 | 6 | 0 | 0 |
| `ks10_core` | 12 | 8 | 4 | 0 |
| `ks10_sys` (`assign scope`) | 1 | 1 (the selftest) | 0 | 0 |

- `ks10_mem` did not change, so it has no mutants.
- On the tie-offs of `ks10_sys`, `tb/mutate.py` makes three mutants:
  `1'b0` to `1'b1` in `watch_en`, `dev_reply` and `dev_reply_int10`.
  Each is equivalent. `watch_en` alone sets the pending hit of the
  watch. `dev_reply` alone sets the flag of a served device stop and
  clears the hit. These reach only `o_dev_watch` and `o_dev_done`, and
  `ks10_sys` does not read them in this step. INT10 needs `dev_reply`
  and `dev_reply_int10` together. `BUS_REQ`, which reaches E167,
  `DEADLINE` and the address of the watch have no operator.
- The operators of `tb/mutate.py` cannot remove a term. Two hand mutants
  remove a term, and each fails a directed case:
  - The gate of the doorbell without `clock_en` fails "the doorbell: no
    stop in a page fail word". The gate has two halves: no page fail,
    and no `MULTI SHIFT` with the clock off. This case tests only the
    page fail half. The model stops on a `MULTI SHIFT` word with a
    special function (`Machine::microcycle` in `ks10-core-uop`, "MULTI
    SHIFT with a memory or special function"), so no case can test the
    other half.
  - E167 without its load at a reset in a wait fails the case of the
    master reset in the vector wait.
- Other hand mutants with the testbench of the step: without the
  doorbell, 2 cases and 4 directed cases fail; without the deadline
  stop, 2 cases and 9 directed cases; with the deadline always due, 425
  cases and 15 directed cases; with the compare of the deadline only at
  the end of a microcycle, the directed case "DEADLINE written at the
  read stop of a NICOND word".

Fuzz seed 360 of `tests/ks10-fuzz-seeds.txt` no longer reaches the fault
of step R2d: without the bias, the control RAM of each seed changes.
Seed 574 and the directed case "a page fail word loads the copy of I/O
LATCH" fail with that fix of `ks10_bus` removed, so the file names them.

Directed cases of the list of [`pl-core.md`](pl-core.md),
"Verification", "Directed cases", that step R2e2 has not built:

- A plain I/O read stop that changes the requests. The case of E167
  changes `BUS_REQ` at a write stop, a WRU stop and a vector stop.
- `BUS_REQ` and E167 at a device stop. The directed cases have no
  device stop with new requests. The cases of each build have 1, in a
  device program.
- The cases in `tb_ks10_sys`: these belong to step R2e3.

A read uses the same load of E167 as the answers to WRU and vector
cycles: `wait_load` of `ks10_core`. The CH11 and DZ11 programs kill the
two mutants of that term.

In the directed case "the doorbell, then a master reset", the second
doorbell comes while the CTY service of the first is pending.
`Machine::ctrl_master_reset` does not change the console of the model,
and the case ends long before the service time of 1 ms. This comes from
the code; no counter of `tb_ks10` shows it.

Rows: `make gen` (no file changes), `make check` with 0 SKIPPED,
`make -j verify` with the disk (its counts are those of the same row in
step R2e1, line for line, apart from the times), `make cosim`, `make
cosim-diag` with the disk, `make cosim-long` and `make cosim-sys`. No
formal row: `ks10_regs` does not change.

### Step R2e3

The system and the PS for the device side (decisions 48 to 50, 56 and
57). Step R2e3 has a logic part and a PS part. The board sessions
pass ("On the board" below).

The logic part:

- Register map version 6: `STOP_TIME`, `BUS_REQ`, `DEV_REPLY`,
  `DEADLINE`, `CTY_WATCH` and `STATUS.DEV_WAIT`. `STATUS.SCOPE` and
  CAUSE SCOPE are gone.
- `ks10_regs` has the state `DEV_WAIT`, the device stop of decision 48
  in the run control, the writes in a wait in three classes, the reset
  rules, and the write response of a reply after the reply reaches the
  run control.
- `ks10_sig` takes a microcycle at the sample point of decision 49.
- `ks10_core` gets the output `o_bus_req_apr`, the APR part of E167. The
  record at a master reset in a read wait needs the APR part OR
  `BUS_REQ`, and `o_latches` has only the OR of both parts. Nothing in
  the core behaves differently.
- The proof of `ks10_regs` gets the groups P11a to P11f for the device
  stops and P12, "one sample for each microcycle". The proof found three
  faults, and each fails again when it is reverted: a write response on
  BREADY alone, a lost sample at a PL reset, and a write of the state in
  the clock that finds a device stop.
- The selftest of `tb_ks10_sys` has the steps of `DEV_WAIT`, of the
  writes in each wait and of the resets.

The choices that the decisions leave open: a PL reset does not end
`DEV_WAIT`, as it does not end an I/O wait; `resume_q` survives a PL
reset; the clock that finds a device stop counts as a wait for the
writes; `DEADLINE` has no read latch, because only the PS changes it;
`CTY_WATCH` is 0 after a PL reset. [`pl-core.md`](pl-core.md) gives
these choices as decision 58, the output `o_bus_req_apr` below as
decision 59, and the clear of the guest memory and the pass `step` of
`--quick` of the PS part as decisions 60 and 61.

A consequence of the first choice: if a PL reset comes in the clock
that finds a device stop, `DEV_WAIT` goes to 1, and CAUSE stays NONE,
its value in a run. The reset clears RUNNING, and CAUSE loads only at
the stop of a run. So `STATUS` can show `DEV_WAIT` 1 with CAUSE NONE, and the stop service of
`ks10-pl` reports such a stop as a difference. `DEV_REPLY` then ends the
wait and continues the run, as `IO_REPLY_HI` does after a PL reset in an
I/O wait. A cover task on a copy of the proof of `ks10_regs` reaches this
state in 7 steps, with the PL reset in the clock of the stop. Without a
PL reset, it does not reach it within 30 steps **[measured]** 2026-12-03
(SymbiYosys, task cover, depth 30).

The PS part:

- `plio::sim` has the command "c N": the testbench reads `STATUS` until
  `RUNNING` is 0, the interrupt is 1 or N clocks have passed, and answers
  the last value (decision 56). `PlCore::wait_stop` uses it through
  `Regs::clock_until_stop`.
- `emu/ks10-pl/src/service.rs` is the stop service for `cases` and
  `lockstep`. At an I/O stop: the answer of `ks10_machine::bus` at
  `STOP_TIME`, then `BUS_REQ`, `DEADLINE` and `CTY_WATCH` if they
  changed, then `IO_REPLY`. At a device stop: `Console::doorbell`, or
  `Console::run`, `Io::poll` and `Io::run_events` with the words 32, 33
  and 35 from `GUEST`; the device writes through `GUEST`; the device
  registers; then `DEV_REPLY` with INT10. A disk or tape event of the PS
  ends the session as NOT RUN.
- The session steps the model to the microcycle of each stop that waits.
  The cause must be the stop that the PS predicts from its `DEADLINE`,
  its `CTY_WATCH` and the record. The request, `STOP_TIME`,
  `INSTRUCTIONS`, `SIGNATURE` and the effects of the PS (the answer, the
  latch, the device writes, INT10 and `BUS_REQ`) must be those of the
  model. A microcycle without a wait must have no I/O cycle and no device
  effect, and the PS must predict no stop there (`lockstep::device_effect`
  replaces `in_scope`). `STATUS.BAD_WRITE` at a stop is a difference.
- `cases` runs the doorbell case after a master reset at the end of the
  cases, and the device programs after the programs. `--not-run-case`
  replaces `--scope-case` and `--scope-as-normal`; the identifiers of
  decision 50 are gone. With `--quick`, pass `step` leaves the device
  programs out: the CTY program alone has about 25 000 microcycles, and
  in step mode each is a CTRL.STEP with the read of the state.
- `ks10-pl lockstep IMAGE... [--load-cram FILE] [--period N] [--switches
  LH,RH] [--build HEX] [--sim TB]` (`diag.rs`). `cosim-lock-prep` of the
  Makefile writes the images into `build/tb/ks10/lockstep/`.
- Before each image, the guest memory goes to 0 on both sides. Decision
  56 lists the start of `tb_ks10 --diag`, which starts with the memory
  of the fill 0. Without the clear, PASCNT of DSKAA stays in memory, and
  DSKAB passes at once **[measured]** 2026-12-02 (`ks10-pl dry-run
  lockstep` on DSKAA to DSKAH: DSKAB "passes" after 1000 microcycles).
- `FakeKs10` models version 6: the device stops from its own registers,
  the writes in a wait, the signature at a wait, and the faults `Cause`
  and `DeviceStop`. At a device stop, `GUEST` shows the words 32, 33 and
  35 as they were before the devices of its model wrote them.
- `make cross` failed in a test of `ks10-capi` from step R2e1: a cast of
  `c_char` to `u8` is a cast to the same type on armv7. The test now
  takes the byte with `to_ne_bytes`.

**Results** **[measured]** 2026-12-02 and 2026-12-03. The rows of the
logic part ran on its commit; the other rows ran on the commit of the
PS part (the row `make cross` on the commit with the fix of
`ks10-capi`).

- `make formal MODULE=ks10_regs`: prove PASS and cover PASS, on the
  commit of the logic part and again on the commit of the PS part.
- The selftest of `tb_ks10_sys`: 506 checks in each of the 6 builds and
  both seeds.
- Mutants of the new lines of `ks10_regs` (`tb/mutate.py` with the
  selftest in place of the session, and the proof on the survivors): 152
  mutants, 137 killed (135 by the selftest, 2 by the proof), 15 survive.
  These counts come from the selftest before its last 48 lines of checks
  (TICK, RUN, STEP and the state ports in a write wait), on the same RTL;
  they are a lower bound. The survivors:
  - the initial values of the three staging registers and a shift by 0
    (4): equivalent, because no register shows them;
  - the initial values of the four hold registers of the 64-bit values
    (4): a read of a `_HI` register before the read of its `_LO`
    register shows them, and the selftest did not read it. The selftest
    now reads each `_HI` register after the configuration, and kills
    each of the four (below);
  - two staging enables (5), which only the order of the two writes of a
    word hides;
  - a debug output (1), whose mutant weakens the proof and not the
    design;
  - a line of step R2d (1) that the reset of the testbench masks at
    power on.

  Of 21 hand mutants of lines with no
  operator (the wiring of `ks10_sys`, `ks10_sig`, `ks10_regs`), 20 are
  killed. The survivor is the latch of `STOP_TIME_HI`: it needs 2^32 ns
  to pass during a read. The mutant of `ks10_sys` differs only in the
  corner of a PL reset. 26 property mutants (BMC to depth 24): each new
  property fails on a mutant of the line that it guards.
- `make cosim-long` ran on the RTL of the logic part, before the commit
  added the last 48 lines of the selftest of `tb_ks10_sys`, which
  `cosim-long` does not use: its logs in `build/tb/ks10/long/` give 29
  jobs with exit status 0 and no SKIPPED. The ITS boot reaches IN OPERATION after
  15 893 175 instructions and 126 122 504 microcycles, as in step R2e2.
  The counts of the mutants above come from the result files of the
  logic part; they did not run again.
- `make cosim`: each line of `tb_ks10` is that of step R2e2, apart from
  the times (152 lines). `cosim-sys-quick` passes in each of the 6
  builds: the fast pass 427 equal; the quick step pass 61 equal; the
  quick sessions after the load of the control RAM and with 5 wait
  clocks 125 equal; the NOT RUN session ends as NOT RUN with exit status
  1. The lockstep session of DSKAA passes in 7.8 s. `make cosim` took
  1339 s.
- `make cosim-diag`: the counts of step R2e2 ([`verification.md`](../../../docs/verification.md)).
- `make -j verify` with the disk: pass.
- `make cross`: pass; the session tests of `ks10-pl` take 377 s under
  qemu-arm.
- `make cosim-sys` took 2784 s. In each of the 6 builds, the full
  sessions with 0 and 5 wait clocks and after the load of the control
  RAM give 854 equal, each in 115 s to 135 s; the quick NOT RUN session
  gives 54 equal and 1 NOT RUN, with exit status 1, in 9 s. The
  lockstep sessions on the build with 3 clocks and the fill 0: DSKAA to
  DSKAH on ITS pass in 49.5 s; DSKAA to DSKAH, DSKEC and DSKEA on V117
  pass in 575.4 s (DSKEC 142.4 s, DSKEA 382.7 s;
  [`verification.md`](../../../docs/verification.md), "DEC diagnostics on the core in
  the PL", has the counts).
- `make cosim-sys-quick` alone took 403 s, above the 4 min of the plan.
  Its 25 sessions of `ks10-pl` took 358.6 s in sum; before the step its
  30 sessions took 437 s in sum (the log of `make cosim` before the step).
  Each of the 6 builds has its selftest, the fast session (3 s) and three
  quick sessions of about 19 s each. The lockstep session of DSKAA adds
  8 s.
- The expected texts do not depend on the timing of the AXI master: with
  `--seed 2` of `tb_ks10_sys` (the delays of VALID and READY), the full
  session with 3 clocks and the fill 0 and the lockstep session on ITS
  give the texts of `make cosim-sys`, byte for byte.
- The optional board sessions on the model of the block (`ks10-pl
  dry-run lockstep --load-cram V117.mem`): DSKAI under SUBSM passes
  ("END PASS 64.", 39 558 000 microcycles). DSKDA with the right half 014000 passes ("END PASS 1.", 22 383 988
  instructions, 160 272 000 microcycles).
- `tests/lockstep.rs` runs `lockstep` on `FakeKs10` with two small
  images: a program that counts PASCNT, then a program that halts at
  once. The second must fail with the halt. With the clear of the guest
  memory removed, it passes with the PASCNT of the first, and the test
  fails.

The texts of `make cosim-sys` are the expected texts of the board
sessions, and they change in this step:

- Each session of `cases` has the lines "equal [master reset]" and
  "equal [WRAPR doorbell]" after the cases, and one line for each device
  program after the programs.
- Each pass has a second line with its stops for the PS by kind. The
  counts of the pass line change: the full sessions run 427 items in
  each pass in place of 422, with 118 164 microcycles after pass `step`
  in place of 63 718.
- `RUN_CLOCKS` changes: the device stops wait, and the device programs
  have long loops with memory cycles (4.902 clocks for each microcycle
  in the fast pass at 3 clocks and fill 0, before 4.242).
- The file `-doorbell.txt` is gone; `-notrun.txt` is the text of the NOT
  RUN session. `sys-lockstep-its.txt` and `sys-lockstep-v117.txt` are
  new.

The speed of "c N" **[measured]** 2026-12-02, Verilator model with 3
clocks and the fill 0: the fast pass of `cases` (427 items, 117 522
microcycles, with the device stops) takes 2.8 s; M19 gives 9.4 s for
the fast pass of 415 cases (55 827 microcycles) with a read of `STATUS`
for each round trip of the pipe. Pass `step` of the full session takes
114 s. The lockstep session on ITS (`make cosim-sys` on the fix commit
below, 2026-12-03) compares 4.90 M microcycles in 48.8 s, about 100 000
microcycles in each second, with the model on the same host. DSKEC on
V117 takes 140.0 s for 18.14 M microcycles.

The checks find a fault of the PS or of the core **[measured]**
2026-12-02:

- Unit tests on `FakeKs10` (`tests/session.rs`): a core that does not
  stop at its device stops (the fault `DeviceStop`) fails the doorbell
  case, the CTY program and the CH11 program, in both passes; a wrong
  CAUSE fails; a PS that writes `BUS_REQ`, `DEADLINE` and `CTY_WATCH`
  after `DEV_REPLY` fails the CTY program in pass `fast`. In pass `step`
  the order does not show: the step ends at `DEV_REPLY`.
- On the Verilator model, a `ks10_regs` without the doorbell term of
  `dev_stop` fails the doorbell case ("the PS predicts a DOORBELL stop
  (t0 52200 ns, DEADLINE 1000000 ns), the core does not stop") and
  DSKEC on V117 under `lockstep` at microcycle 5322. The DZ poll of 1
  ms hides the missing doorbell from the effect check (decision 46),
  and the prediction finds it.
- On the Verilator model, a `ks10-pl` that writes `DEV_REPLY` before the
  device registers fails the CTY program and DSKAA under `lockstep`:
  "STATUS.BAD_WRITE at the stop DEADLINE".

Timing and bitstreams **[measured]** 2026-12-03: `make synth-ks10` with
3 clocks on the fix commit below, with no changes in the tree. `BUILD`
is b5ac61c4 in both bitstreams.

| CYCLE_CLOCKS, fill | Setup slack (TNS) | Hold slack | Worst path | Slice LUTs | Slice registers |
|---|---|---|---|---|---|
| 3, 0 | +0.382 ns (0 ns) | +0.033 ns | `regs/ra[5]` to `regs/rmux[26]`, one clock, 9.518 ns, 8 levels | 6256 | 2024 |
| 3, a5a5a5a5a5 | +0.522 ns (0 ns) | +0.035 ns | `regs/wa_q[1]` to the trace memory of `sig`, one clock, 9.063 ns, 8 levels | 6272 | 2025 |

- Step R2d had +0.485 ns and +0.624 ns. The worst path is now a path of
  the register block: version 6 makes its read multiplexer and its write
  decode larger. A build of the same RTL on the commit of the logic part
  gave +0.245 ns and +0.348 ns; the place and route differs from build
  to build.
- The worst path from the core into the register block and the
  signature (`paths_ps.rpt`) has +1.335 ns (fill 0, from
  `o_dev_doorbell` into the trace memory) and +1.528 ns (fill
  a5a5a5a5a5, from `i_bus/cmd_wait`). So the three new paths of one
  clock (the decode of the master reset into `sig_latches`, `reply_hold`
  into BVALID, and `sample` into `ks10_sig`) meet timing.
- The cells that load outside the clock enable of a microcycle need no
  new exception in these builds. A report of the routed design gives the
  paths into and out of each. `req_dev`, APR flag 31 and `watch_pending`
  are in STATE of `fpga/ks10/build.tcl`. Their inputs from the register
  block (`BUS_REQ`, INT10, `CTY_WATCH`, the reply, the master reset)
  have one clock, with at least +3.0 ns of setup slack in both builds.
  `dev_done`, `due_q` (with the compare of 64 bits of `stop_time` and
  `DEADLINE`) and `stop_time` are in the sequencer, outside STATE, and
  all their paths have one clock. The new cells of `ks10_regs`
  (`dev_wait`, `resume_q`, `DEADLINE`, `BUS_REQ`, `CTY_WATCH`, the
  reply registers, the latch of `STOP_TIME_HI` and CAUSE) have one
  clock. Of all these paths and the paths into the signature, the worst
  setup slack is +0.420 ns (fill 0) and +0.522 ns (fill a5a5a5a5a5),
  into the trace memory, and the worst hold slack +0.045 ns and +0.127
  ns.
- Open item of the timing: some paths that leave STATE, pass through the
  register block and end in STATE have the multicycle exception of
  decision 13, but one clock in function. Examples: `o_dev_doorbell`,
  `watch_pending` and NICOND into `dev_stop`, and from there into the
  write enables of the ports of the state and into the master reset.
  These paths matter only in the clock that finds a device stop with
  RUNNING 0, which is the corner of a PL reset; the same holds for
  `cmd_wait` since step R2d. In both builds, each such path has a
  setup slack of at least +20.403 ns of its 30 ns. The worst is
  `o_dev_doorbell` to the write enable of the RAM file, with a data path
  of 8.591 ns. So each would also meet one clock by about +0.4 ns (fill
  0) and +1.2 ns (fill a5a5a5a5a5) **[estimate]** (the slack minus the
  20 ns of the exception). The constraints do not guarantee this in a
  later build.
- The bitstreams for the board:
  `build/fpga/ks10-c3-f0000000000/ks10-c3-f0000000000.bit` and
  `build/fpga/ks10-c3-fa5a5a5a5a5/ks10-c3-fa5a5a5a5a5.bit`, `BUILD`
  b5ac61c4.

Fixes after a review **[measured]** 2026-12-03:

- The selftest of `tb_ks10_sys` reads `STOP_TIME_HI`,
  `INSTRUCTIONS_HI`, `MICROCYCLES_HI` and `RUN_CLOCKS_HI` after the
  configuration, before any read of a `_LO` register: each reads its
  reset value 0. The four mutants of the initial values of the hold
  registers (`'0` to `'1`) pass the selftest without this check (506
  checks) and fail with it ("STOP_TIME_HI 0 after the configuration",
  and the same for the other three), on the build with 3 clocks and the
  fill 0. The selftest now has 510 checks.
- The proof of `ks10_regs` has a cover statement for each antecedent of
  P11c and P11d: STOP and HALT_NOW in the clock that decides a device
  stop, CTRL.RUN or CTRL.STEP in `DEV_WAIT` and in an I/O wait, and a
  write of a port of the state (`CSL`) in `DEV_WAIT`, in a read wait and
  in a write wait. The cover task reaches 44 of 44 cover statements.
  The load of E167 at a master reset in a read wait is in `ks10_apr`,
  outside this proof; two hand mutants of `ks10_sys` show that the
  selftest checks it.

The rows on the fix commit (b5ac61c4) **[measured]** 2026-12-03:

- `make gen`: no file changes. `make check`: pass, 0 SKIPPED.
- `make -j verify` with the disk: pass, 0 SKIPPED.
- `make cosim`: pass. The 152 lines of `tb_ks10` are those of step R2e2,
  apart from the times. The selftest of `tb_ks10_sys` has 510 checks in
  each of the 6 builds and both seeds. `cosim-sys-quick` and its
  lockstep session of DSKAA pass.
- `make cosim-diag` with the disk: 35 programs pass.
- `make formal MODULE=ks10_regs`: prove PASS, cover PASS (44 of 44).
- `make cosim-sys`: pass in 2683 s. The 26 expected texts are the same,
  byte for byte, as on the commit of the PS part. The full sessions take
  111 s to 114 s, and the NOT RUN sessions 9 s. The lockstep session on
  ITS takes 48.8 s, and the session on V117 561.5 s (DSKEC 140.0 s,
  DSKEA 372.2 s).
- `make cross`: pass.
- `make cosim-long` with the disk: 29 jobs, 0 fail, 0 SKIPPED. The ITS
  boot reaches IN OPERATION after 15 893 175 instructions and
  126 122 504 microcycles, as in step R2e2.

**On the board** **[measured]** 2026-12-03: the PYNQ-Z2, the bitstreams
of `make synth-ks10` with 3 clocks from b5ac61c (`BUILD` b5ac61c4, fill
0 and fill a5a5a5a5a5), `ks10-pl` of `make cross` on the same tree, the
images and `V117.mem` of `build/tb/ks10/lockstep/`, and the procedure of
[`pl-core.md`](pl-core.md), "Step R1c". The bitstream loaded again
through JTAG before each session. Each session with an expected text
gave the expected exit status, and its standard output was equal to the
text of `make cosim-sys`:

| Session | Fill 0 | Fill a5a5a5a5a5 |
|---|---|---|
| `info` | VERSION 6, `BUILD` b5ac61c4, FRESH 1, DEV_WAIT 0 | The same |
| `cases` | 854 equal, 0 differ, 0 not run | 854 equal |
| `cases --mem-wait 5` | 854 equal | 854 equal |
| `cases --load-cram` | 854 equal | 854 equal |
| `cases --quick --not-run-case` | Exit status 1: 54 equal, 1 not run | The same |
| `lockstep` DSKAA to DSKAH on ITS | 8 pass, in 90.8 s | — |
| `lockstep` DSKAA to DSKAH, DSKEC and DSKEA on V117 | 10 pass, in 1350.5 s | — |

- In the pass `fast` of each `cases` session, the 117 522 microcycles
  took 576 107 clocks: 4.902 clocks for each microcycle. The PS served
  30 I/O stops, 2 DOORBELL stops and 8 DEADLINE stops. A full `cases`
  session takes 19.8 s: 17.2 s for the pass `step` and 2.3 s for the
  pass `fast`.
- The session on V117 is the only board session with CTY stops: 8 in
  DSKEC and 8 in DSKEA. So it is the check of `CTY_WATCH` on the board.
- The lockstep mode on the board compares about 54 600 microcycles in
  each second: DSKEC (18 143 000 microcycles) took 331.7 s, and DSKEA
  (50 634 000 microcycles) 928.2 s. The model on the A9 sets this rate.
  The same sessions on the Verilator model took 140.0 s and 372.2 s.
- The optional session DSKAI on V117 passed with "END PASS 64." after
  39 558 000 microcycles, in 726.5 s (exit status 0).
- The optional session DSKDA on V117, with INHBLT and INHNXM (014000),
  passed with "END PASS 1." after 160 272 000 microcycles, in 2978.2 s
  (exit status 0). The PS served 5373 I/O stops, 804 DOORBELL stops,
  7218 DEADLINE stops and 13 CTY stops.

## Step R2f

Step R2f builds decisions 62 to 70 of [`pl-core.md`](pl-core.md): the
registers of the time base in register map version 7. This section has
the measurements that the decisions use. A decision cites a row by its
label and this section, for example M5 of "Step R2f"; the labels of
"Step R2e" are other rows.

### Design measurements

**[measured]** 2026-12-03, on builds of `ks10-pl` from the tree at
b806f95 with a patch for these runs only (`cargo build --locked
--release -p ks10-pl`). The programs of the methods are not in the
repository:

- **Increment.** The patch gives both models of `ks10-pl dry-run
  lockstep` an increment from the environment: the model of the
  session and the model in `FakeKs10`. "From power on": both models
  have the increment from their creation. "After the power-up": both
  models change with `set_ucycle_ns` at the master reset of the first
  image; no microcycle runs between the end of the power-up and that
  point. The second form is the form of `lockstep --ucycle-ns` of
  decision 68. A third setting changes the increment of the fake
  without the scale of the remainders, as a core whose PS does not
  write the counters. Without a setting, the program behaves as the
  program of b806f95.
- **Tick variants.** Two more patches of the same program for `ks10-pl
  dry-run` (the `cases` sessions): the session and the fake write the
  MSEC counter just before its carry in place of CTRL.TICK, and count
  the writes; or neither side gives a tick.
- **Images.** The files of `build/tb/ks10/lockstep/` that `make
  cosim-sys` writes: DSKEC under SUBSM with `--load-cram V117.mem`, and
  DSKAA alone on the ITS microcode.
- **Reruns.** A second build from `git archive b806f95` with each patch
  gave the same numbers and texts, digit for digit, for M1, M4, M5 (both
  runs, exit status 1 each), M6, M7 and M7b. The rows of M3 other than
  40 ns and 1000/3 ns, M2 and M10 did not run again.

| # | Quantity | Value | Method |
|---|---|---|---|
| M1 | DSKEC on V117 at 40 ns, one image | Pass: 2 729 556 instructions, 18 143 000 microcycles, equal at 18 142 LIMIT stops. Stops for the PS: I/O 1, DOORBELL 345, DEADLINE 1079, CTY 8 | Increment, 40 ns from power on |
| M2 | The check of the method: DSKAA to DSKAH and DSKEC on V117, no setting | The lines of DSKAH and DSKEC equal those of `sys-lockstep-v117.txt` of step R2e3: DSKEC 2 729 556 instructions, 18 143 000 microcycles, DEADLINE 1080. One image alone gives DEADLINE 1079 (M1), because the start time differs | Increment, no setting |
| M3 | DSKEC on V117 with the increment from power on | The first table below | Increment, from power on |
| M4 | DSKEC on V117 with the increment after the power-up | The second table below. At 1000/3 ns: Q 333, R 1, D 3, A 1, B 11 000, M 30 000; the MSEC remainder 1240 of 10 000 becomes 3720 of 30 000. At 250 ns: Q 250, R 0, D 1, A 1, B 250, M 10 000; the remainder stays 1240 | Increment, after the power-up |
| M5 | A fake that changes its increment without the scale, at 1000/3 ns after the power-up | DSKEC on V117: "DIFFER … microcycle 36629 upc 0117: at the stop DEADLINE: SIGNATURE model 5ffa38ee core fc76597f", exit status 1. DSKAA on ITS: "DIFFER … microcycle 39633 upc 0077 … SIGNATURE", exit status 1 | Increment, third setting |
| M6 | DSKAA on the ITS microcode | At 1000/3 ns after the power-up: pass, 109 150 instructions, 634 000 microcycles, DEADLINE 211. Without a setting: 109 141 instructions, 628 000 microcycles, DEADLINE 25, the line of `sys-lockstep-its.txt` | Increment |
| M7 | CTRL.TICK in `cases`, replaced by a write of the MSEC counter just before its carry | 832 uses in a full session (both passes) for each fill. The texts of the program of b806f95 and of the variant are equal for each fill: 854 equal; pass `fast` MICROCYCLES 235 686, INSTRUCTIONS 26 872, stops I/O 30, DOORBELL 2, DEADLINE 8, CTY 0. Not measured: the texts of the variant on the Verilator model | Tick variants, `ks10-pl dry-run --fill 0` and `--fill a5a5a5a5a5` |
| M7b | The cases with no tick on either side | Fill 0: the text equals that of b806f95. Fill a5a5a5a5a5: the pass `step` compares 110 492 microcycles in place of 110 460, MICROCYCLES 118 196 in place of 118 164, and RUN_CLOCKS of the fake 470 216 in place of 470 088; the pass `fast` gives MICROCYCLES 235 718 in place of 235 686 and adds no other microcycle. INSTRUCTIONS do not change | Tick variants |
| M8 | The sources of decision 66 (reads, not runs) | `Machine::console_reset` (`emu/ks10-core-uop/src/machine.rs`) calls `millisecond()` after the run to the halt loop and before it sets 1 MSEC EN. `boot::Processor::master_reset` calls `console_reset`. `session.rs` writes the console bits 2 (`actions`) and 3 (the programs) only | Reads |
| M9 | The times of step R2e3, and the cost of an increment | DSKEC on V117 (18 143 000 microcycles): 140.0 s on the Verilator model and 331.7 s on the board ("Step R2e3"), 129 600 and 54 700 microcycles in each second. The host times of the reruns: 17.9 s for 10 658 000 microcycles at 1000/3 ns and 29.5 s for 18 143 000 at 40 ns, 3 % more time for each microcycle at 1000/3 ns | The logs of `make cosim-sys` and of the board; host times of the dry-run |
| M10 | DSKAA on the ITS microcode at 70 000 ns from power on | "FAIL [DSKAA] no instruction in 10000000 microcycles, at microcycle 10001285" | Increment, from power on |

M3, DSKEC on V117 with the increment from power on:

| `ucycle_ns` | Result | Instructions | Microcycles | DOORBELL | DEADLINE | CTY | I/O |
|---|---|---|---|---|---|---|---|
| 10/3 | Pass | 23 000 994 | 112 733 000 | 345 | 730 | 8 | 1 |
| 10 | Pass | 8 257 914 | 43 934 000 | 344 | 794 | 8 | 1 |
| 40 | Pass | 2 729 556 | 18 143 000 | 345 | 1079 | 8 | 1 |
| 160 | Pass | 1 346 723 | 11 728 000 | 345 | 2215 | 8 | 1 |
| 250 | Pass | 1 181 319 | 10 980 000 | 344 | 3065 | 8 | 1 |
| 1000/3 | Pass | 1 107 148 | 10 657 000 | 345 | 3819 | 8 | 1 |
| 1000 | Pass | 959 614 | 10 155 000 | 345 | 10 084 | 8 | 1 |
| 10 000, 30 000, 50 000 | Fail: "UNEXPECTED TIME TO SCAN CHAIN" | | | | | | |
| 70 000, 100 000, 999 024 | Fail: no instruction in 10 000 000 microcycles | | | | | | |

At 10 000 ns, DSKEC prints at PC 031740 "ERROR IN KS10 KL-PAGING TEST -
INDIRECT PAGE POINTER CHAIN" with CORRECT 777777 770000 and ACTUAL
000000 034423, then "UNEXPECTED TIME TO SCAN CHAIN" and "END PASS 1.".

M4, DSKEC on V117 with the increment after the power-up:

| `ucycle_ns` | Instructions | Microcycles | DOORBELL | DEADLINE | CTY | I/O | Counters at the change |
|---|---|---|---|---|---|---|---|
| 1000/3 | 1 107 220 | 10 658 000 | 345 | 3821 | 8 | 1 | `TIME` 25 640 ns, remainder 0; MSEC 105, remainder 1240 of 10 000, scaled to 3720 of 30 000 |
| 250 | 1 181 420 | 10 980 000 | 345 | 3065 | 8 | 1 | MSEC remainder 1240 of 10 000, unchanged |

Each run of M4 passes with "END PASS 1.". The session of M4 at 1000/3 ns
has 10 657 LIMIT stops.

- The device time of a run is its microcycles × the increment: about
  0.38 s at 10/3 ns, 0.73 s at 40 ns, 3.55 s at 1000/3 ns and 10.2 s at
  1000 ns. At small increments the waits for the CTY set it: 345
  characters with `OUTPUT_DELAY` of 1 000 000 ns each
  (`ks10_machine::console`) are about 0.35 s. At large increments the
  microcycles approach about 10 000 000, and the device time grows with
  the increment **[estimate]** (basis: the table of M3).
- The DEADLINE stops grow with the device time: 1079 at 0.73 s, 3819 at
  3.55 s and 10 084 at 10.2 s. The DZ poll of 1 ms gives most of them
  **[estimate]** (basis: the ratio, about 1 stop for each 1 ms).
- The DOORBELL and CTY counts change little (344 or 345, and 8): they
  follow the text of the program.

**[estimate]** M9a, the time of the new session. At the rates of M9,
10 658 000 microcycles take about 82 s on the Verilator model and 195 s
on the board; with 3 % more time for each microcycle, about 85 s and
200 s. The second lockstep run of DSKAA in `cosim-sys-quick` (634 000
microcycles) takes about 5 s on the Verilator model.

### Results

Step R2f is done: on the Verilator model, in `make cosim-long`, in
`make synth-ks10` and on the board ("On the board" below). The step has
a logic part, a PS part and the fixes of a review.

The logic part (commit b64ec21):

- Register map version 7 (decisions 62 and 63): `TICK_MODE` at 0x01C,
  the counters `MSEC`, `MSEC_REM`, `TIME_REM`, `TIME_LO` and `TIME_HI`
  at 0x104 to 0x114, and the increments `INC_Q`, `INC_RD`, `INC_A`,
  `INC_B` and `INC_M` at 0x118 to 0x128. The reset values are the
  increments of 40 ns. A unit test of `ks10-pl` compares them with
  `Increment::default()`.
- `ks10_regs` has the registers, the four staging registers and the
  store `time_we`. Each `_LO` read has its own case for its hold
  register, so a read of `TIME_LO` keeps the hold register of
  `STOP_TIME`. The staging registers are 0 after the configuration.
- `ks10_sys` connects the counters of the core to the register block
  and the store to the core. `DONT_TOUCH` is gone from `ks10_sys` and
  `ks10_time` (decision 67). The set `time_from` of
  `fpga/ks10/build.tcl` names the new registers.
- The proof of `ks10_regs` has P13 (a) to (f), P8 for each 64-bit value
  with a hold register, and `time_we` in P1, P2, P9 and P11d.
- The selftest of `tb_ks10_sys` has steps 1 to 9 of "Verification",
  "The time base registers", with a fourth fixed increment, 243 +
  1/65 535 ns (bit 29 of `INC_B`).

The PS part (commit f107c53, decision 68):

- `PlCore` has `tick_mode`, `set_tick_mode`, `counters` (5 reads),
  `time_base` (10 reads), `set_increment`, `set_counters` (`TIME_HI`
  last) and `change_increment`. `ks10-pl info` prints `TICK_MODE`, the
  increment and the counters.
- `cases` and `lockstep` read `TICK_MODE`, the increments and the
  counters back after the power on. `check_state` compares the four
  counters; `lockstep` also compares them at each LIMIT stop. With
  `--ucycle-ns X`, `lockstep` changes both sides after the power-up and
  prints one line with the counters before and after the change.
- `FakeKs10` has the 11 registers with the write rules of decision 63,
  the staging registers, the fault targets of the four counters, and
  `time_differ`.
- `make cosim-sys-quick` runs the lockstep session of DSKAA on the ITS
  microcode at 40 ns and at 1000/3 ns. `make cosim-sys` adds the
  session `sys-lockstep-v117-u333.txt`.

**[measured]** 2026-12-03, the logic part. Each row ran on the tree of
b64ec21; the hash of the diff was the same before and after the runs.

| Row | Result |
|---|---|
| `make gen` | No change |
| `make check` | Pass, 0 SKIPPED |
| `make formal MODULE=ks10_regs` | Prove: pass in 203 s (limit 600 s). Cover: pass, 66 of 66 |
| `make cosim` | Pass, 1267 s |
| `make cosim-sys` | Pass, 2949 s. The 26 texts are byte for byte those of step R2e3 |

- Property mutants: 29 mutants of `ks10_regs` each fail the proof, 26
  in the bounded check to depth 24 and 3 in the prove. One is the latch
  of version 6 with no case for `TIME_LO`.
- Two mutants of the lost-write term of `ks10_regs` set `BAD_WRITE` at
  each accepted write of a time base register, or at each accepted
  write of an increment. The proof of b64ec21 passes with each of them.
  The second direction of P13 (d), which the fixes of the review add,
  fails with each of them at step 5.
- `make mutate MODULE=ks10_regs` with `MATCH` on the new lines (74
  candidates, `MUTANTS=74`): 69 killed and 5 lived. The 5 ran again on
  the final tree as hand mutants. The 4 initial values of the staging
  registers are now killed by the check "a store of `TIME_HI` alone
  after the configuration". The shift by 0 of `INC_RD.R` is equal to
  the original.
- `make mutate MODULE=ks10_time` (2 candidates): 2 killed. `ks10_sys`
  has no candidate with an operator.
- Hand mutants for the lines with no operator: 28 of `ks10_regs` and 9
  of the connections of `ks10_sys`, each killed. Eight more hand
  mutants of the read multiplexer, for the lines of `MSEC_REM`,
  `INC_Q`, `INC_A` and `INC_M`, are each killed by the selftest:
  `MSEC_REM` reads 0; `MSEC_REM` loses bit 29; `INC_Q` reads its reset
  value; `INC_Q` loses bit 19; `INC_A` reads `INC_Q`; `INC_A` loses bit
  11; `INC_M` reads `INC_B`; `INC_M` loses bit 29. P13 (f) also proves
  these reads.
- An early synthesis with 3 clocks and the fill 0 (`fpga/ks10/build.sh`),
  from the uncommitted tree of the logic part, not a bitstream for the
  board: WNS +0.712 ns (step R2e3: +0.382 ns), WHS +0.033 ns. `paths_time.rpt` has 10 paths, each
  from `i_time`. The builds of `make synth-ks10` are in "Fixes after a
  review".

**[measured]** 2026-12-03, the PS part. Each row ran on the tree of
f107c53, one after the other:

| Row | Result |
|---|---|
| `make gen` | No change |
| `make check` | Pass, 0 SKIPPED, 61 s |
| `make cross` | Pass, 477 s |
| `make -j verify KS10_ITS_DISK=<rp0.dsk>` | Pass, 0 SKIPPED, 204 s |
| `make cosim` | Pass, 1244 s |
| `make cosim-sys` | Pass, 3002 s. The 26 texts of step R2e3 are byte for byte equal. The new text is `sys-lockstep-v117-u333.txt` |
| `make cosim-diag KS10_ITS_DISK=<rp0.dsk>` | Pass, 770 s: 35 programs, DSKAA to DSKAH on ITS, and DSKAA to DSKAH and DSKEC on V117, V123 and V130 |
| `make formal MODULE=ks10_regs` | Prove: pass in 208 s (limit 600 s). Cover: pass, 66 of 66 |

- The lockstep sessions of `cosim-sys-quick` on the build with 3 clocks
  and the fill 0: DSKAA on ITS at 40 ns, 109 141 instructions and
  628 000 microcycles, DEADLINE 25 (7.5 s); at 1000/3 ns, 109 150
  instructions and 634 000 microcycles, DEADLINE 211 (6.6 s). The
  change line: `TIME` 25 680 ns, MSEC 151 (octal), `MSEC_REM` 2880 of
  10 000 to 8640 of 30 000. These are the numbers of M6.
- The new session of `make cosim-sys`, DSKEC under SUBSM on V117 at
  1000/3 ns (decision 69): "END PASS 1.", 1 107 220 instructions,
  10 658 000 microcycles, equal at 10 657 LIMIT stops; stops for the PS:
  I/O 1, DOORBELL 345, DEADLINE 3821, CTY 8. These are the numbers of
  M4. The session takes 88.0 s, DSKEC 86.0 s: about 123 900 microcycles
  in each second (the estimate M9a: 85 s). The text is the text of
  `ks10-pl dry-run lockstep` with the same options, byte for byte. In
  the same run the ITS session takes 51.6 s and the V117 session 603.9
  s.
- The tests of `tests/session.rs` for the time base, on `FakeKs10`: a
  change to 1000/3 ns passes; a driver without the writes of the
  counters, or of the increments, differs at the read after the change;
  two changes, 1000/3 ns and then 2000/7 ns, give the counters that
  the test computes by hand (`TIME_REM` 1 of 3 becomes 2 of 7); a fault
  of each counter differs in pass `fast` and at a LIMIT stop; and a
  wrong `TICK_MODE`, increment or counter at power on differs.
- The records do not identify the tree of the first run of the mutants
  and the dry-run below. It is the tree of f107c53, or that tree
  without two changes of comments in `lib.rs` and `regs.rs`. Each of 12 hand
  mutants of the driver and the session fails at least one of these
  tests: no store after the change; no write of `TIME_REM`;
  `TIME_HI` before `TIME_LO`; no scale; `TIME_REM` scaled with a wrong
  denominator; no compare in `check_state`; none at the LIMIT stops;
  no read-back in `cases` or in `lockstep`; no read after the change;
  no `MSEC_REM` in the compare; no check of A, B and M. The wrong
  denominator fails only the test with two changes.
- `ks10-pl dry-run lockstep`, the session model against `FakeKs10`,
  gives the texts `sys-lockstep-its.txt` and `sys-lockstep-v117.txt` of
  step R2e3 byte for byte at 40 ns.

Fixes after a review **[measured]** 2026-12-03:

- P13 (d) now has both directions of decision 70: an accepted write of
  a time base register leaves a `BAD_WRITE` of 0 at 0. The two mutants
  of the lost-write term above fail the new assertion. The cover task
  has a cover of an accepted write with `BAD_WRITE` 0.
- The 12 hand mutants of the driver and the session ran again on the
  fix commit b67a0b3: each fails the same tests as in the first run.
  On the same tree, `ks10-pl dry-run lockstep` gives the five texts of
  the first run byte for byte. These are the ITS and V117 sessions at
  40 ns, DSKEC on V117 at 1000/3 ns, and DSKAA at 40 ns and at 1000/3
  ns.

The rows on the fix commit (b67a0b3), one after the other, each on the
clean tree of that commit **[measured]** 2026-12-03:

| Row | Result |
|---|---|
| `make gen` | No change |
| `make check` | Pass, 0 SKIPPED, 63 s |
| `make -j verify KS10_ITS_DISK=<rp0.dsk>` | Pass, 0 SKIPPED, 261 s. The ITS boot reaches IN OPERATION |
| `make cosim` | Pass, 1347 s. `cosim-sys-quick` gives the lines of DSKAA at 40 ns and at 1000/3 ns of the PS part |
| `make cosim-diag KS10_ITS_DISK=<rp0.dsk>` | Pass, 892 s: 35 programs |
| `make formal MODULE=ks10_regs` | Prove: pass in 250 s (limit 600 s). Cover: pass, 67 of 67 |
| `make cosim-sys` | Pass, 3120 s. The 26 texts of step R2e3 and `sys-lockstep-v117-u333.txt` of the PS part are byte for byte equal |
| `make cross` | Pass, 479 s |
| `make -j8 cosim-long KS10_ITS_DISK=<rp0.dsk>` | Pass, 4209 s: 29 jobs, 0 fail, 0 SKIPPED |

- `make cosim-sys`: the ITS session takes 50.5 s, the V117 session
  580.8 s, and the session at 1000/3 ns 85.6 s (DSKEC 83.7 s).
- `make cosim-long`: the ITS boot reaches IN OPERATION after
  15 893 175 instructions and 126 122 504 microcycles, as in step R2e2,
  at 205 348 microcycles in each second. DSKDA on V117 takes 4199.7 s.

`make synth-ks10` on b67a0b3, `KS10_SYNTH_CLOCKS` 3 and then 2, each
with both fills **[measured]** 2026-12-03 (`timing.rpt`,
`paths_ps.rpt` and `paths_time.rpt` of each build):

| CYCLE_CLOCKS, fill | Setup slack (TNS) | Hold slack | Worst path | Into the PS side | From the time base |
|---|---|---|---|---|---|
| 3, 0 | +0.223 ns (0) | +0.020 ns | `wa_q` to the trace memory, 9.43 ns, 8 levels | +0.680 ns | +0.684 ns |
| 3, a5a5a5a5a5 | +0.165 ns (0) | +0.034 ns | `wa_q` to the trace memory, 9.56 ns, 9 levels | +0.851 ns | +0.459 ns |
| 2, 0 | −1.397 ns (−98.362 ns, 405 endpoints) | +0.035 ns | Core path, 20.66 ns | −0.226 ns | +0.319 ns |
| 2, a5a5a5a5a5 | −0.919 ns (−57.221 ns, 427 endpoints) | +0.091 ns | Core path, 20.34 ns | +0.248 ns | +0.171 ns |

- With 3 clocks, both builds meet timing. The worst path has one clock.
  It runs from the write address of the register block through the
  decode of CTRL and the master reset into `sig_latches`, the signature
  and the trace memory. Step R2e3 had +0.382 ns and +0.522 ns. The
  early synthesis of the logic part, from its uncommitted tree, had
  +0.712 ns. The place and route differs from build to build.
- With 2 clocks, both builds miss timing, as in the earlier steps. The
  worst path is the core path from the control RAM to the address of
  the control RAM. The build with the fill 0 also misses one clock into
  the trace memory (`paths_ps.rpt`, from `cmd_wait`). The builds with 2
  clocks have no bitstream.
- The set `time_from` of `fpga/ks10/build.tcl` has 339 cells, 216 of
  them in `sys/regs`, in each build. Its 10 worst paths in
  `paths_time.rpt` each start in `i_time`. The worst ends in
  `i_apr/one_ms`, and the other 9 end in `i_time`. These paths have no
  exception, so the setup slack of the build covers them.
- The bitstreams for the board:
  `build/fpga/ks10-c3-f0000000000/ks10-c3-f0000000000.bit` and
  `build/fpga/ks10-c3-fa5a5a5a5a5/ks10-c3-fa5a5a5a5a5.bit`, `BUILD`
  b67a0b34.

**On the board** **[measured]** 2026-12-03: the PYNQ-Z2, the bitstreams
above (`BUILD` b67a0b34), `ks10-pl` of `make cross` on b67a0b3, and the
sessions of [`pl-core.md`](pl-core.md), "Verification", "The time base
registers". The bitstream loaded again through JTAG before each session.
Each session with an expected text gave the expected exit status, and its
standard output was equal to the text of `make cosim-sys`:

| Session | Fill 0 | Fill a5a5a5a5a5 |
|---|---|---|
| `info` | VERSION 7, FRESH 1, DEV_WAIT 0; TICK_MODE 1, increment 40 ns, the four counters 0 | The same |
| `cases` | 854 equal, 0 differ, 0 not run | 854 equal |
| `cases --mem-wait 5` | 854 equal | 854 equal |
| `cases --load-cram` | 854 equal | 854 equal |
| `cases --quick --not-run-case` | Exit status 1: 54 equal, 1 not run | The same |
| `lockstep` DSKAA to DSKAH on ITS | 8 pass, in 88.3 s | — |
| `lockstep` DSKAA to DSKAH, DSKEC and DSKEA on V117 | 10 pass, in 1310.4 s | — |
| `lockstep` DSKEC on V117 at 1000/3 ns | 1 pass, in 193.0 s | — |

- The session at 1000/3 ns is the first board session with an increment
  other than 40 ns. It checks `change_increment` and the store of the
  four counters on the board.
- At 1000/3 ns, DSKEC (10 658 000 microcycles) took 192.8 s: about
  55 300 microcycles in each second. The estimate M9a was 195 s to 200 s.
- The optional session DSKAI on V117 passed with "END PASS 64." after
  39 558 000 microcycles, in 704.4 s (exit status 0).
- The optional session DSKDA on V117, with INHBLT and INHNXM (014000),
  passed with "END PASS 1." after 160 272 000 microcycles, in 2901.8 s
  (exit status 0).

