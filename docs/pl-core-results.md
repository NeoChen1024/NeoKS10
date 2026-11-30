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
      diagnostic address of the CRA is 0. Step R2 adds both.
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
depends on D are not certain ([`unknowns.md`](unknowns.md), "The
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
