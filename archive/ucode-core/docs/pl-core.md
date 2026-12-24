# The first core in the PL

This document is the design of the first processor core in the PL and of
its interface to `neoks10`. The core runs the assembled ITS microcode on
a data path with the structure of the KS10 data path (decision 12). Its
reference is the microcode-level model
`emu/ks10-core-uop` ([`microcode-model.md`](../../../docs/microcode-model.md)): the two
are compared at each microcycle, exactly.

State (2026-12-24): steps R1, R1b, R1c and R2a to R2f are done in
co-simulation. The core in `rtl/ks10/` has the data path, the
microsequencer, the time base, paging, nonexistent memory, the master
reset, and the I/O cycles with a stop for the PS. The PS can load its
control RAM and the page table, and it answers each I/O cycle. The core
agrees with the model at each microcycle in the single-instruction
programs, also after a load of the control RAM, in the paging and I/O
programs, in the DEC diagnostics DSKAA to DSKAH on the ITS microcode and
on the DEC microcodes V117, V123 and V130, and with random microwords.
The system of step R1c puts the core behind the register block of the
PS, with a guest memory in block RAM (64 Ki words since step R2c). Its
Verilator model and the bitstreams of steps R1c and R2c on the board
pass the check program `ks10-pl`. Step R2a removes the cache of the KS10
from the model and the core, and builds decisions 30, 31, 32, 38 and 40
and a part of decision 37. Step R2b builds the time base of decision 36
in the model, the emulator and the core. Step R2c builds decisions 33
and 37 and NXM at `MEM_WORDS`. Step R2d builds decisions 6 and 34 and
the I/O path of decision 39 in the model and the core. The cores of
steps R2a to R2d pass the co-simulation and meet timing with 3 clocks.
The cores of steps R2c and R2d also pass the sessions of `ks10-pl` on
the board (2026-12-01 and 2026-12-02).
[`pl-core-results.md`](pl-core-results.md) has the results of each step.
The sections "Decisions" and "Interface to `neoks10`" give the plan of
the other steps. The section "Plan" gives their order. Decisions 30 to 40
(2026-11-30) give the design of step R2. The design of step R2e is
decided: decisions 41 to 57 (2026-12-02) and 58 to 61 (2026-12-03) give
it, and steps R2e1 to R2e3 build it. Step R2e1, the model and the C interface for the device side,
is done. Step R2e2 is done in co-simulation: the core has the device
stops, and `tb_ks10` serves them as the PS. The core agrees with the
model at each microcycle in the ITS boot to IN OPERATION, in the SMCPU
programs on the ITS microcode and on V117, and in DSKDA on V117
(`make cosim-long`). Step R2e3 is done: register map version 6, the stop service of `ks10-pl` and its
lockstep mode. The sessions of `ks10-pl cases` with the device programs
and the lockstep sessions DSKAA to DSKAH on ITS and DSKAA to DSKAH,
DSKEC and DSKEA on V117 pass on the Verilator model and on the board
(2026-12-03), and the system meets timing with 3 clocks. The design of
step R2f, the registers of the time base, is decided: decisions 62 to 70
(2026-12-03). Step R2f is done on the Verilator model: register map
version 7 and the PS side of decision 68 pass `make cosim`, `make
cosim-sys` (the 26 texts of step R2e3 unchanged, and the new lockstep
session of DSKEC at 1000/3 ns), `make cosim-diag`, `make cosim-long`
and the proof. The system meets timing with 3 clocks. The sessions of
step R2f also pass on the board (2026-12-03).

## Plan

| Step | Result | Check |
|---|---|---|
| R0 | `make gen` writes the field package and the memory files. The I/O answer moves to `ks10-machine`. The C interface gets the microcycle functions | `make check`, `make microcode` |
| R1a | The timing experiment: the longest path of "Microcycle" alone, synthesized for the `xc7z020clg400-1` | Timing report; the selection of a candidate |
| R1 | The data path and the microsequencer without paging and I/O, on a memory of the testbench, with the parts of memory control, APR and PI that power-up uses. Done ([`pl-core-results.md`](pl-core-results.md), "Step R1") | Co-simulation with the single-instruction programs |
| R1b | The control RAM with the port of the PS (decision 9). The core follows the model for each microword that the model runs (decision 12): no shortcut from the values of the ITS microcode. A C interface function makes the model with a given control RAM. A co-simulation of random microwords, and of the ITS microcode loaded through the port. Done ([`pl-core-results.md`](pl-core-results.md), "Step R1b") | Co-simulation: the single-instruction programs after a load of the control RAM, and random microwords |
| R1c | The R1 core on the board: the register block (version 2), a guest memory in block RAM, the signature and the trace, the program `ks10-pl` (decisions 20 to 27). Done ([`pl-core-results.md`](pl-core-results.md), "Step R1c") | The Verilator model of the system with `ks10-pl`, a formal proof of the register block, mutants, the timing report; then the same sessions on the board |
| R2a | The changes of decision 28 inside the scope of R1: no cache of the KS10 in the model (decision 29), decisions 30, 31, 32, 38 and 40, and DIAG ADR of decision 37. Done ([`pl-core-results.md`](pl-core-results.md), "Step R2a") | `make verify`; `make cosim` with TRAP EN and 1 MSEC EN in part of the random runs, and without the bias of the random words away from D sources; directed cases; mutants; `make mips MIPS_CPU=uop` before and after; the counts of "Workload" and `make mem-trace` again |
| R2b | The time base of decision 36 in the model, `ks10-machine`, `neoks10`, `ks10-csl` and the core. Done ([`pl-core-results.md`](pl-core-results.md), "Step R2b") | `make verify`, with the counts of `make diag-soft` and the CTY output of the soft ITS boot unchanged; DSKDA with all switches 0 at 250 ns fails before and passes after; DSKEC at 40 ns on V117, V123 and V130; `make its-checkpoint`; random `ucycle_ns` and directed ticks in the co-simulation |
| R2c | Paging and memory control: the page table of decision 33, the page fail, NXM against `MEM_WORDS`, `PAGE_TABLE`, the master reset of decision 37, a guest memory of 64 Ki words. Done in co-simulation and on the board ([`pl-core-results.md`](pl-core-results.md), "Step R2c"): DSKAA to DSKAG pass on ITS, and on V117, V123 and V130 through `--load-cram`. DSKEC on V117, V123 and V130 ends at the first doorbell, before its first test. The sessions of `ks10-pl` on the board are equal to the co-simulation. The paging cases on V117 are open ("Open items") | Paging cases on ITS and on V117 (`--load-cram`); directed words; random words with paging; DSKAA to DSKAH in co-simulation; the paging cases of `ks10-pl` on the board |
| R2d | The I/O cycles of decision 34 and the I/O mailbox; the memory status register on the PS (decision 39). Done in co-simulation and on the board ([`pl-core-results.md`](pl-core-results.md), "Step R2d"): the I/O programs, WRU and vector cycles, and DSKAA to DSKAH on ITS, V117, V123 and V130 agree with the model. `make its-build` passes. The sessions of `ks10-pl` on the board agree with `make cosim-sys` for both fills. The stop for an ECC event comes with the memory bridge of step R3 | The I/O instructions on adapter registers, the console register, the memory status register and an address with no device; WRU and vector cycles; `make its-boot`; `make its-build` once; I/O sessions on the board |
| R2e1 | The model and the C interface for the device side (decisions 53 and 54): `Machine::device_deadline` public; the record fields `io_bus_req` and `io_deadline`; `ks10_uop_device_deadline`, `ks10_uop_bus_requests`, `ks10_uop_cty_output`, `ks10_uop_script_answer` and `ks10_uop_script_tick`, `ks10_uop_attach_disk`, `ks10_uop_boot_disk_load`, `ks10_uop_set_console_data`; the split of `boot_disk_with`; the wrapping additions of device times; the test setting of the DZ poll period; the test `tests/deadline.rs`; the device programs on the model (`tests/programs.rs`); the analysis of DSKDA below 256 Ki words ([`discrepancies.md`](../../../docs/discrepancies.md)). Done ([`pl-core-results.md`](pl-core-results.md), "Step R2e1"): `tests/deadline.rs` gives no miss on the three runs and misses in each negative run, the device programs pass on the model with both fills, and the counts of the documents do not change. For DSKDA below 256 Ki words, no source read shows that the data path of the model is wrong. The case stays open, and the narrowed check applies: 512 Ki words in `make cosim-long`, INHNXM on the board | `make gen`, `make -j verify` with the counts of the documents unchanged; `tests/deadline.rs`: 0 on the ITS boot to IN OPERATION, DSKEC on V117 and DSKAI on ITS, and misses in each of the three negative runs |
| R2e2 | The core and `tb_ks10`: decisions 41 to 47 in `ks10_core`, `ks10_seq`, `ks10_apr` and `ks10_mem`; `tb_ks10` as the PS with the stop check, the effect check and the time t0 (decision 54); the directed cases and the three device programs in `tb_ks10` only; the NOT RUN case in place of the scope case; no bias against `SPEC/APR FLAGS` in the random words; `make cosim-long` and its row in [`AGENTS.md`](../../../AGENTS.md) (decision 55). Register map version 5 stays: `ks10_sys` ties `DEADLINE` to all ones, `BUS_REQ` to 0 and the watch off, and gives the doorbell stop to the run control as SCOPE. Done in co-simulation ([`pl-core-results.md`](pl-core-results.md), "Step R2e2"): the cases with the doorbell case and the device programs, the 65 directed cases, DSKEC on V117, V123 and V130, and the 29 jobs of `make cosim-long` agree with the model at each microcycle. The ITS boot reaches IN OPERATION with the counts of M1, at 211 812 microcycles in each second. Each mutant of the new lines is killed, and the texts of `make cosim-sys` do not change. `ks10_mem` does not change: the compare of the watch is in `ks10_core` (decision 47) | `make cosim` (all builds; the doorbell case as a normal case; the NOT RUN case fails as expected); `make cosim-diag` with DSKEC "END PASS 1." on V117, V123 and V130; `make cosim-long`: the ITS boot to IN OPERATION, SMCPU on ITS and on V117 with the ends of `tests/diag.rs`, and DSKDA on V117, each equal at each microcycle, and the rate on the ITS boot (DSKDA runs at 512 Ki words, where it skips its NXM test); mutants of the new lines of `ks10_apr`, `ks10_seq`, `ks10_mem` and `ks10_core`; the texts of `make cosim-sys` unchanged. In `ks10_sys` of this step, no field of the signature changes after the check clock, so `ks10_sig` does not change yet |
| R2e3 | The system and the board: register map version 6 (decision 57); `ks10_regs` with `DEV_WAIT`, `DEV_REPLY`, the new registers, the writes in a wait and the reset rules of decision 48; the sample point of decision 49 in `ks10_sig` and `ks10_sys`; `STATUS.SCOPE` removed (decision 50); the `plio::sim` command "clock until a stop"; the stop service of `ks10-pl` and the device programs in `cases`; `ks10-pl lockstep` (decision 56) and the removal of the scope options; `STOP_TIME` for the I/O stops of `psbus.rs`. Done ([`pl-core-results.md`](pl-core-results.md), "Step R2e3"): `make cosim`, `make cosim-sys` with the lockstep sessions DSKAA to DSKAH on ITS (48.8 s) and DSKAA to DSKAH, DSKEC and DSKEA on V117 (561.5 s), `make cosim-diag`, `make -j verify`, `make cross` and the proof pass. Before each image of `lockstep`, the guest memory goes to 0 on both sides. `cosim-sys-quick` takes 403 s, not 4 min. `make synth-ks10` meets timing with 3 clocks (+0.382 ns and +0.522 ns; `BUILD` b5ac61c4). On the board, each `cases` session gives 854 equal for both fills, and the lockstep sessions on ITS and on V117 pass (about 54 600 microcycles in each second) | `make gen`, `make check`, `make cosim` (with `cosim-sys-quick` at about 4 min), `make formal MODULE=ks10_regs` (the properties of decision 48), mutants of `ks10_regs` and `ks10_sig`, the selftest of `tb_ks10_sys` with the steps of `DEV_WAIT` and the resets, `make cosim-sys` with the lockstep sessions on 3 clocks and fill 0 and their times, `make synth-ks10` with 3 clocks (both fills), `make cross`; on the board: `info`, the three `cases` sessions and the NOT RUN session for both fills, and the lockstep sessions of decision 56 (DSKAA to DSKAH on ITS; the V117 programs under SUBSM; DSKAI and DSKDA with INHNXM are optional, with exit status 0 and no expected text) |
| R2f | Register map version 7 (decisions 62 and 63): `TICK_MODE`, the live counters `TIME`, `TIME_REM`, `MSEC` and `MSEC_REM` with the store of the four, and the increments Q, R, D, A, B and M in `ks10_regs`. CTRL.TICK stays (decision 66). No `DONT_TOUCH` (decision 67). The PS side of decision 68 in `ks10-pl` and `FakeKs10`, with `PlCore::change_increment` and `lockstep --ucycle-ns`. The core and `tb_ks10` do not change, except the attribute in `ks10_time`. Done ([`pl-core-results.md`](pl-core-results.md), "Step R2f"): the logic and the PS side pass `make check`, the proof, the mutants, `make cosim`, `make cosim-sys` (the 26 texts unchanged; the new session gives the numbers of M4), `make cosim-diag`, `make cross`, `make -j verify` and `make cosim-long` (29 jobs). `make synth-ks10` meets timing with 3 clocks (+0.223 ns and +0.165 ns; `BUILD` b67a0b34); 2 clocks misses (−1.397 ns and −0.919 ns). The board sessions pass for both fills, also DSKEC at 1000/3 ns | `make gen`; `make check` (with the test of the reset values against `Increment::default()` and the four tests of `tests/session.rs`); `make formal MODULE=ks10_regs` with P13 and its covers (a timeout is reported as a timeout); `make mutate` for `ks10_regs`, `ks10_sys` and `ks10_time` with `MATCH` on the new lines and `MUTANTS` at least the number of candidates, each mutant killed or shown equivalent, and hand mutants for the lines with no operator; `make cosim` (the selftest of `tb_ks10_sys` with the steps of "Verification"; `cosim-sys-quick` with DSKAA on ITS at 40 ns and at 1000/3 ns); `make cosim-sys`: the 26 texts of step R2e3 (24 of `cases` and the 2 lockstep sessions) do not change, and the new session `sys-lockstep-v117-u333.txt` gives the numbers of M4 of [`pl-core-results.md`](pl-core-results.md), "Step R2f"; `make cosim-long` (29 jobs equal); `make synth-ks10 KS10_SYNTH_CLOCKS="3 2"` for both fills: 3 clocks meets timing, 2 clocks for the record, with `paths_time.rpt` not empty; `make cross`; `make -j verify`; on the board, the sessions of "Verification", "The time base registers" |
| R3 | The memory bridge with an AXI model of random latency | Co-simulation, formal proof of the order |
| R4 | The register block of the whole core, the top level, `make synth` at 100 MHz with 3 and 2 clocks (decisions 13 and 25) | Timing report, resource counts |
| R5 | `neoks10 run --cpu pl` with `plio` | ITS boot on the board, replay on `uop` |

## Goal and limits

- The core runs the microcode of `spec/micro.py` (`KSHACK; MCR 262`) and
  boots ITS on the PYNQ-Z2, with the devices of `emu/ks10-machine` on the
  PS.
- At each microcycle, the state of the core is the state of the model
  after the same microcycle. The number of clocks of a microcycle is free.
- The part is the `xc7z020clg400-1` of the board
  (`3rdparty/PYNQ-Z2/docs/fpga.md`).
- The core is multi-cycle. It has no pipeline
  ([`AGENTS.md`](../../../AGENTS.md), "Rules for the logic").
- The DEC 8080 program does not run in the PL. The console is the
  high-level console of `neoks10` ([`console-interface.md`](../../../docs/console-interface.md)).

## Inputs to the design

### The model

The model gives the data path, the order of the effects in a microcycle,
and the point of each I/O cycle in a microcycle. The RTL copies the behaviour, not the
code. Facts from [`microcode-model.md`](../../../docs/microcode-model.md) and
[`data-path.md`](../../../docs/data-path.md) that set the structure of the RTL:

- The control RAM has 4000 (octal) words of 96 bits, and the dispatch ROM
  has 512 words of 36 bits **[manual]** (EK-OKS10-TM-002 5.4.3, 5.4.4.1).
  MICRO assembles a word of 108 bits in the layout of its listing. The
  core, the port of the PS and the C interface use this 108-bit form.
  The control RAM keeps the 93 bits of it that the RAM file carries
  (`CRAM_CARRIED`, "Storage") **[microcode]** (`ks10`, `.RAMFILE`;
  [`microcode-model.md`](../../../docs/microcode-model.md), "The control RAM").
- The RAM file has 1024 words of 36 bits **[manual]** (5.5.3). It holds
  the AC blocks, the workspace and the cache data at 1000 to 1777. The
  model and the core keep no cache data there (decision 29).
- The page table has 512 entries by VMA 18–26, and the cache directory
  has 512 entries by VMA 27–35 **[manual]** (MP00540 DPM6 rev C, DPM7
  rev B). The core has no cache of the KS10 (decision 29).
- The arithmetic unit is ten Am2901 slices with 16 registers and Q. The
  model computes it for the whole 40-bit word (`alu.rs`). Before that
  change, 20 million random cases gave no difference from the slices
  **[measured]** ([`data-path.md`](../../../docs/data-path.md), "Arithmetic unit").
- A memory function takes two microinstructions: one starts the cycle,
  one completes it **[manual]** (5.6). If the data is not there, the
  processor clock waits **[manual]** (5.6.1).
- The model has no I/O bus time: an answered I/O cycle sets I/O LATCH
  at once ([`microcode-model.md`](../../../docs/microcode-model.md), "I/O cycles";
  decision 34).
- The devices run at the `SPEC/NICOND` word, before the instruction count
  increases (`Machine::instruction_boundary`). Each microcycle adds
  `ucycle_ns` to the device time, and the 1 ms tick is the carry of the
  MSEC counter (decision 36; [`time.md`](../../../docs/time.md)).

### Workload

**[measured]** 2026-11-30: the ITS boot of `ks10-core-uop/tests/its_boot.rs`
(BT, `its` ESC G, a login, `:listf sys;`) on the model of step R2a,
without the cache of the KS10 (decision 29), commit 14153bf, fill 0,
`step_idle`, 1000 instructions for each millisecond. Method: counters
added to `machine.rs` for this run only, at the main memory read and
write, at the start of a read, at the I/O cycles, at `Io::run_events`
and at the doorbell. The run did only the passes of the ITS idle loop at
once, not those of other loops ("Loops at once" of
[`microcode-model.md`](../../../docs/microcode-model.md)), as the model of the first
measurement did. The counts are in
[`data/uop-bus-counts.csv`](../../../docs/data/uop-bus-counts.csv). "Active" excludes
the passes of the idle loop that `step_idle` did at once.

| Quantity | To `IN OPERATION` | To the listing of `SYS;` |
|---|---|---|
| Active instructions | 9 778 667 | 19 319 613 |
| Microcycles for each active instruction | 9.05 | 10.08 |
| Ticks for each active microcycle | 2.26 | 2.27 |
| Main memory reads for each active instruction | 1.43 | 1.39 |
| Main memory writes for each active instruction | 0.21 | 0.19 |
| Reads completed in the microcycle after the start | 83 % | 83 % |
| I/O, WRU and vector cycles | 32 856 | 68 620 |
| Runs of device events | 114 308 | 332 252 |
| Doorbells | 175 | 1 061 |

The first measurement (2026-11-29, commit 612bfaf) had the cache of the
KS10. It answered 44 % and 52 % of the reads, so main memory got 0.80
and 0.67 reads for each active instruction. Its estimate for the design
without that cache was 1.43 and 1.39, the measured values. The other
rows are the same; the shares of the reads completed in the next
microcycle were 84 % and 83 %. In the new run, 903 022 444 microcycles
and 2 212 069 709 ticks come to the listing, against 903 021 802 and
2 212 068 233 in the first run. The difference of 642 microcycles comes
before `IN OPERATION` and is from a change between the two commits:
the parent commit of step R2a gives the same 903 022 444 microcycles
**[measured]** 2026-11-30 (the test `its_boot`).

These counts are of the time base in instructions. With the time base
of step R2b at 40 ns, the same boot takes 520 597 343 instructions and
3 203 042 453 microcycles to the listing, because ITS waits for times
in its idle loop **[measured]** 2026-11-30 (the test `its_boot`;
[`pl-core-results.md`](pl-core-results.md), "Step R2b"). With the I/O
cycles of decision 34, the boot takes 520 610 247 instructions and
3 202 967 443 microcycles **[measured]** 2026-12-01 (the test
`its_boot`; [`pl-core-results.md`](pl-core-results.md), "Step R2d"). The
counts of the active instructions above are not measured again.

Results for the design:

- Most reads give no time to hide the memory latency. The word after the
  start takes the data. So each main memory read stops the core for the
  latency of the memory bridge.
- With the stops of decisions 41 to 48 at 40 ns, the ITS boot has a
  stop for each 174 active instructions to IN OPERATION, and for each 90
  to the login. That is about 11 370 and 1700 stops in each second of
  device time **[measured]** 2026-12-02 (M2 and M2a of
  [`pl-core-results.md`](pl-core-results.md), "Step R2e"). 58.8 % of
  the stops to the login are deadline stops of the DZ poll with no
  effect (M2b).

### The memory path

From [`mem-path-experiment.md`](../../../docs/mem-path-experiment.md) **[measured]**
(2026-11-26, 100 MHz, 64-bit beats):

- A read of one beat takes 19 cycles at the median with sequential
  addresses, and 22 cycles with random addresses. The 99th percentile is
  near 43 cycles, and the maximum near 1 µs with a load on the PS.
- A write gets its response after 12 cycles. The response does not wait
  for the DDR memory **[estimate]**.
- No read gave a value from before an earlier write (B6). AXI does not
  guarantee this order.
- The PS reads one word of the uncached region in about 133 ns and writes
  one in about 27 ns (B8).

### KS10FPGA

KS10FPGA, commit 5090e7a1, runs the DEC microcode on the KS10 data path
**[emulator]**:

- Its target is an Intel Cyclone V (`fpga/de10_top/quartus/de10_ks10.tcl`).
  The repository gives no resource counts and no maximum frequency.
- One microinstruction takes one cycle of 80 ns. Four clocks of 12.5 MHz
  at four phases clock the parts (`fpga/ks10/ks10.sv`, `cpu/cpu.sv`). It
  does not use the `T` field.
- The 2901 unit is one 40-bit adder. The left half, the right half and
  the whole word are computed in parallel for the carry inhibit at bit
  18 (`cpu/alu.v`).
- The control RAM is a block RAM with its contents in the bitstream. Its
  output register is the microinstruction register (`cpu/useq/useq.v`).
- The stalls are clock enables: one for the microsequencer, one for the
  data path (`cpu/timing.v`).
- It has addresses of the DEC microcode in the logic, for example 3726
  at the end of the WRU cycle (`cpu/bus.v`). This design has no
  microcode address in the logic.

## Decisions

Design decisions of 2026-11-29.

1. **One clock.** The core, the memory bridge, the register block and
   the HP port run on `FCLK_CLK0` at 100 MHz. Reason: no clock domain
   crossing, and the memory path is measured at 100 MHz. A different
   clock needs a new decision with the timing report.
2. **A microcycle is a clock enable.** A microcycle is one or more
   clocks, plus wait clocks ("Microcycle"). Decision 13 gives the number
   of clocks. The `T` field does not set the length, and the core does
   not count the ticks (2 + `T`) (decision 38).
3. **Exact at the microcycle.** The core and the model agree at the end
   of each microcycle. A wait for memory adds clocks and no microcycle,
   as on the KS10. An answered I/O cycle sets I/O LATCH at once in both
   (decision 34).
4. **The arithmetic unit is one 40-bit unit,** as in the model and in
   KS10FPGA. No 2901 slices.
5. **No combinational loop through DP: the D input never takes F.** The
   model computes the DBus once in a word, with DP before the clock
   (`Alu::early`). It uses that DBus for the D input, the RAM file write,
   IR and XR. The RAM file address of `RAMADR` 7 and the input of
   `SPEC/FLAGS` take the number field (decision 31). The core does the
   same (revised for step R1b, 2026-11-29, and for step R2a, 2026-11-30):
   - A second copy of the function of the 2901 unit gives Y with D = 0
     (`ks10_alu.sv`, `y0`). DP before the clock is this Y in each word
     (decision 30).
   - The DBus, DBM, the byte insertion and the copy of SCAD for DBM take
     Y with D = 0 (`ks10_dbus.sv`, `ks10_scad.sv`). The copy of SCAD for
     the loads of SC and FE, the dispatch on SCAD 00 and EXP TEST takes
     DP of the word.
   - Reason: the core gives the results of the model for each microword
     (decision 12), not only for the words of the ITS microcode. The
     cost is a second 40-bit function without the shift mixers. Its sum
     and the sum of the D input were in series on the path of the D
     input; the long form of decision 26 removes this series.
6. **The devices stay on the PS** (built in step R2d). An I/O cycle
   stops the core. The PS computes the answer with the code of
   `ks10-machine` (`ks10_machine::bus`), and the core continues. I/O
   LATCH and its copy are in the PL (`ks10_bus.sv`). The answer gives the
   word and one bit, "sets I/O LATCH", and no times (decision 34,
   revised 2026-11-30).
7. **The device time is in the PL.** The core counts the device time and
   runs the 1 ms clock from it, with the counters of decision 36 (built
   in step R2b). In device time, the counters advance at the end of each
   microcycle. In daily use, they advance at each clock of the PL (the
   wall clock). The core stops at a device time that the PS gives (the
   deadline, decision 42).
8. **The guest memory is the reserved region.** Word n is at byte offset
   8n, as a little-endian 64-bit value with the word in bits 35:0. The
   PL keeps a cache and a write queue. The PS reads and writes guest
   memory only while the core is stopped and the write queue is empty.
9. **The PS loads the control RAM; the dispatch ROM is in the
   bitstream.** The control RAM is a block RAM with a second port for
   the PS. The PS writes whole microwords while the core is stopped
   (the memory `CRAM` of the register block), from a RAM file or a
   listing of MICRO, with the code of `ks10-core-uop` (`cram.rs`). The
   bitstream has the ITS microcode as the initial contents of the
   control RAM; `make gen` writes it from `spec/micro.py`. Reasons:
   - The dispatch ROM is three ROM chips on the DPEA board, and the
     console loads only the control RAM **[manual]** (EK-OKS10-TM-002
     5.4.4.1, 5.4.6) **[its]** (cmds.m80, DMEM2CR). The D words of the
     ITS listing 262 and of the DEC microcode 130 are the same
     **[measured]** ([`microcode-model.md`](../../../docs/microcode-model.md), "The
     dispatch ROM").
   - Other versions of the microcode run on the same core: the DEC
     microcode for the DEC diagnostics, and later versions of the ITS
     microcode.
   - The high-level console of the PS does the work of MEM2CRAM of the
     8080, so the core does not need the diagnostic writes of 12 bits
     (cmds.m80, MEM2CRAM).
10. **The console registers are in the PL; the console data word is on
    the PS** (revised 2026-12-02, decision 51). The console registers in
    the PL are the inputs of the `Csl` structure of the model: RUN,
    CONTINUE, EXECUTE, TRAP EN, 1 MSEC EN, CACHE EN and I/O DATA CYCLE.
    The PS answers an I/O read of the console data word (0,,200000) as
    for any I/O read. Reason: the microcode reads the word once for each
    start of a program, and the answer on the PS needs no logic
    (decision 51).
11. **The PL cache has 16 Ki words, lines of 8 words, and 2 ways.** A
    refill is one 8-beat WRAP burst on HP0 that starts at the word of
    the processor, and the processor continues at the first beat.
    Reasons:
    - The microcycles set most of the time of the first core. With the
      miss rates of Part A (A1 of
      [`mem-path-experiment.md`](../../../docs/mem-path-experiment.md)), the misses of
      16 Ki words take about 0.7 % of the time of an instruction, and
      those of 64 Ki words about 0.4 % **[estimate]** (basis: "Speed").
    - The first beat comes after 19 cycles for each burst length, then
      one beat in each cycle **[measured]** (B1 to B3). A WRAP burst
      passes the AFI of an HP port, and its first beat, the word at the
      start, also comes after 19 cycles **[measured]** (M3 of
      [`mem-path-experiment.md`](../../../docs/mem-path-experiment.md)). A longer line
      thus costs the processor no time with the word first, only time of
      the port: 26 cycles for 8 beats, 34 cycles for 16.
    - A line of 8 words is 64 bytes: four bursts of the 16-bit DDR3
      (burst length 8, 16 bytes) **[manual]** (Micron MT41K data sheet
      rev. Q, page 1: "8n-bit prefetch", "Fixed burst length (BL) of 8";
      the 16-bit bus: `3rdparty/PYNQ-Z2/docs/ps.md`, "DDR3"). An aligned
      line thus fills whole bursts of the DDR3.
    - Lines of 16 words gave 0.37 % misses against 0.56 % for 8 words
      (A1), about 0.25 % of the time of an instruction **[estimate]**. A
      line of 8 words keeps the port and the invalidation at a write of
      the PS shorter.
    - 16 Ki words of 36 bits are 16 RAMB36 of the 140 of the part.
    The pipelined core needs this decision again: its instructions are
    shorter, so a miss costs more. A trace of the ITS build on the
    software processor can give its input.
12. **The structure of the microcode machine, not of the chips.** The
    core keeps the registers, the stores and the functions that the
    microword fields name, and the order of their effects in a
    microcycle. For each microword that the model runs without a stop,
    the core gives the results of the model. It does not copy the chips
    or their internal signals. Where the model stops ("unmodelled"), the
    result of the core is not defined. Reasons:
    - The comparison with the model is at the end of each microcycle, on
      the state that the microcode can see. The signals inside a chip
      are not in it.
    - A structure for the FPGA gives shorter paths and less logic.
      Examples: one 40-bit adder in place of ten 2901 slices, one wide
      multiplexer in place of a chain of 74-series parts, block RAM in
      place of registers.
    - The control RAM takes other versions of the microcode (decision
      9), so the values that one assembly uses do not limit the core.
      The sets `USED_*` of `rtl/gen/ks10_ucode_pkg.sv` describe the ITS
      microcode only.
    - The PS checks a microcode before it loads it: a scan for the field
      values and combinations that the model does not cover. Such a word
      gives a warning.
    Decisions 4 and 5 are cases of this decision.
13. **A microcycle is `CYCLE_CLOCKS` clocks, a parameter of the core.**
    The core uses 3 clocks (30 ns) in steps R1 to R3. Step R4 synthesizes
    the whole core with 2 clocks (20 ns) and keeps 2 if it meets timing.
    With the long form of decision 26, the system of step R1c meets
    timing with 3 clocks and misses 2 (decision 25).
    Reasons:
    - The timing experiment gives 19.1 ns for the longest path at 2
      clocks, with a slack of 0.18 ns ("Timing experiment").
    - The experiment omits parts of the path: the carries of the logic
      functions, the byte insertion of DBM, the page fail and the memory
      wait. The path of the whole core is thus longer **[estimate]**.
    - The state at the end of a microcycle is the same for each number
      of clocks, so the parameter adds no logic. The paths between the
      state elements get a multicycle constraint of `CYCLE_CLOCKS`.
    - 2 clocks give about 4.3 million instructions in each second, 3
      clocks about 3.0 million ("Speed").
14. **The power-on state is the initial value of each register.** The
    core has no reset input. The parameter `FILL` gives the state that no
    reset defines, as the fill of the model (`Machine::new`). Reasons: the
    configuration of the FPGA sets the initial values, and a reset cannot
    clear the RAM file in distributed RAM in one clock. The master reset
    of the PS runs the microcode, as in the model (decision 37). One
    exception: each entry of the page table is invalid at power on, for
    each `FILL` (decision 33).
15. **A read of main memory loads MB before the microcycle continues.**
    The word that completes a read sends its request at the start of the
    microcycle. MB takes the answer, and then the microcycle takes its
    `CYCLE_CLOCKS` clocks. Reasons: in the model, DBM input 6 of that word
    gives the new word (`Machine::step_word` loads MB before the DBus), so
    no bypass is necessary, and the paths from MB keep the multicycle
    constraint. A write goes out in the last clock with DP of the word.
    A lookup in the PL cache before this request changes only the clocks
    of the microcycle (decision 35).
16. **Values of decision 12 in step R1:** the undriven shift lines of
    E603, the width of VMA, the APR enables and PI, the I/O state and
    `o_scope` ([`pl-core-results.md`](pl-core-results.md), "Decisions 16
    to 18"). Decision 30 replaces the value of the E603 lines.
17. **The program flags have a test port, the register `FLAGS`**
    ([`pl-core-results.md`](pl-core-results.md), "Decisions 16 to 18").
18. **The microcycle record `ks10_ucycle` shows more state:** the console
    inputs with HALT LOOP, the latches of the data path, E603 and the word
    of a RAM file write ([`pl-core-results.md`](pl-core-results.md),
    "Decisions 16 to 18").
19. **The core runs the idle loop of the guest.** It has no detection of
    an idle loop and no passes at once, as `Machine::step_idle` of the
    model has. Reasons:
    - With `TICK_MODE` "wall clock", the 1 ms ticks come from real time,
      so a skip of idle passes gives the guest nothing.
    - The passes at once of the model give the state of the same number
      of passes. So a run on the PL replays on `uop`, also if the model
      skips passes that the core ran.
    - Between two device events the core runs to `DEADLINE` without a
      stop, and the PS waits for the interrupt ("Stop cost").
    - A detection in the logic would need the conditions of the model
      bit for bit, also for the general loops of 1 to 16 instructions.
    The cost: with `TICK_MODE` "device time" and `--pace fast`, a long
    wait of the guest runs at the speed of the core. If a measurement
    shows that this matters, the PS can do the passes at a stop with the
    code of the model, through the ports of the RAM file, the 2901
    registers and the counts.
20. **Step R1c checks the R1 core on the board before step R2.** The
    system has the core, the register block on M_AXI_GP0, and a guest
    memory in block RAM ("Step R1c"); the register map describes it.
    Reason: otherwise steps R4 and R5 meet the silicon for
    the first time with paging, I/O and the memory bridge in the design.
21. **The board runs the cases in sequence from one power on.** The core
    has no reset (decision 14 stays): a master reset runs the microcode
    (step R2), and a test reset would add a path into the CRA. The
    comparison needs the same state on both sides, not a known state.
    - The model on the PS starts at the same power on, in device time at
      40 ns. The system of the core counts the same device time (decision
      36), so the 1 ms ticks come at the same microcycle on both sides.
    - The model gets each console action at the same microcycle boundary
      as the core.
    - A difference or a NOT RUN ends the session; the next session needs a
      new load of the bitstream.
    - `ks10-pl dry-run` runs the whole session on the model: no case
      leaves the scope of the core in the sequence
      ([`pl-core-results.md`](pl-core-results.md), "Step R1c").
22. **The PS reads the core through read ports.** They replace the
    parallel outputs of the 2901 registers and of the stack:
    - an index port for the 2901 registers and Q (the third read address of
      the RAM32M);
    - an index port for the stack (a multiplexer of the 16 places);
    - a read port of the RAM file with its own address from registers of
      the register block (revised 2026-11-30); the read of the core and
      the write keep their addresses. So no path from the state of the
      core reaches the read data of the PS through an address;
    - reads of port B of the control RAM and of the dispatch ROM.
    While the core is stopped, the microinstruction register reloads from
    the control RAM only after CYCLE_CLOCKS - 1 clocks without a
    microcycle (`settled` of `ks10_seq`): its address `upc` loads at the end
    of a microcycle, and that path has CYCLE_CLOCKS clocks. The register
    block starts a microcycle at least one clock after its last port
    write, and the first microcycle of a run only with `settled`. So the
    paths from the register block into the core keep one clock.
23. **A signature of each microcycle, and a trace.** The signature is a
    CRC-32C over the fields of `ks10_ucycle` other than the 2901
    registers, the stack and the counts, after each microcycle from power
    on (the table `signature` of `spec/capi.toml`). The trace keeps the
    last 1024 microcycles. Reason: a run at full speed must be compared at
    each microcycle, not only at its end. A timing fault can change state
    that a later microcycle overwrites.
24. **One driver for the board and the host; the scope is an output.**
    - `ks10-pl` drives the block through the trait `plio::Regs`. On the
      host, the same code drives the Verilator model of `ks10_sys`.
    - `o_scope` is a synthesized output (revises decision 16). `STATUS.SCOPE`
      shows it, and a microcycle outside the scope of the core stops a
      run with CAUSE SCOPE. Since step R2d, the scope bit is the doorbell
      (bit 1), and bit 0 is 0. The scope goes away in step R2e: the
      doorbell is a device stop (decision 46), step R2e2 replaces
      `o_scope` in the core, and step R2e3 removes `STATUS.SCOPE` and
      CAUSE SCOPE (decision 50).
    - The halt rule of a run is "HALT LOOP goes from 0 to 1 in the
      microcycle". The register block and the program use the same rule.
25. **The board build of step R1c uses 3 clocks for each microcycle**
    (revised 2026-11-30). With the long form of decision 26, the routed
    system meets timing with 3 clocks for both fills, and misses 2 clocks
    by 2.02 to 2.31 ns ([`pl-core-results.md`](pl-core-results.md), "Step R1c",
    "Timing"). The longest path of the core now has two sums in series:
    the RAM file gives the D input of the 2901 function, and SCAD of its
    DP gives the dispatch of the next address.
    Reason: the board check needs a bitstream that meets timing, and the
    state at the end of a microcycle does not depend on the number of
    clocks (decision 13). Before the long form, the same design missed 3
    clocks by 2.65 ns on a path of three sums (the copy of the 2901
    function with D = 0, the RAM file through the `RAMADR` 7 address, the
    D input and SCAD). Step R4 restructures the path of two sums for 2
    clocks (decision 12 permits it).
26. **A word that needs DP before the clock in the D input takes the
    long form** (2026-11-30; revised for step R2a by decision 31). A
    register (`dp_q` of `ks10_core`) takes Y with D = 0, the byte
    insertion bits of decision 5 and SCAD of it. The D input of the 2901
    function takes them from this register. All other users (the RAM
    file write, IR, XR) take them from the unit in the same microcycle. A
    word of the long form takes 2 × CYCLE_CLOCKS clocks, and the register
    loads after the first CYCLE_CLOCKS (`early_load` of `ks10_seq`). The
    rule takes the fields of the word only: the D input takes DP or a DBM
    input of DP (`DBUS` 1, or `DBUS` 3 with `DBM` 0 to 4), and a source
    of the 2901 function uses D. Reasons:
    - No path has the sum with D = 0 and the sum with D in series. Each
      path from the register to the state, and from the state to the
      register, has CYCLE_CLOCKS clocks, so the multicycle constraint of
      decision 13 stays one rule.
    - The state at the end of each microcycle and the count of
      microcycles do not change (decision 12). The co-simulation checks
      the clocks of each microcycle and the clock of the load against
      the rule.
    - Few words need it. The rule selects 92 words in each of these
      control RAMs **[measured]** 2026-11-30 (`tb_ks10 --long-words`):
      the ITS microcode (1980 words that are not 0), the DEC microcode
      V117 of the diagnostic tape (2010), V123 of the microcode tape
      (2023) and V130 of its listing in KS10FPGA (2024). In the
      single-instruction cases of the co-simulation, 1049 of 322 899
      microcycles have the long form (0.32 %) **[measured]**. The
      second case of the rule before decision 31 selected no other word
      of these control RAMs. Random words take the long form in about
      24 % of their microcycles, because their D sources have no bias.
    Step R4 decides whether the long form stays ("Open items").
27. **The sequencer takes the decisions of a word in registers at the
    step** (2026-11-30). The read, the write and the long form of the
    word load into registers of `ks10_seq` in the clock of `step`. The
    clock enable, the memory request and the load of decision 26 come
    from these registers. Reasons:
    - The decisions depend only on the state, which does not change in a
      microcycle: MB loads at the read, and they do not depend on MB.
    - The paths from the state of the core into the register block, the
      guest memory and the signature then start at registers. Each has
      one clock without a timing exception; before, the path from the
      control RAM through the write decision and the clock enable into
      the register block missed one clock by 1.02 ns with 3 clocks
      **[measured]** 2026-11-30.
28. **The model and the core change together to the simplest
    definition** (2026-11-30). The comparison of the core with the model
    stays exact at each microcycle. A function changes in both to its
    simplest definition if one of these holds:
    - the hardware does not define it, its value has the mark
      `[estimate]`, or it is an item of [`unknowns.md`](../../../docs/unknowns.md);
    - no supported microcode (ITS 262; DEC V117, V123 and V130) and no
      applicable diagnostic can see a difference.
    Each such change is a design decision with its date. Reasons:
    - The design goal is the fastest KS10, not a copy of the timing of a
      KS10 ([`architecture.md`](../../../docs/architecture.md), decision 2).
    - A simpler definition gives less logic in the core and less host
      time in the model.
    - The two still agree at each microcycle, so the co-simulation
      checks the core as before.
29. **The model and the core have no cache of the KS10** (2026-11-30,
    built in step R2a). The cache data in the RAM file at 1000 to 1777
    and the cache directory go away. CACHE EN can still be set to 1; the
    processor then still has no cache hits, and each read goes to main
    memory through the PL cache (decision 11). Reasons:
    - The cache of the KS10 is a feature for the time of a read. The
      design goal does not need it (decision 28). The PL cache gives the
      speed.
    - The cache also changes two results. It does not see the writes of
      the devices and of the 8080, so a read that hits can give an old
      word until a sweep. A hit stops main memory, so it reports no
      memory error ([`data-path.md`](../../../docs/data-path.md), "The cache").
      Without the cache, each read gets the word in main memory, with
      its memory error.
    - ITS clears the cache after each device write that it reads, and
      the microcode sweeps it when the page map changes
      ([`data-path.md`](../../../docs/data-path.md), "The cache"). Without a memory
      fault, ITS thus sees only the time of a read (decision 28).
    - `ks10-core-soft` has no cache of the KS10. Without the cache, the
      model and the software processor read the same word after a device
      write.
    - The core of step R2 needs no cache directory, no hit logic and no
      writes of cache data into the RAM file. The hit selects the source
      of the DBus (FORCE RAMFILE), and the DBus starts the longest path
      of the microcycle ("Microcycle"). Without the cache, that path does
      not get longer **[estimate]** (basis: the paths of "Timing
      experiment" and of "Step R1c").
    - The cost depends on the memory bridge. The reads that the cache of
      the KS10 answered, about 0.72 for each active instruction, go to
      the PL cache: main memory gets 1.39 reads for each active
      instruction in place of 0.67 **[measured]** 2026-11-30
      ("Workload"). If each such read costs about 2 clocks, "Speed" gives
      about 4.3 million instructions in each second at 20 ns, against 4.6
      million with free hits **[estimate]** ("Speed", "Workload"). The
      word that starts a read loads VMA one microcycle before the word
      that takes the data, and 83 % of the reads complete in that next
      microcycle **[measured]** ("Workload"). A lookup with its address
      registered at the load of VMA can make most hits free
      **[estimate]**; decision 35 gives the steps.
    - Five tests of DSKEB tell a hit from a miss by `RDTIME`. They do not
      apply ([`verification.md`](../../../docs/verification.md), "Diagnostics").

Decisions 30 to 40 are the design of step R2 (2026-11-30). Each change of
decision 28 among them is based on a static scan of the control RAMs of
ITS 262, V117, V123 and V130 **[measured]** 2026-11-30. A second scan
checked each result, and a run of the model checked some of them. The
scan scripts are not in the repository.

30. **DP before the clock is Y with D = 0, and the lines of E603 are
    always defined** (built in step R2a).
    - Each user of DP before the clock takes Y of the 2901 function with
      D = 0: the DBus, the DBM inputs of DP, the byte insertion outside
      the byte, and SCAD of the DBM inputs. EXP TEST and the loads of SC
      and FE take SCAD of the DP of the word, as in step R1.
    - The lines of E603 (CARRY 02, CARRY OUT, FL 02, QR 37) are 0 at
      power on, for each `FILL`. A line that the word does not drive
      takes the value of the core of step R1: FL 02 is F 02 in a word
      that shifts left, and QR 37 is Q 37 in the other words
      (`ks10_alu.sv`, `fl_02`, `qr_37`).
    Reasons:
    - The hardware does not define these values. The first is a loop
      through D, DBM and the DBus; the second is a line that nothing
      drives (decision 28).
    - No word of the four control RAMs sees a difference. Where a D
      source meets a user of DP before the clock, DEST is A, or the
      function is a logic function that is constant in D. The words of
      DBUS 1 with a D source (ITS 0113, 1172, 1420, 1432, 2564, 3042,
      3617; six in each DEC microcode) use NOT R AND S, or AND on a half
      with the source DZ. Each predecessor of a word that reads QR 37 or
      FL 02 drives the line.
    - The byte loop of DBM is reached: the words of the macro `[]_FE`
      (`ks10.47`:1637; ITS 0121 and 3320) take the byte insertion. They
      have AD 37 and DEST 7, so Y with D = 0 is 0, the value of the byte
      loop of the model of step R1.
    - The test of the model with D = 0 and D of all ones is wrong for a
      sum: with ADD, the A and D sources and A = 000003,,000000, both
      values give DP 16 = 1, and D = 000001,,000000 gives 0. Only random
      words reach it.
    - The model loses about 7 stops, the byte loop and that test. These
      stops end 27.8 % of the random runs with fill 0 and 9.8 % with fill
      a5 ([`pl-core-results.md`](pl-core-results.md), "Step R1b"). The
      core loses `early_ok` and the byte insertion gate, and E603 enters
      the comparison with all 5 bits.
31. **The address of `RAMADR` 7 and the input of `SPEC/FLAGS` are the
    number field** (built in step R2a). Each takes the bits of the
    number field that DBM input 7 gives it, for each value of DBM.
    Reasons:
    - Each such word of the four control RAMs has DBM 7: in ITS, 180
      words with `RAMADR` 7 and 50 words with `SPEC/FLAGS`. No supported
      microcode thus sees a difference (decision 28).
    - The second case of the long form (decision 26) and the multiplexer
      of DBM into the `RAMADR` 7 address go away. Step R1b gave them DBM
      so that the core follows the model for random words.
    - The PS check of decision 12 warns on a word with `RAMADR` 7 or
      `SPEC/FLAGS` and another DBM value (decision 40).
32. **Effects in one microcycle take the values before the clock**
    (built in step R2a).
    - A VMA load takes USER and PCU as they are before the clock of the
      word.
    - `SPEC/NICOND` loads TRAP CYCLE from the NICOND value before the
      clock: the value that the dispatch of the word uses.
    - In a word with `MULTI SHIFT` and FE SIGN 0, the DPE/M clock is off,
      as in a page fail. The 2901 unit, E603, SC, FE, the copy of the
      1 ms flag, PAGE WRITE EN, the write of the page table, INTERRUPT
      REQ and the bus requests hold. Only the next address, the bus clock
      and the counts change. The timer clocks E1, not the DPE/M clock
      **[manual]** (M8621-0-DPMC rev D, E1), so a tick of the time base
      sets E1 also in these words and in a page fail (decision 36).
    Reasons:
    - The drawings do not decide these orders
      ([`unknowns.md`](../../../docs/unknowns.md), "Effects that no ITS word shows").
    - No word of the four control RAMs sees them. No word loads VMA
      together with `SPEC/FLAGS`, ASHOV or EXPTST. No word has SPEC 35,
      55 or 75. No `MULTI SHIFT` word has MEM, FMWRITE or a SPEC enable,
      and no page write precedes one. No word after a `MULTI SHIFT` word
      reads or latches the copy of the 1 ms flag.
    - The core of step R1 already took TRAP CYCLE before the clock
      (`ks10_apr.sv`); the model of step R1 took it after the loads of the
      word (`Machine::spec`). No test showed it, because step R1 never set
      TRAP EN. The random words of step R2a set TRAP EN and 1 MSEC EN in
      a part of the runs.
    - One rule of the clock enable replaces two. Each rule is probably
      the behaviour of the hardware **[estimate]** (basis: the flip-flops
      of DPE9 and DPMC are on the DPE/M clock).
    The case of `MULTI SHIFT` with FE SIGN 1 stays an item of
    [`unknowns.md`](../../../docs/unknowns.md).
33. **The page table keeps its halves; its other details take the
    simplest definition** (built in step R2c). The model
    (`PageEntry`, `Machine::page_table`) and the core (`ks10_mem.sv`)
    have the same table:
    - The page table has 512 entries in two halves of 256. VMA 18
      selects the half, and VMA 19–26 the entry. A page write takes the
      left half if VMA 18 is 0. It takes the right half if VMA 18 is 1
      or VMA SWEEP is set. Thus a page write with VMA SWEEP and VMA 18
      0 writes both halves **[manual]** (DPM6 and DPM7: the chip
      selects of the RAM pairs).
    - An entry has VALID (DP 18), WRITEABLE (DP 21), USER (VMA USER) and
      the page 16–26 (DP 25–35): 14 bits. It has no CACHEABLE bit and no
      parity. DP 22 goes nowhere.
    - At power on each entry is invalid, for each `FILL` (an exception to
      decision 14). The model has no stop for an entry that nothing
      wrote. The master reset does not clear the table (decision 37).
    - VMA JUST LOADED does not delay a page fail.
    - In a dispatch on the page fail (DISP 03, 23, 43, 63), the inputs
      EU1, FE2, FL2 and FS2 are 0.
    - In the core, the halves are distributed RAM, 2 × 256 × 14 bits
      (`pt_left`, `pt_right`). One read port takes the entry of VMA, and
      one is the port of the PS (`PAGE_TABLE`, read and write while the
      core is stopped). `ks10_mem` gives the page fail of the word from
      the state before the clock, and `ks10_seq` loads it into the
      register `page_fail` at the step, as decision 27 does.
    - The checkpoint of the model keeps each entry in the same 14 bits
      (`uop_page_table` of [`state.md`](../../../docs/state.md)), and so does
      `PAGE_TABLE`.
    Reasons:
    - The halves are visible. The sweep loops of all four microcodes keep
      VMA 18 at 0 and clear pages 400 to 777 only through VMA SWEEP. With
      one half and an invalid power-on table, DSKEC prints "PAGE FAIL
      WORD WRONG", three SMCPU programs fail on V117, and the ITS boot
      stops after IN OPERATION **[measured]** 2026-11-30 (a changed copy
      of the model).
    - The same run without the invalid power-on table hits the stop for
      an entry that nothing wrote, and `tests/diag.rs` counts it as
      PENDING. The invalid table lets the diagnostics see such a fault.
    - After decision 29, CACHEABLE has no reader. No page fail code
      exists for a parity error of the page table.
    - Each microcode has at least 78 places where the word that starts a
      cycle comes directly before the word that completes it. The paging
      diagnostics and the ITS boot pass with page fails in those words
      **[measured]**.
    - No word of the four control RAMs has DISP 03, 23, 43 or 63.
    - Distributed RAM reads in the same clock, so the page fail needs no
      bypass. At a checkpoint load, the PS writes the table through its
      port: 512 writes, about 61 µs **[estimate]** (basis: 120 ns for
      each register write, "Stop cost").
34. **An answered I/O cycle sets I/O LATCH at once** (built in step
    R2d). This replaces the times of the answer of decision 6.
    - I/O LATCH sets at the clock of the microcycle that sends the
      command of a read or a vector cycle, or the data of a write, if
      the answer sets it. A write sets it if a controller takes it. A
      read or a vector cycle sets it if the KS10 answers it with I/O
      DATA CYCLE: a read of an adapter, a vector, a read of the memory
      status register, and a read of the console register with bit 1 of
      register 114 set by the 8080 (`CSL.IO_DATA_CYCLE`). A
      WRU cycle does not set it.
    - `SKIP/-IO BUSY` reads the copy of the latch from the end of the
      previous microcycle (CRA2 E98). A page fail word also loads the
      copy, and it does not clear the latch.
    - There is no I/O BUSY time and no data cycle. `CLR IO BUSY` has no
      effect.
    - A cycle with no answer leaves the latch at 0. IOWAIT then goes to
      IOW5 and the page fail `%PFNXI`.
    Reasons:
    - Before step R2d, the model took 4 microcycles of I/O BUSY for an
      adapter, and 2 microcycles for the console register and the memory
      status register. The times of the adapter and of the memory status
      register were estimates with no source.
    - Only the four IOWAIT words of each control RAM read the latch, and
      each path into IOWAIT clears the latch first. `CLR IO BUSY` never
      met I/O BUSY in the ITS boot, `dsxla` and `tops10_tape`
      **[measured]** 2026-11-30 (a counter in the model).
    - No applicable diagnostic times an I/O instruction. DSKFA prints
      times and has no expected values, so it does not apply
      ([`architecture.md`](../../../docs/architecture.md), decision 2).
    - The core needs no I/O counters and no stall for a data cycle. The
      answer is the word and one bit.
    - A pass through IOWAIT takes 7 microcycles in place of 10. In the
      ITS boot to the listing of `SYS;`, the model before the change has
      70 712 passes. 3 microcycles less in each pass are 212 136
      microcycles, 0.007 % of the boot **[measured]** 2026-12-01
      ([`pl-core-results.md`](pl-core-results.md), "Step R2d").
35. **A lookup in the PL cache before the request changes only clocks**
    (a revision of decision 15; built in steps R3 and R4).
    - A lookup changes no state at a microcycle boundary and no device
      time, so decision 28 does not apply to it.
    - A lookup from the VMA register after the VMA edge has at most one
      clock, the clock between two microcycles of a run, before the next
      word reads. A free hit needs the cache address in a register at the
      VMA edge, from DP before the clock.
    - A stop or a write of the PS clears each lookup result that it can
      make old. A read still does not pass a queued write to the same
      address.
    Step R3 builds a lookup after the VMA edge with a buffer of one word,
    and counts the lookups that are not used. Step R4 selects the address
    from DP, or a path from the cache to DBM, with a timing experiment as
    in step R1a. Reasons:
    - VMA loads at edge E, the step comes at E+1, and the request at E+2
      at the earliest.
    - No word sets READ and WRITE together from the number field or the
      dispatch ROM, and no word after a page write starts a read. In the
      ITS instructions IORD and IOWR, a word of DP can set both; that
      cycle is an RPW and needs no special case.
    - In ITS the `NICOND` word starts the next fetch (`simple.42`:1401),
      and the devices run at that boundary. A lookup result from before
      a write of the PS would give MB an old word.
36. **Device time and the 1 ms clock are counters with a fractional
    remainder** (built in step R2b). [`time.md`](../../../docs/time.md), "Points
    decided", gives the design. In the core:
    - `TIME` is 64 bits of nanoseconds and a remainder of 16 bits. Each
      event adds Q + R/D nanoseconds: an integer Q of 20 bits and R/D
      with a denominator D of 16 bits.
    - The MSEC counter is 12 bits, as DPMC E181, E189 and E180, and a
      remainder of 30 bits. Each event adds A + B/M counts of 4.1 MHz,
      with A of 12 bits and M = 10 000 × D.
    - A carry out of the 12 bits is the 1 ms tick. The tick sets E1 at
      the end of the microcycle, after the copy E3 ← E1 and after `CLR 1
      MSEC`, also in a page fail and in a `MULTI SHIFT` word with FE
      SIGN 0 (decision 32).
    - DBM input 2 reads a copy of bits 24–33 of the counter. The copy
      loads at the end of each microcycle and at a write of the PS. In
      device time it equals the counter.
    - An event is a microcycle in device time, and a clock of the PL in
      wall clock (`TICK_MODE` 1 and 2; 0 and 3 are off). In wall clock, a
      carry in a clock without the end of a microcycle stays pending,
      and E1 takes it once at the end of the next microcycle.
    - The PS gives Q, R, D, A, B and M, and can write the four counters
      while the core is stopped, through the registers of version 7
      (decisions 62 and 63). After the configuration of the PL they give
      device time at 40 ns.
    - `ks10_time.sv` has the counters. Its cells are not in the set
      STATE of decision 13: in wall clock they load in each clock, so
      each path from them has one clock.
    Reasons: [`time.md`](../../../docs/time.md). The core needs no divider for MSEC
    COUNT and no register for the last tick; the tick and the count are
    in phase by their structure.
37. **The master reset is one control** (built in step R2c). While the
    core is stopped, `CTRL.MASTER_RESET` sets the microcode address to 0
    and clears RUN, CONTINUE, EXECUTE, 1 MSEC EN, CACHE EN, HALT LOOP,
    the APR flags, NXM ERR, BAD DATA ERR, the bus state of the PL and
    PAGE WRITE EN. No microcycle runs. TRAP EN, I/O DATA CYCLE, the APR
    enables and the page table keep their values. The PS then deposits
    all ones in word 0 and runs to HALT LOOP, as `console_reset` of the
    model does. `Machine::ctrl_master_reset` and
    `ks10_uop_ctrl_master_reset` of the model do the same clears; the
    model also resets its devices. The bus state of the core is I/O
    LATCH, its copy, the pending read and the wait for the PS
    (`ks10_bus.sv`, step R2d). In the core, the microcode address goes
    to 0 as the synchronous reset of its register (`ks10_cra.sv`), and
    the settle time of
    decision 22 starts again. The core has no CRAM RESET, no DP RESET
    and no diagnostic address. Outside the cleared word of the
    microinstruction register, DIAG ADR reads 0 in the model (step R2a).
    The model keeps the cleared word and the diagnostic address for
    `ks10-csl`. Reasons:
    - No assembled word of the four control RAMs selects DIAG ADR. DISP
      00 is only in words of all 0 bits that no word reaches.
    - Only `ks10-csl` uses the CRAM reset, the diagnostic address and the
      diagnostic writes of the model.
    - The cleared word of the model can do a pending page write. It is
      not visible to a supported microcode, so the reset clears PAGE
      WRITE EN and the core needs no diagnostic address.
    - A control bit adds no multiplexer on the address path of the CRA.
      In the routed design of step R2c, each bit of the microcode
      address is a flip-flop with the master reset at its synchronous
      reset input **[measured]** 2026-12-01 (a Tcl query of the routed
      design, [`pl-core-results.md`](pl-core-results.md), "Step R2c").
38. **The core does not count the ticks (2 + `T`)** (a revision of
    decision 2; built in step R2a). `TICKS_LO` and `TICKS_HI`, the
    comparison of the ticks and their report in `ks10-pl` go away. The
    model keeps the count for `ks10-csl`. Reasons:
    - No microword, no device and no function of time reads it; device
      time counts microcycles (decision 36).
    - The core reads the `T` field only for this count. It costs about
      100 flip-flops and 100 LUTs **[estimate]**.
39. **The memory status register is on the PS** (the I/O path built in
    step R2d). The PS answers its I/O reads and writes with the code of
    `ks10-machine` (`ks10_machine::bus`), as for a device. Each ECC
    event stops the core, with the address and the code, so the PS keeps
    the first error as HOLD does. The force check bits and ECC OFF stay
    ([`memory-word.md`](../../../docs/memory-word.md), decisions 4 to 6). The core has
    no check bits before the memory bridge of step R3, so the stop for an
    ECC event comes with that bridge. Reasons:
    - ITS writes the register only with `MOVSI` values (`its.1652`:3423,
      3590, 3626, 21141) **[its]**, and no processor diagnostic writes
      the force bits. So the register is rare on the bus.
    - An I/O cycle already stops the core (decision 6). The core needs no
      register `MEMSTAT`.
40. **Free cleanups, and the warnings of the PS check** (built in step
    R2a). A change that no supported microcode sees and that removes
    logic goes into the commit of its module. The first one: the address
    of `RAMADR` 1 is always AC + ACN. Each `RAMADR` 1 word of the four
    control RAMs has ACALU 62 (ITS 137 words, 136 in each DEC microcode),
    and no word has `RAMADR` 3 or 5. The PS check of decision 12 warns on
    each word that these decisions define and no supported microcode
    has (`cram::warnings` of `ks10-core-uop`):
    - DP depends on D and the DBus takes DP (decision 30). The bits of DP
      outside an inserted byte are not in this class: the words of the
      macro `[]_FE` take them (decision 30), in ITS (0121, 3320) and in
      each DEC microcode (two words);
    - `RAMADR` 7 or `SPEC/FLAGS` with a DBM other than 7 (decision 31);
    - `RAMADR` 1 with an ACALU other than 62;
    - a DISP that selects DIAG ADR (decision 37);
    - SPEC 35, 55 or 75 (decision 32).
    The check has no class for a word that reads an E603 line after a
    word that does not drive it (revised 2026-11-30). The predecessors of
    a word depend on the IR, on DP and on the stack, and the fields do not
    give them. A scan of the paths warned on each supported microcode:
    ITS 1052 and 3111, V117 0473 and 3214, V123 and V130 0473
    **[measured]** 2026-11-30. These paths do not occur. For example,
    `B DISP` at ITS 1614 takes the B field of every word of the dispatch
    ROM, and reaches `RETURN [4]` at 2133 without its `CALL`. Decision 30
    defines the value of an undriven line, so the core and the model
    agree without the warning. The check gives no warning for ITS 262, V117, V123 and V130
    **[measured]** 2026-11-30 (the tests of `cram.rs` and `tests/diag.rs`).
    No program calls the check at a load yet.

Decisions 41 to 57 are the design of step R2e (2026-12-02): the device
stops, the deadline, the watch of the CTY input, the bus requests, the
co-simulation of the device side, the long co-simulation and the
lockstep mode of `ks10-pl`. Steps R2e1 to R2e3 build them ("Plan"). The
labels M1 to M20 are the measurements of
[`pl-core-results.md`](pl-core-results.md), "Step R2e", "Design
measurements".

41. **The device stops come after the edge, and wait for the PS** (step
    R2e2 builds the core part, step R2e3 the register block).
    - The stops DOORBELL, DEADLINE and CTY come in the clock after the
      edge of their word, as the read, WRU and vector stops of step R2d.
      The run does not end there: the core waits with `STATUS.DEV_WAIT`
      1 and `RUNNING` 0.
    - In the wait, the PS does its function with the code of
      `ks10-machine` (decisions 45 and 46). It writes the guest memory
      and each of `BUS_REQ`, `DEADLINE` and `CTY_WATCH` that changes.
      Then it writes `DEV_REPLY` once. Its bit INT10 presets APR flag 31.
    - In the clock after `DEV_REPLY`, the other stop conditions of the
      word apply, as `resume_q` applies them after an I/O answer.
    - From step R3, `IO_WAIT`, `DEV_WAIT` and the interrupt STOPPED rise
      only when the write queue of the PL cache is empty (decision 8).
      Before step R3, `STATUS.QUEUE_EMPTY` is always 1.
    "Stops inside a microcycle" gives the points, and "Run loop" the
    functions. Reasons:
    - In the model, the devices act after each input of the next
      microcycle. `Machine::step_word` does the I/O write (`bus::write`),
      the memory write, the page write and the VMA load, `bus_clock` and
      `io_command`, the inputs of E167 (`bus_next`, `int_next`), then
      `spec` with the doorbell and `run_devices`, and then the loads of
      E167. No input of the edge reads a device effect, and `time_event`
      reads no device state. So the state after the edge, with the
      presets of the PS in the wait, is the state of the model after the
      microcycle.
    - A stop before the edge puts the devices of a NICOND word with an
      I/O read in the wrong order: the model answers the read before the
      devices run. A random word can be such a word (decision 12). The
      stop before the edge also needs the memory write of the word in
      guest memory before the PS writes; after the edge, it is there
      (decision 15).
    - The wait keeps the other stop conditions of the word. A stop that
      ends the run loses them: a new CTRL.RUN loads `RUN_LIMIT` again,
      and the halt rule (`hl_prev`) does not stop again.
    - The pattern and its proofs are those of step R2d: `in_run`,
      `resume_q`, and the properties P4c, P4d and P10 of `ks10_regs`.
    The costs of the point after the edge are in decisions 43, 45 and
    49. Rejected: a stop before the edge (above); a stop that ends the
    run (it loses HALT and LIMIT of the word); CTRL.RESUME with a
    separate INT10 register, or the write of `DEADLINE_HI` as the
    resume (more writes, or two functions on one write).
    Changes:
    - The model: none; the C interface comes with decision 54.
    - `ks10_core`: the registered outputs `o_dev_doorbell` and
      `o_dev_watch`, valid after the edge, and `o_dev_due` (decision 42);
      the inputs `dev_reply` and `dev_reply_int10`. `ks10_seq` keeps a
      flag "the device stop of this word is done", and the next step
      clears it.
    - `ks10_regs`: the state `DEV_WAIT` (decision 48). `ks10-pl`:
      `PlCore` gets `dev_reply`. `tb_ks10` plays the wait (decision 54).
42. **The deadline: `STOP_TIME >= DEADLINE` at a NICOND word** (step
    R2e2).
    - A DEADLINE stop comes only at a `SPEC/NICOND` word that completes
      (`o_nicond`: NICOND and no page fail). The model runs its devices
      only there.
    - The word is due if `STOP_TIME >= DEADLINE`, unsigned, in 64 bits of
      whole nanoseconds. `STOP_TIME` is the time of the word (decision
      43). The model gives each device the same value: `Machine::now` at
      `run_devices`.
    - `ks10_seq` loads `due_q` with the compare in each clock. The run
      control tests `o_nicond` and `due_q` in the check clock, or in the
      clock after an answer. So a `DEADLINE` that the PS writes at a
      read stop of the same word counts. The order is then the read
      stop, the answer and the device stop, as in the model
      (`io_command` before `run_devices`).
    - One device stop for each word: the clock after `DEV_REPLY` does not
      test the deadline, the watch or the doorbell of that word again. A
      new `DEADLINE` at or before `STOP_TIME` stops at the next NICOND
      word.
    - No special value. All ones is the value at power on, at the PL
      reset and for "none". A NICOND word at 2^64 − 1 ns stops, and the
      stop has no effect. `Console::deadline` and `Io::deadline` also
      give `u64::MAX` for "none".
    - `DEADLINE_LO` stages the value, and the write of `DEADLINE_HI`
      stores both. The write is accepted while `RUNNING` is 0: stopped,
      and in each wait. In a run it is lost with BAD_WRITE.
      CTRL.MASTER_RESET does not change it (decision 48).
    Reasons:
    - The D of the PS is the minimum of the device times at which a
      device or the CTY service can change its state (`Console::deadline`,
      `Io::deadline`). Below D, no device acts: 0 violations with the
      watch in each measured run (M3), and 0 misses of the protocol (M5).
    - Each device acts at `now >= t`, so equality must stop. 545 deadline
      stops to IN OPERATION and 2763 to FREE BLOCKS come at `TIME` − D = 0
      (M8). The PS computed a D at or before the time of the word 31
      and 76 times (M8); the next NICOND word then stops.
    - The compare loads a register from registers: `STOP_TIME` holds from
      step to step, and `DEADLINE` changes only while `RUNNING` is 0. The
      cells of `ks10_seq` are outside the multicycle set of decision 13,
      so the compare has one clock, and the run control reads only
      `due_q`.
    Rejected: a stop at any word with `TIME >= DEADLINE` (the model runs
    no devices there); all ones as "never" (a special case in the model
    and the core; one random run in 8 starts near the wrap); the compare
    in `ks10_regs` only (`tb_ks10` tests the core without it); a compare
    at the edge only (it misses a `DEADLINE` written at a read stop).
    Changes: `ks10_seq` gets `due_q` (the output `o_dev_due`) and the
    flag of decision 41, and `ks10_core` the input `deadline[63:0]`.
    `ks10_regs` gets the register, the write rule and the cause.
    `tb_ks10` predicts the stop (decision 54).
43. **`STOP_TIME` is the device time of a stop** (step R2e2 in the core,
    step R2e3 in the register map).
    - A 64-bit register loads `TIME` (whole nanoseconds) at the step of
      each microcycle. It holds the time at the start of the word.
    - In device time, `TIME` does not change between the step and the
      edge: its event is the end of a microcycle, and the PS writes it
      only while the core is stopped (`ks10_time.sv`). So `STOP_TIME` is
      `Machine::now` of the model in that microcycle.
    - The value is the same for each stop: an IO_WRITE stop before the
      edge, and an IO_READ, WRU, VECTOR, DOORBELL, DEADLINE or CTY stop
      after it. At HALT, LIMIT, OPERATOR and STEP, it is the time of the
      last word.
    - The PS reads it as `STOP_TIME_LO` and `STOP_TIME_HI` (0x044, 0x048)
      in the stop record. The live counters `TIME` and MSEC come in
      version 7 at new offsets (decision 57).
    - The PS stamps an input with `INSTRUCTIONS`, not with `STOP_TIME`
      ("Determinism").
    Reasons:
    - After the edge, `TIME` is one increment ahead of `now` of the
      model: `Machine::step_cycle` runs `io_command` in the microcycle and
      then `time_event`.
    - With a fractional increment (decision 36), the PS can compute the
      old value from `TIME` only with its remainder, Q and R: 2 more
      reads and the arithmetic.
    - A load at the step needs no special case for IO_WRITE. A latch at
      the edge would hold the time of the previous word at a write stop.
    - Exact times matter: each of the 246 CH11 events to FREE BLOCKS has
      the time of an XMT read (M9).
    - In wall clock (`TICK_MODE` 2, step R5), `TIME` changes in each
      clock, and the time at the start of the word is the definition.
    Rejected: the PS computes the time from `TIME`; a load at the edge.
    Changes: `ks10_seq` loads the register at the step, and `ks10_core`
    gets the output `o_stop_time`. `ks10_sys` already has the time
    outputs of the core. `ks10-pl` takes the time of a stop from
    `STOP_TIME` (`psbus.rs`, `session.rs`). `tb_ks10` checks
    `o_stop_time` at each stop (decision 54).
44. **DPEB E167 has a device part and an APR part** (step R2e2).
    - The APR part loads the APR line at each edge with `clock_en`, as in
      step R2d. E167 (`latches` bits 8 to 14) is the OR of the two parts.
    - The device part loads the register `BUS_REQ` at each edge with
      `clock_en`, at the answer of a read, WRU or vector stop (the clock
      of `io_reply`), and at a CTRL.MASTER_RESET that ends such a wait
      (decision 48). A write of `BUS_REQ` at a device stop does not load
      it; the next edge does. "Stops inside a microcycle" has the table
      of the edges.
    - `BUS_REQ` has the form of `Io::requests`: level n in bit 7 − n
      (`level_bit`). It is accepted while `RUNNING` is 0, and lost with
      BAD_WRITE in a run. Its value at power on and at the PL reset is 0.
      CTRL.MASTER_RESET clears it after the load of the same clock.
    - The model does not change. Its record gets the field `io_bus_req`:
      `Io::requests` at `bus_next`, after the I/O cycles and before the
      devices of the word (step R2e1).
    Reasons:
    - A vector cycle drops the request of its device in `io_command`
      (`Io::vector`). Every vector cycle changed the requests: 317 to IN
      OPERATION and 915 to FREE BLOCKS (M10). The core of step R2d
      latches E167 before the PS answers. Without the second load,
      `latches` differs after each answered vector cycle.
    - A read can change the requests too (a DZ RBUF read), but no run had
      one (M7, M10). The rule covers each read, so the core needs no
      knowledge of the devices.
    - A master reset in a read wait ends the word without an answer.
      INTERRUPT REQ of the next edge takes E167 from before the clock
      (`int_next`), so the load at the reset is necessary.
    - `Machine::ctrl_master_reset` runs `Io::reset`, which clears the
      status of each adapter, so `Io::requests` is 0. The clear covers a
      PS that does not write `BUS_REQ` after a reset.
    - The cost is 7 flip-flops and a multiplexer of 7 bits. The paths of
      the second load start at registers of the register block and have
      one clock, as the answer of step R2d.
    Rejected: a change of the model under decision 28 that latches
    `bus_next` before `bus::write` and `io_command`. To IN OPERATION,
    E167 then differs in 317 words, each with the PI system off, and the
    end state is equal (M11). PI10 turns off the PI system before the WRU
    cycle **[microcode]** (`inout.50`, `PI10`, "TURN OFF PI SYSTEM / TILL
    WE ARE DONE"). But the DEC microcodes were not read, and no run had a
    read that changes the requests with the PI system on. So it is not
    shown that no supported microcode sees a difference.
    Changes: `ks10_apr` gets the two parts, the loads at `io_reply` and
    at the reset in a wait, and the input `bus_req[6:0]`; `latches` stays
    the OR. `tb_ks10` writes `io_bus_req` of the record at an I/O stop.
    `ks10-pl` writes `Io::requests` of the PS before each `IO_REPLY_HI`
    and `DEV_REPLY`, if it changed. "Registers" has the load of E167 at
    a checkpoint.
45. **The effects at a DEADLINE or CTY stop** (step R2e2 in `tb_ks10`,
    step R2e3 in `ks10-pl`).
    - In `DEV_WAIT` after a NICOND word, the PS does what
      `Machine::run_devices` does, in its order: `Console::run` with
      `STOP_TIME` and `INSTRUCTIONS` − 1, `Io::poll`, and `Io::run_events`
      if events are pending. Then it writes the device writes to guest
      memory, the device registers that change, and `DEV_REPLY` with
      INT10 = the result of `Console::run`. "Run loop" lists the steps.
    - INT10 presets APR flag 31 in the clock of `DEV_REPLY`, as
      `Machine::int_10` sets it after the inputs of E167. So APR INT REQ
      from it reaches E167 at the next edge on both sides.
    - At a DOORBELL stop, INT10 is 0: the doorbell never gives INT 10.
    - Whether a device read with corrected data sets APR flag 29 is open
      ([`unknowns.md`](../../../docs/unknowns.md); step R5). Until it is decided, a
      record with `events` bit 1 ends a run as NOT RUN, and the core has
      no preset for flag 29. The guest memory of the system has no check
      bits before step R3.
    Reasons: these are the steps of `run_devices` in its order. The model
    runs them before its instruction count increases
    (`instruction_boundary`), and `INSTRUCTIONS` of the core has already
    counted the word. `Console::run` uses the count only for
    `last_output_at`. INT 10 is the only effect of the CTY service on the
    state of the processor.
    Changes: `ks10_apr` presets flag 31 at `dev_reply` with
    `dev_reply_int10`. The register map gives `DEV_REPLY.INT10` (bit 0),
    and the note of `INSTRUCTIONS`: at a DEADLINE or CTY stop, it counts
    the word of the stop. `ks10-pl` gets the stop service (decision 56).
    `tb_ks10` takes INT10 from `events` bit 0 of the record.
46. **The doorbell stop** (step R2e2).
    - The condition is `SPEC/APR FLAGS` with DP 25 = 1 and APR flag 25 =
      0, in a word with `clock_en`. The flag loads at the edge, and the
      stop comes after it, in `DEV_WAIT`.
    - The PS calls `Console::doorbell` with `STOP_TIME`, writes the new
      `DEADLINE`, and writes `DEV_REPLY` with INT10 0. No state of the
      core changes.
    - A doorbell is never in a NICOND word: APR FLAGS (23) and NICOND
      (15) are two values of the one field `SPEC` **[microcode]**
      (`ks10.47`, `SPEC/`). So a doorbell and a deadline never meet in
      one word.
    Reasons:
    - The gate gives the rule of the model. The model returns before
      `spec` in a page fail, stops ("unmodelled") on `MULTI SHIFT` with a
      special function, and tests the rise against the flags before the
      presets of flags 27 and 28. `clock_en` (no page fail, no `MULTI
      SHIFT` with the clock off) covers both cases. The `doorbell` of the
      core of step R2d has no gate.
    - `Console::doorbell` sets the time of the service to the time of the
      word plus `OUTPUT_DELAY`, if no service is pending. So the PS needs
      the time of the word, and then a new deadline.
    - The 1 ms DZ poll hides a missing doorbell stop: `OUTPUT_DELAY` and
      `CHAR_TIME` are both 1 ms. DSKEC without the doorbell stop has 0
      misses with a poll of 1 ms, and 331 with 50 ms (M13). So the
      co-simulation checks each stop, not only the effects (decision 54).
    Changes: `ks10_apr` gets the gate, and `ks10_core` gives
    `o_dev_doorbell` in place of `o_scope`. CAUSE DOORBELL (6) exists in
    version 5.
47. **`CTY_WATCH` stops after a processor write of word 32** (step R2e2).
    - `CTY_WATCH` (0x0B0) has ADDRESS (bits 21:0, physical) and ENABLE
      (bit 31). The PS sets ENABLE 1 and ADDRESS 32 only while host input
      waits (`Console.input` not empty): the model reads word 32 only
      then (`Console::deadline`).
    - A hit is a processor write to ADDRESS while ENABLE is 1: the write
      of a word that completes a write cycle, with no page fail and no
      NXM. An RPW write counts (`mem_write` of `ks10_mem` has the rule of
      the model). A GUEST write of the PS does not count.
    - A hit sets a pending bit at the edge of the writing word. The first
      NICOND word from that word on stops with CAUSE CTY, after its edge,
      in `DEV_WAIT`. The writing word counts if it is a NICOND word.
    - A device stop of a NICOND word (DEADLINE or CTY) and
      CTRL.MASTER_RESET clear the pending bit. A write of `CTY_WATCH`
      does not change it. The writes are accepted while `RUNNING` is 0.
    - The function of the PS is that of a DEADLINE stop (decision 45).
    Reasons:
    - `Console::deadline` depends on word 32. If the processor clears
      word 32 after the PS computed D, the next character can be due at
      once (`Console::poll`). The PS cannot see the write without a stop.
    - Without the watch, the ITS boot has 1 violation: at instruction
      1 150 222, a CTY input character, INT 10 and a device write came
      972 720 ns before D (M4). With the watch, each measured run has 0
      violations (M3).
    - A write of `CTY_WATCH` that cleared the pending bit would lose a hit
      of the same word when the PS writes the register at a read stop.
    - The cost: 5 to 28 stops for each workload (M6), 22 address bits and
      a comparator.
    Rejected: a retry of the host input, in which `Console::deadline`
    ignores word 32 and the 8080 tries again after `INPUT_GAP`. It also
    gives 0 violations (M12). But it changes `Console` in `ks10-machine`,
    so the console timing of `ks10-core-soft` and the documented counts
    of the boot change: the "g" of the boot comes 4405 instructions
    later. A poll of word 32 at a fixed period is not exact.
    Changes: the compare at the write request of `ks10_seq` (in
    `ks10_mem` or `ks10_core`), the pending bit, the output
    `o_dev_watch`, and the inputs `watch_en` and `watch_addr`. CAUSE CTY
    (7) exists; CAUSE WATCH (9) stays for the watch of the operator (step
    R5). `tb_ks10` predicts a hit from `writes` bit 1 and `mem_address`
    of the record.
48. **The order of the causes, and the run control in a wait** (step
    R2e2 in the core, step R2e3 in `ks10_regs`).
    - In the check clock after an edge, or in the clock after an answer,
      the first condition gives CAUSE: the I/O cycle (IO_READ, WRU,
      VECTOR), DOORBELL, DEADLINE, CTY, HALT, LIMIT, OPERATOR, STEP.
      IO_WRITE comes before the edge. DOORBELL, DEADLINE and CTY give
      `DEV_WAIT`; the others apply in the clock after `DEV_REPLY`.
      DEADLINE and CTY in one word give one stop with CAUSE DEADLINE.
    - This is the order of the effects in `Machine::step_word`: the I/O
      write, the read command, the doorbell, the devices.
    - The term of the device stop is combinational from registers, so
      the wait is in force from the check clock that finds the condition:
      `dev_stop = after & !io_cmd & !dev_done & (o_dev_doorbell |
      o_nicond & (o_dev_due | o_dev_watch))`. `in_run` includes it, as
      it includes a read stop in step R2d: `in_run = io_waiting |
      dev_wait | (running & !stop_here) | (after & dev_stop)`. The clear
      of the held requests at a stop takes the condition `!(after &&
      (io_stop || dev_stop))`. The register `dev_wait` sets in the clock
      that finds the condition, and clears in the clock of the pulse of
      `DEV_REPLY`; `STATUS.DEV_WAIT` shows it. STOP
      and HALT_NOW are held in each clock of `DEV_WAIT`, in the clock
      that decides the device stop, in the clock of the write of
      `DEV_REPLY` and in its pulse clock. After `DEV_REPLY`, HALT_NOW
      stops at once with CAUSE OPERATOR. STOP stops at once after a
      NICOND word; after a DOORBELL stop, it waits for the next NICOND
      word or the halt loop.
    - In a wait, the PS can write the guest memory (not in the wait of
      an I/O write), the device registers, the reply, STOP, HALT_NOW and
      `IRQ_EN`. Each other write is lost with BAD_WRITE. The state ports
      are lost in each wait, also in a read wait. "Registers" has the
      table, and "Verification", "Formal proofs", the properties of the
      proof of `ks10_regs`.
    - CTRL.MASTER_RESET in a read, WRU or vector wait ends the wait, as
      in step R2d. In that clock, the device part of E167 loads `BUS_REQ`,
      `ks10_sig` takes the record of the word (decision 49), and then
      `BUS_REQ` clears.
    - CTRL.MASTER_RESET in `DEV_WAIT` is lost. To reset, the PS writes
      CTRL.HALT_NOW, then `DEV_REPLY`, waits for `RUNNING` 0 and
      `DEV_WAIT` 0, and then writes CTRL.MASTER_RESET.
    - After each master reset, the PS writes `BUS_REQ`, `DEADLINE` and
      `CTY_WATCH` of its devices before the next RUN or STEP. The reset
      clears the pending watch and the flag of the device stop of the
      word.
    - In step mode, a device stop gives `DEV_WAIT`, and the step ends
      with CAUSE STEP after `DEV_REPLY`. The interrupt STOPPED is 1 in
      `DEV_WAIT`, because `RUNNING` is 0.
    - A STATUS read that the PS starts after the write response of
      `IO_REPLY_HI` or `DEV_REPLY` shows `RUNNING` 1 or the cause of a
      later stop. `ks10_regs` holds the write response of a reply until
      the clock after the reply reaches the run control. In step R2d,
      the response can come two clocks before `running` is 1, and only
      the time of a register read makes the PS see the new value.
    Reasons:
    - The PS cannot know in which clock its write arrives, so no clock of
      a run loses STOP or HALT_NOW (the rule of step R2d, "Step R1c").
    - The signature takes a word after its last answer (decision 49). A
      write of the state in a wait would enter the record of that word,
      and the model takes its record before any write between
      microcycles.
    - A read needs a word from a device, and the master reset is the way
      out when the PS has none. A device stop needs no word from a
      device, so the PS can always reply. At a device stop the model has
      completed the word, with its device writes, the change of the
      console and INT 10, so each side completes the word before the
      reset.
    Rejected: a master reset that ends `DEV_WAIT` (the PS function is
    still necessary before it, and a second sample rule); a master reset
    lost in each wait (it changes the rule and the tests of step R2d).
    Changes: `ks10_regs` (`dev_wait`, `dev_stop`, `in_run`, the clear
    rule, the writes in a wait, the reset in a wait, the write response
    of a reply); the register map (the text of CAUSE, of CTRL and of each
    register of the table in "Registers", and the rule of the STATUS
    read after a reply); the proof of `ks10_regs` ("Verification",
    "Formal proofs"); the selftest of `tb_ks10_sys`; `FakeKs10` of
    `ks10-pl`.
49. **The signature and the trace take a microcycle after its last
    wait** (step R2e3).
    - `ks10_sig` takes the record of a microcycle in the check clock if
      the microcycle has no read, WRU, vector or device stop. Otherwise
      it takes it in the clock after the last answer (`IO_REPLY_HI` or
      `DEV_REPLY`), or in the clock of a CTRL.MASTER_RESET that ends a
      read, WRU or vector wait, with the device part of E167 from
      `BUS_REQ`. The trace entry follows the same rule.
    - The record outputs of the core (`o_apr_flags`, `latches`) show the
      values after the presets.
    Reasons:
    - `apr_flags` (INT 10) and `latches` (E167) are fields of the
      signature (`spec/capi.toml`, `[signature]`). The record of the model
      has the values after the presets. In step R2d, `ks10_sig` samples
      in the check clock.
    - In step R2d, no field of the signature changes at a read answer:
      I/O LATCH is in `bus`, which is not a field of the signature. So
      the signatures of the cases and the texts of `make cosim-sys` do
      not change, except for the doorbell case (decision 50).
    - A master reset in a wait has no answer clock. Without the third
      rule, the chain of the core would lack that word.
    Changes: `ks10_sig` and `ks10_sys` (the sample strobe, and the value
    of E167 from `ks10_regs`), and the selftest of `tb_ks10_sys`. The
    device programs of decision 54 are the tests of the gate.
50. **The scope goes away** (a revision of decision 24; step R2e2 in the
    core and `tb_ks10`, step R2e3 in the register map and `ks10-pl`).
    - Step R2e2 replaces `o_scope` of `ks10_core` with `o_dev_doorbell`.
      Until step R2e3, `ks10_sys` gives the doorbell stop to the run
      control as SCOPE, because register map version 5 stays.
    - Step R2e3 removes `scope` of `ks10_sys`, `scope_st`, `scope_stop`
      and CAUSE SCOPE of `ks10_regs`, and `STATUS.SCOPE` (bits 17:16
      read 0). The CAUSE value 17 is retired.
    - The doorbell case becomes a normal case. It must stop with
      DOORBELL in the microcycle in which the model sets APR flag 25, and
      the run must then continue equal.
    - A new case keeps the test that NOT RUN fails: an I/O read of
      controller 0 other than the console register and the memory status
      register, at which the model stops (`bus::read`). `tb_ks10` must
      end it with NOT RUN and exit status 1, and the Makefile checks
      that status. `ks10-pl` runs it with `--not-run-case`. It replaces
      the scope case in `make cosim`, `make cosim-sys` and session 4 of
      the board procedure ("Step R1c").
    - DSKEC on V117, V123 and V130 under SUBSM moves into the programs of
      `make cosim-diag` that must pass: "END PASS 1." with no "ERROR". It
      passes at 64 Ki words on the model (M18).
    - `ks10-pl` loses the scope options (`--scope-case`,
      `--scope-as-normal`) and their functions: `ScopeCase`,
      `expect_scope`, `scope()`, `model_scope()`, `scope_event()`,
      `case_fast_scope()`, `Status.scope` and `Target::Scope` of
      `fake.rs`, with their uses in `tests/session.rs`. The doorbell case
      joins the normal list. `lockstep::in_scope` becomes the check "a
      device effect of the model only at a device stop of the core": a
      device effect of the model at a word where the core did not stop
      is a difference. `Target::Scope` becomes a fault on CAUSE or on a
      device effect.
    - `make cosim-sys` and `cosim-sys-quick` replace `--quick
      --scope-case DOORBELL` and `--scope-as-normal` with `--quick
      --not-run-case`, with its own expected text, and with the lockstep
      sessions (decision 56).
    - The random words of `tb_ks10` lose their bias against `SPEC/APR
      FLAGS`. The coverage report counts the doorbell stops and the
      answered vector cycles.
    - The formal proof of `ks10_regs` loses its assumption on `scope`,
      and gets the properties of decision 48.
    Reason: the scope was for the steps before the core had the CTY
    path. After step R2e, a stop of the model (NOT RUN) is the only end
    outside the core, and the testbench and `ks10-pl` treat it as a
    failure. The new case keeps that test.
51. **The console data word stays on the PS** (a revision of decision
    10; the answer exists since step R2d).
    - The PS keeps the console data word in `ConsoleRegister` of
      `ks10_machine::bus`. An I/O read of 0,,200000 stops the core as any
      I/O read, and `bus::read` answers it (`psbus.rs`).
    - I/O DATA CYCLE stays in `CSL` in the PL. The record compares it,
      and the PS keeps a copy for its answer.
    - `CSL_DATA_LO` and `CSL_DATA_HI` (0x074, 0x078) stay free.
    Reasons:
    - The microcode reads the register only at CONT after SKIP EXECUTE
      **[microcode]** (`inout.50`, `CONT`: `#/200000, HOLD LEFT ; OF CSL
      REGISTER`; the same word in the V130 listing `ks10.mcr` of
      KS10FPGA, source line 7898).
    - Each workload reads it once for each start of a program and never
      writes it (M14): the ITS boot 1 read in 520 million instructions,
      SMCPU 21 or 23.
    - A read stop costs about 1.1 µs **[estimate]** (M20). The register
      in the PL saves about 0.9 µs for each EXECUTE **[estimate]**, and
      it needs 36 bits of register, a local answer in `ks10_bus` with the
      exact decode of `bus::read`, and a second answer path in `tb_ks10`
      and `psbus.rs`.
    - The console register keeps one definition, in `ks10-machine`. On
      the KS10, the data word of the 8080 ports 102 to 112 is the
      console register **[manual]** (MP00540 CSL4 rev C, E90, E106;
      [`csl-model.md`](../../../docs/csl-model.md)). So the 8080 changes it at each
      deposit (`cmds.m80`, `DMINT`) and at each CTY character
      (`hcore.m80`, `TENCHR`) **[its]**. The high-level console sets it
      only at EXECUTE. No measured workload reads it outside EXECUTE
      (M14).
52. **WRU and vector cycles keep their stop** (steps R2e to R4).
    - The PL does not answer a WRU cycle by itself. Step R5 decides it
      with the stop time measured on the board ("Open items").
    Reasons (M15; the cost of a stop from M20):
    - WRU and vector stops are 5.4 % and 0.6 % of the stops of the ITS
      boot to the login: about 101 in each second of device time, about
      0.11 to 0.16 ms in each second **[estimate]**.
    - The quiet ITS has 66 in each second, about 0.07 to 0.11 ms in each
      second **[estimate]**. DSKDA has 972 WRU cycles in each second,
      about 1.1 to 1.6 ms **[estimate]**. The largest rate is a burst from
      the login to FREE BLOCKS: 1241 in each second over 59 ms, about 1.4
      to 2.0 ms in each second **[estimate]**.
    - 89.6 % of the WRU cycles to FREE BLOCKS have a zero answer. `Io::wru`
      and `Io::requests` read the same sources, so a zero answer
      corresponds to a clear level bit in `BUS_REQ` (read in the code, not
      measured). An answer in the PL is thus possible later: zero if the
      level bit is clear, else a stop.
    - The costs are small against those of the deadline stops (M2, M20).
53. **The additions of device times in `ks10-machine` wrap** (step
    R2e1).
    - They use `wrapping_add`, as `TIME` wraps: `now + OUTPUT_DELAY` and
      `now + INPUT_GAP` (`console.rs`), `now + DELAY` (`rh11.rs`,
      `tm03.rs`), `now + REWIND_TIME` (`tm03.rs`), `last_poll +
      CHAR_TIME` and `busy_until` (`dz11.rs`), and `now + XMT_TIME`
      (`ch11.rs`). Each gets a unit test near `u64::MAX`.
    - `Io::shift_time` keeps its clamp: it moves a checkpoint between two
      time bases, and it does not panic.
    Reasons:
    - A guest must not crash the emulator ([`AGENTS.md`](../../../AGENTS.md),
      "Rules for the emulator (Rust)"). With the overflow checks of the dev
      profile, these additions panic: in the tests of `make check` and in
      a debug build of `neoks10`. `tb_ks10` links the release build of
      `ks10-capi`, so there the sums wrap without a message.
    - The random runs of `make cosim` start `TIME` near its wrap in 1 run
      of 8, and they reach `run_devices` and the doorbell of the model.
    - The behaviour of the devices after the wrap is not a goal: 2^64 ns
      is 584 years. The core and the model see the same deadlines,
      because the testbench takes D from the model. No count changes.
    Rejected: `saturating_add` (also no panic, but a second rule beside
    the wrap of `TIME`).
54. **The co-simulation plays the PS with the effects of the model**
    (step R2e1 in the model and the C interface, step R2e2 in `tb_ks10`).
    - `tb_ks10` serves each stop of the core with the effects of the
      model, as it does for the I/O answers. The model is the authority.
    - The C interface (`spec/capi.toml`) gets `ks10_uop_device_deadline`
      (`Machine::device_deadline` and the watch in the form of
      `CTY_WATCH`), `ks10_uop_bus_requests`, `ks10_uop_cty_output`,
      `ks10_uop_script_answer`, `ks10_uop_script_tick`,
      `ks10_uop_attach_disk`, `ks10_uop_boot_disk_load` (the disk part of
      BT, from a split of `boot_disk_with`) and
      `ks10_uop_set_console_data`. The record `ks10_ucycle` gets
      `io_bus_req` and `io_deadline`: the requests and the deadline after
      the I/O cycles of the word and before its devices. A NICOND word
      with an I/O cycle needs both, because its read stop comes before
      its devices.
    - The testbench keeps t0, D, W and R: the device time at the start of
      the next microcycle, and the deadline, the watch and the requests
      that it gave the core last. They change only at a stop of the core,
      or at a change of the model between microcycles: a `set_time`, a
      master reset, a script input, the disk load. So a missing stop
      shows as a difference.
    - "Verification", "The device side", gives the stop check, the effect
      check, the start of the ITS boot, the directed cases and the device
      programs.
    - `emu/ks10-core-uop/tests/deadline.rs` runs the protocol of the PS
      on `Stepper` with no core, and counts the misses. It must give 0 on
      the ITS boot to IN OPERATION (`make microcode`), DSKEC on V117 and
      DSKAI on ITS (`make diag-uop`). Three negative runs must report
      misses: the ITS boot without the watch (the violation of M4), the
      ITS boot without a new D after the I/O stops, and DSKEC without the
      doorbell stop with a DZ poll of 50 ms (M13). The period of the DZ
      poll is a test setting of `Dz11`: 1 ms by default, and not state of
      a checkpoint.
    Reasons:
    - An effect check alone does not find a missing doorbell stop that
      the DZ poll hides (decision 46, M13). The stop check does.
    - With the watch, each measured run has 0 violations and 0 misses (M3,
      M5). So `ks10-machine` needs no change of behaviour for step R2e.
    - The device programs kill the mutants of the loads of E167, of the
      sample point of decision 49 and of the INT10 preset. The ITS boot
      covers the same, but only in `make cosim-long`, which `make mutate`
      does not run.
    Rejected: devices of the PS beside the model in `tb_ks10`. That is
    the lockstep mode (decision 56). In `tb_ks10`, it would test the code
    of `ks10-machine` twice and add no check of the core.
55. **`make cosim-long` compares the long programs at each microcycle**
    (step R2e2).
    - It is a separate target, outside `make cosim` and `make verify`.
      Step R2e2 adds it to [`AGENTS.md`](../../../AGENTS.md), "Build and
      verification", with a row for steps R2e and R2f and for a change in
      `rtl/ks10` to the stops, the bus, E167, the APR flags or the time
      base.
    - It has one build of `tb_ks10`: 3 clocks and the fill 0 (the board
      build), `MEM_WORDS` 524 288 in the core (`-GMEM_WORDS=524288`) and
      in the testbench (`-DKS10_TB_MEM_WORDS`, an override of
      `MEM_WORDS` in `tb_ks10.cpp`), `-O3`, and a Verilator control file
      `tb/ks10/cosim_long.vlt`. That file gives `public_flat_rd` to the
      arrays of the 2901 registers (`r` of `ks10_alu`), the stack (`stack`
      of `ks10_cra`) and the page table (`pt_left`, `pt_right`), and the
      testbench reads them without an `eval` of the read ports. The RTL
      does not change. The long build still compares the Q port, index
      17 and the RAM file port; `make cosim` and `ks10-pl` test the
      other ports.
    - The runs are parallel jobs ("Verification" has the table): about
      3060 million microcycles in 29 jobs. `KS10_COSIM_LONG_PASSES=1`
      ends each SUBSM program at "END PASS 1.". Without `KS10_ITS_DISK`
      or the files of `make diag`, a run prints SKIPPED.
    - DSKDA runs at 512 Ki words, where it skips its NXM test. Below 256
      Ki words that test fails on the model. Step R2e1 found no source
      that shows the data path of the model wrong, so the case stays
      open ([`discrepancies.md`](../../../docs/discrepancies.md)), and the narrowed
      check applies: 512 Ki words here, INHNXM on the board.
    Reasons:
    - At 268 500 microcycles in each second (M17), the runs take about
      3.2 CPU hours **[estimate]**. At `-j8` on a quiet host, the wall
      time is that of DSKDA, about 56 min **[estimate]**, and about 1.9
      times more on a loaded host (M17). With the build of `make
      cosim-diag`, DSKDA alone takes about 102 min **[estimate]**. If
      DSKDA does not fit in 2 hours, it runs with 1 clock: 2.6 times
      faster (M17).
    - The compare of the page table through the port costs 512 `eval`
      calls after each page write, about 64 µs **[estimate]**. DSKEA has
      3 147 627 page writes (M16): about 200 s.
    - Each run starts from power on, with no checkpoint; the longest run
      takes about 1 hour. A copy of the state into Verilator through
      public signals could give a difference that is not a fault of the
      core.
    - The memory of the testbench is a `std::vector`: 512 Ki words take
      4 MiB. 64 Ki words are only the limit of the block RAM of the
      board.
    Rejected: 1 clock for all runs (the board and the lockstep sessions
    use 3; it stays an option and the fallback for DSKDA); "END PASS 1."
    by default (it narrows the check SMCPU of the Plan, and saves no
    wall time).
56. **The lockstep mode of `ks10-pl`** (step R2e3).
    - The command is `ks10-pl lockstep IMAGE... [--load-cram FILE]
      [--period N] [--switches LH,RH] [--build HEX] [--sim TB]`. Each
      IMAGE is the text of `examples/diag_image.rs`, which `tb_ks10
      --diag` reads too. The image files stay in `build/`, because they
      hold third-party words.
    - One session runs its images in order from one power on, with one
      microcode. Before each image, both sides get the master reset, all
      ones in word 0 and the run to the halt loop.
    - The core runs at full speed between stops, with `RUN_LIMIT` N
      (1000 by default, below the depth of the trace). At each stop, the
      PS steps the model to the same microcycle, compares, and serves the
      stop with its own devices (`PsBus` and a `Console` of
      `ks10_machine`). The devices of the PS are the authority, as in
      `neoks10 --cpu pl`. The model runs beside them with its own devices.
    - One module of `ks10-pl` (`service.rs`) serves the I/O stops and the
      device stops of decisions 45 and 46, for `cases` and for
      `lockstep`. `FakeKs10` and `tests/session.rs` use the same rules.
    - `plio::sim` gets a command "clock until `RUNNING` is 0, the
      interrupt, or N clocks", which `PlCore::wait_stop` uses on the
      Verilator model.
    - "Verification", "The lockstep mode", gives the start, the compares,
      the memory of the PS devices, the script and the sessions.
    Reasons:
    - Independent devices and a compare at each stop test the deadline
      computation of the PS, which `neoks10 --cpu pl` needs in step R5.
      `tb_ks10` already gives the check with the effects of the model.
    - The start of `tb_ks10 --diag`, with no EXECUTE, is necessary at 64
      Ki words. The DEC microcode writes its halt status block at
      HSBADR, 376000 by default **[microcode]** (V117 listing `KS10.MCR`
      of the diagnostic tape, source line 2047: `[AR]_0 XWD [376000]
      ;ADDRESS OF HALT STATUS`). That is above 64 Ki words, and with the
      EXECUTE start each V117 program stops at 1065 (M18).
    - With one image for each session, step R2e3 needs about 18 loads of
      the bitstream, and step R2f again.
    - A run of 2 000 000 microcycles on the Verilator model takes 126.9 s,
      because each clock needs a round trip of the pipe (M19). DSKEC
      (18.16 million microcycles, M17a) would take about 19 min for each
      build without the new command **[estimate]**.
    Rejected: the model as the authority, with the PS replaying its
    effects (the check of `tb_ks10` again); the devices of the PS as the
    authority, with the model replaying them (a new mode of `Machine`);
    the EXECUTE start; one image for each session; the stop service in
    `lockstep` only (`cases` needs it for the doorbell case and the
    device programs).
57. **Register map version 6 in step R2e, version 7 in step R2f.**
    - Version 6 (step R2e3) has the registers that the lockstep mode
      needs, at the offsets of the plan of version 1 that version 5
      leaves free: `STOP_TIME`, `BUS_REQ`, `DEV_REPLY`, `DEADLINE`,
      `CTY_WATCH` and `STATUS.DEV_WAIT`. `STATUS.SCOPE` goes away.
      "Registers" has the table.
    - `INSTRUCTIONS` gets the note "at a DEADLINE or CTY stop, it counts
      the word of the stop". CTRL does not change. The texts of the
      registers give the writes in a wait and the rule of the STATUS
      read after a reply (decision 48).
    - Version 7 (step R2f) has the time base: `TICK_MODE`, the live
      `TIME` and MSEC counters with their remainders, the increments Q, R,
      D, A, B and M, and the writes of the four counters. Step R2f also
      decides whether CTRL.TICK stays.
    Reasons:
    - The lockstep sessions on the board need the registers of step R2e.
      Steps R2c (version 4) and R2d (version 5) also brought their
      registers with their sessions on the board.
    - Each step then has the size of step R2c or R2d. Step R2d alone
      needed three rounds of synthesis.
    - The board tests the deadline computation of the PS one step
      earlier.
    - The cost: two versions of the register map, two rounds of
      synthesis and of board sessions, and the proof of `ks10_regs` in
      both steps.
    Rejected: all the registers in step R2f (one version, but step R2f
    gets the size of steps R2c and R2d together, and the deadline
    computation of the PS stays untested until then).
58. **A PL reset keeps the device wait** (2026-12-03, step R2e3).
    - A PL reset does not end `DEV_WAIT`, as it does not end an I/O
      wait. `resume_q` keeps its value through a PL reset.
    - The clock that finds a device stop counts as a wait for the
      writes of the PS.
    - `DEADLINE` has no read latch. `CTY_WATCH` is 0 after a PL reset.
    - If a PL reset comes in the clock that finds a device stop,
      `STATUS` shows `DEV_WAIT` 1 and CAUSE NONE. CAUSE has no defined
      value then. `DEV_REPLY` ends the wait and continues the run.
    Reasons:
    - The rules are those of the I/O wait of step R2d, so the PS has one
      recovery for both waits.
    - The state with CAUSE NONE needs a PL reset in one clock. A cover
      task of the proof of `ks10_regs` reaches it in 7 steps with that
      reset, and not within 30 steps without it **[measured]**
      2026-12-03 (SymbiYosys, task cover, depth 30).
    - Only the PS changes `DEADLINE`, so its two halves cannot change
      between two reads.
    Rejected: CAUSE set together with `DEV_WAIT` in the clock of a PL
    reset (a change of `ks10_regs`, a new synthesis and all the rows
    again for a state that only a PL reset in one clock gives).
59. **`ks10_core` gives the APR part of E167** (2026-12-03, step R2e3).
    The new output `o_bus_req_apr` carries the APR part of the bus
    requests. Nothing in the core behaves differently.
    Reasons:
    - At a master reset that ends a read wait, the record of decision 49
      carries E167 as the APR part OR `BUS_REQ`. `o_latches` has only
      the OR of both parts, so the APR part cannot come from it.
    - A hand mutant that leaves out the APR part fails the selftest of
      `tb_ks10_sys` with the fill a5a5a5a5a5 **[measured]** 2026-12-02.
    Rejected: the record without the APR part (it then differs from the
    model).
60. **The lockstep mode clears the guest memory before each image**
    (2026-12-03, step R2e3). This adds to the start of decision 56.
    Both sides set each word that is not 0 to 0 before the master
    reset of the image.
    Reasons:
    - Each program of `tests/diag.rs` and of `tb_ks10 --diag` starts
      with a memory of 0.
    - Without the clear, DSKAB passes at once with the PASCNT of DSKAA
      **[measured]** 2026-12-02 (`ks10-pl dry-run lockstep`). The test
      `emu/ks10-pl/tests/lockstep.rs` fails without the clear.
    Rejected: one image for each session (decision 56 rejects it).
61. **The pass `step` of `--quick` leaves the device programs out**
    (2026-12-03, step R2e3). The full sessions, and the pass `fast` of
    each session, run the device programs.
    Reasons:
    - The CTY program has about 25 000 microcycles. In step mode on the
      Verilator model, it makes a quick session take about 69 s instead
      of 19 s **[measured]** 2026-12-02.
    - The pass `fast` gives the same device stops and effects. The pass
      `step` compares the same microcycles one at a time.
    Rejected: the device programs in each pass (the time of
    `cosim-sys-quick` and of `make mutate`).
62. **Register map version 7: the time base registers** (2026-12-03,
    step R2f).
    - `VERSION` is 7. Version 7 keeps the registers of version 6 and adds
      `TICK_MODE` at 0x01C, the counter registers `MSEC`, `MSEC_REM`,
      `TIME_REM`, `TIME_LO` and `TIME_HI` at 0x104 to 0x114, and the
      increment registers `INC_Q`, `INC_RD`, `INC_A`, `INC_B` and `INC_M`
      at 0x118 to 0x128. "Registers" has the table.
    - The reset values are the increments of 40 ns, the default of the
      model (`Increment::default`, `DEFAULT_UCYCLE_NS` of
      `emu/ks10-machine/src/time.rs`). A unit test of `ks10-pl` compares
      the reset values of `spec/regmap.toml` with `Increment::default()`.
    - The field `reset` of `spec/regmap.toml` is the value after the
      configuration of the PL. The description of each of the 11
      registers says that a PL reset does not change it (decision 63).
      The descriptions of `BUS_REQ`, `DEADLINE` and `CTY_WATCH` give
      their values after a PL reset in the same way.
    - A read of `TIME_LO` latches `TIME_HI`, as for the other 64-bit
      values. `TIME_REM`, `MSEC` and `MSEC_REM` have no latch. The four
      values agree with each other only while no event comes: with
      `TICK_MODE` OFF, or in device time while `RUNNING` is 0.
    - A write of `MSEC`, `MSEC_REM`, `TIME_REM` or `TIME_LO` goes to a
      staging register. The write of `TIME_HI` stores the four counters
      in one clock, from the staged values and the written value: the
      write port of `ks10_time` (`time_we`). The PS writes the five
      registers, `TIME_HI` last, for example in one burst of five beats
      from 0x104. A read gives the live value, not the staged value.
    - A staging register keeps its value after a store. A store after
      writes of `TIME_LO` and `TIME_HI` alone thus takes the old staged
      values of `MSEC`, `MSEC_REM` and `TIME_REM`. The text of `TIME_HI`
      says this.
    - In `ks10_regs`, each `_LO` read names its own hold register. A read
      of `TIME_LO` thus does not change the hold register of
      `STOP_TIME`.
    - The plan of version 1 had the registers of the memory bridge at
      0x104 to 0x124. Step R3 gives them other offsets.
    Reasons:
    - The core has one write port for the four counters (decision 36).
      One store keeps the counters and their remainders together. The
      tick of the core and the tick of the model then come in the same
      microcycle after the write.
    - "The write of `_HI` stores" is the rule of `DEADLINE` and of the
      words of 36 bits. The PS has one rule for each written value.
    - The PS reads the counters at a stop or with the time base off. A
      latch of all four values costs 90 flip-flops and a second rule for
      a read in wall clock. Step R5 has no read of all four in a run, and
      a checkpoint in wall clock first sets `TICK_MODE` OFF.
    - The offsets are those of the plan in "Registers": 0x01C, and from
      0x104.
    Rejected: a latch of the four counters at a read of `TIME_LO` (above);
    a command bit CTRL.LOAD_TIME (a second form of the same store); a
    register for each counter that writes the core at once (a change of
    the port of `ks10_time` and of `tb_ks10` for no function); the free
    offsets below 0x100. Between the registers of version 6 they are
    short runs, for example 0x088 to 0x090 and 0x09C to 0x0A0, so one
    burst cannot write the five counter registers. From 0x0C0 the plan of
    version 1 has the registers of step R5.
63. **The writes of the time base registers** (2026-12-03, step R2f).
    - The writes of `TICK_MODE`, of the five counter registers and of the
      five increment registers follow the rule of the ports of the state:
      `RUNNING` 0, no microcycle in progress, no I/O wait and no
      `DEV_WAIT` (`acc_state` of `ks10_regs`). A write of an increment
      register is also lost while `TICK_MODE` is WALL.
    - Each lost write sets `BAD_WRITE` and changes no value, also no
      staging register. "Registers" gives the table of the writes in a
      wait.
    - A PL reset does not change `TICK_MODE`, the increments, the staging
      registers or the counters. A write in the clock of a PL reset is
      not lost: in `ks10_regs` their loads are outside the branch of
      `rst`, as the staging registers of `CRAM` are. A write of
      `IRQ_EN`, `RUN_LIMIT` or `DEADLINE` in that clock has no effect,
      because their loads are inside it. CTRL.MASTER_RESET does not
      change the 11 registers.
    - An accepted store of the counters, and an accepted write of
      `TICK_MODE` or of an increment register, clears `STATUS.FRESH`, as
      a write of a port of the state does. A write of a staging register
      does not.
    - The block takes each value that the PS writes. The PS gives only
      values that the model takes: Q, R and D through `Increment::new`,
      A, B and M of that increment, and counters that `TimeBase::set`
      takes (each remainder below its denominator, the MSEC counter in 12
      bits).
    Reasons:
    - The counters are fields of `ks10_ucycle` (`time_ns`, `time_rem`,
      `msec`, `msec_rem`). A write in a wait would go into the record of
      the word, and the model takes its record before any write between
      microcycles (decision 48).
    - In wall clock each clock is an event. A write of one increment
      register at a time gives events with a mix of the old and the new
      increment, and R ≥ D or B ≥ M for some clocks. The PS sets
      `TICK_MODE` OFF first, then writes.
    - A PL reset that loads the increments of 40 ns leaves the
      remainders of the core in the units of the old denominators. With
      D from 3 to 1, a remainder of 2 is then not below D. The counters
      are core state, and the core has no reset (decision 14). `ks10_sys`
      of step R2e reloads its increments at a PL reset; version 7 stops
      that.
    - `Machine::ctrl_master_reset` does not change the time base
      (`emu/ks10-core-uop/src/machine.rs`).
    - Range checks cost comparators and mutants in the block for values
      that the PS computes with the code of the model.
    - FRESH tells the PS that the core has its state of power on. After
      a write of the time base it does not, and a PL reset does not
      restore it.
    Rejected: a PL reset to 40 ns with a clear of the remainders (the
    guest time changes its rate at a PL reset); range checks in the
    block; increments accepted in wall clock.
64. **A change of the increment: the PS scales the remainders**
    (2026-12-03, step R2f).
    - The core keeps the two remainders as numbers. A write of an
      increment register changes no counter.
    - After it writes the new increments, the PS writes the four
      counters with the remainders that `TimeBase::set_increment` gives:
      each remainder × the new denominator / the old denominator, rounded
      down. `TIME` and the MSEC counter keep their values. The PS does
      this before the next CTRL.RUN or CTRL.STEP.
    - If D does not change, M does not change, and the scaled remainders
      are the old remainders. The write of the counters is then not
      necessary.
    - `PlCore::change_increment(inc)` of `ks10-pl` is the function of
      step R5. "Run loop" gives its steps. It needs `TICK_MODE` DEVICE or
      OFF and a core that is stopped and does not wait (decision 63).
    - Before the change, the session of `ks10-pl` reads the core with
      `time_base()` and compares it with the model. After the change, it
      compares the result and a new read of the core with the model
      (decision 68).
    Reasons:
    - The scale comes from the counters of the core, not from the model.
      A session thus tests the read path, the arithmetic and the write
      path that step R5 uses. A counter of the core that differs before
      the change is not hidden by the write.
    - The PS has the arithmetic of the model in `ks10_machine::time`. A
      scale in the PL needs a multiplier and a divider for 16 and 30
      bits, and decision 36 keeps dividers out of the core.
    - A change of the increment is rare: at the start of a session, at a
      change of `ucycle_ns`, at the load of a checkpoint.
    - A lockstep run that misses the write of the counters differs
      **[measured]** 2026-12-03 (M5 of
      [`pl-core-results.md`](pl-core-results.md), "Step R2f"): DSKEC at
      microcycle 36 629, DSKAA on ITS at microcycle 39 633.
    Rejected: the scale in the PL (above); the counters of the core
    written from the `TimeBase` of the model (the PS then does not read
    the core before the write, and step R5 has no model); both remainders
    to 0 at each increment write, in the core and in
    `TimeBase::set_increment` (it saves 5 writes, but changes the model,
    the text of `ks10_uop_set_ucycle_ns` and the tests of `time.rs` for a
    rare event).
65. **The live `TIME`, `STOP_TIME` and `DEADLINE`** (2026-12-03, step
    R2f). This adds to decisions 42 and 43.
    - In device time, `TIME` changes only at the end of a microcycle and
      at a store of the PS. At an IO_WRITE stop, `TIME` equals
      `STOP_TIME`. At each stop after the edge, and at HALT, LIMIT,
      OPERATOR and STEP, `TIME` is the value one event after
      `STOP_TIME`: `STOP_TIME` + Q, or `STOP_TIME` + Q + 1 if the
      remainder carried (`ns_next` of `ks10_time.sv`). So `TIME` is
      `Machine::now` of the model after the same microcycle.
    - A store comes only while the core is stopped (decision 63). No
      microcycle ends in its clock, so no event of device time is lost
      or doubled.
    - The devices of the PS take `STOP_TIME` (decisions 43 and 45). The
      PS reads `TIME` only for the four counters: the compare of
      `ks10-pl`, a change of the increment, a checkpoint.
    - A store of `TIME` changes neither `STOP_TIME` nor `DEADLINE`. The
      next microcycle loads `STOP_TIME`. A PS that moves `TIME` also
      writes `DEADLINE` on the new scale, as `Io::shift_time` and
      `Console::shift_time` move the device times of a checkpoint. The
      deadline compare stays `STOP_TIME >= DEADLINE` (decision 42).
    - In wall clock (`TICK_MODE` WALL), the counters load in each clock,
      also while the core is stopped and while it waits
      (`ks10_time.sv`). `TIME` − `STOP_TIME` thus grows during a stop.
      Step R2f builds the registers, and the selftest of `tb_ks10_sys`
      checks the counters in wall clock and in OFF against exact
      integers. Step R5 builds the use of the PS: the increments of one
      clock from CAPS.CLK_MHZ (10 ns at 100 MHz), `DEADLINE` from the
      wall clock for `--pace realtime`, the time that the devices take in
      wall clock, and the pending tick below.
    - The pending tick of decision 36: in WALL, `pending` holds each
      carry since the last end of a microcycle. The PS writes
      `TICK_MODE` only while the core is stopped. So after a stop of
      about 1 ms or more, a tick is pending at almost each change from
      WALL, and `ks10_time` clears it in the next clock: the tick is
      lost. A store in WALL takes the place of the event of its clock and
      also clears `pending` (`ks10_time.sv`, `we`), so a tick that is
      pending since the stop is lost too. Step R5 decides both cases. The
      texts of `TICK_MODE` and `TIME_HI` give them, and the selftest
      checks them.
    Reasons: decision 43 defines the time of a stop. The live counters
    add no new rule for the devices. A write between stops must not
    change the time of the last stop.
    Rejected: a compare of `TIME` with `DEADLINE` (decision 42 rejects
    it; the model runs no devices there).
66. **CTRL.TICK stays** (2026-12-03, step R2f).
    - CTRL.TICK stays as it is: DPMC E1 takes 1 MSEC EN at once, as
      `Machine::millisecond` does. Its text gets one sentence: with 1
      MSEC EN 0 it clears E1.
    - The cases of `ks10-pl` keep it, and their texts do not change. The
      cases write CSL 2 or 3 only (`actions` and the programs in
      `emu/ks10-pl/src/session.rs`), and CSL is 0 at power on. So each
      tick of the cases clears E1. The directed cases and the random runs
      of `tb_ks10` test the tick with 1 MSEC EN 1 ("Verification").
    Reasons:
    - In the cases, a replacement by a write of the MSEC counter just
      before its carry changes no text **[measured]** 2026-12-03 (M7 of
      [`pl-core-results.md`](pl-core-results.md), "Step R2f"). Both forms
      give 1 MSEC EN to E1, and 1 MSEC EN is 0 in each case. With the
      fill a5a5a5a5a5, E1 is 1 at power on (`ks10_apr.sv`, `one_ms`), and
      the first tick clears it. Without any tick, the texts of that fill
      change: the first pass has 32 more microcycles **[measured]**
      2026-12-03 (M7b, "Step R2f"). So the tick of the cases is
      necessary, and a replacement brings the cases no new check.
    - The PS of step R5 needs the effect of `Machine::console_reset`, the
      master reset of each boot command (`boot::Processor::master_reset`).
      It runs the microcode to the halt loop with 1 MSEC EN 0, calls
      `millisecond()`, which sets E1 to 0, and then sets 1 MSEC EN. It
      models the wait of the 8080 in HLTCM **[its]** (`cmds.m80`,
      `HLTCM`: `CALL DELAY.`), which takes more than 1 ms **[estimate]**
      (the comment of `console_reset`).
    - A write of the MSEC counter just before its carry cannot give that
      effect. The tick then comes at the end of the next microcycle,
      after the PS has set 1 MSEC EN, and E1 takes 1, not 0. The write
      also changes the MSEC counter, and the model does not change it
      there.
    - Keeping it costs nothing. A replacement changes `ks10_apr`,
      `ks10_core`, `ks10_regs`, the register map, `FakeKs10`, the
      selftest and the proof. For the PS it is 5 register writes in place
      of 1: a full `cases` session has 832 uses (M7).
    - M7 and M7b are runs of `ks10-pl dry-run`: the session model against
      the model of `FakeKs10`. They show that the texts do not change.
      They do not show the behaviour of the core.
    Rejected: the replacement by a write of the MSEC counter; a run of
    the halt loop with 1 MSEC EN 0 until a tick of the time base, as the
    8080 waits in HLTCM (about 25 000 microcycles at 40 ns; it changes
    `Machine::console_reset`, and each master reset then moves the
    device time by up to 1 ms).
67. **No `DONT_TOUCH` in the system** (2026-12-03, step R2f).
    - The registers `tick_mode` and `inc_*` move from `ks10_sys` into
      `ks10_regs`. The parameters `UCYCLE_Q`, `UCYCLE_R` and `UCYCLE_D`
      of `ks10_sys` go away. The reset values come from
      `ks10_regmap_pkg`, which `make gen` writes from `spec/regmap.toml`.
    - `ks10_sys` connects the counter outputs of the core to the register
      block, and the store `time_we` with its data from the register
      block to the core.
    - The attribute `DONT_TOUCH` goes from `ks10_sys.sv` (7 registers)
      and from `ks10_time.sv` (`ns_q`, `ns_rem_q`).
    - In `fpga/ks10/build.tcl`, the set `time_from` of `paths_time.rpt`
      names `sys/regs/tick_mode*`, `sys/regs/inc_*` and the staging
      registers of the store. The script stops with an error if the set
      is empty or has no cell of `sys/regs`, as for the sets of the
      exceptions.
    - The staging registers and `time_we` are in `sys/regs`, outside
      STATE. The store loads the counters of `ks10_time` (outside STATE)
      and the copy `msec_count` of `ks10_apr` (in STATE) in one clock. A
      path from outside STATE into STATE has no multicycle exception, so
      these paths have one clock, as the other port writes of decision
      22.
    Reasons:
    - After step R2f, the register block reads `TIME`, `TIME_REM`,
      `MSEC` and `MSEC_REM`, and the PS writes the increments into
      registers. The synthesis thus keeps the counters and the adders
      without the attribute.
    - `DONT_TOUCH` stops optimizations across the cells.
    - The filter of step R2e names cells that move, and an empty set
      gives a report with no path and no error.
    Rejected: `DONT_TOUCH` kept on the counters (no function after step
    R2f).
68. **The PS side of the time base** (2026-12-03, step R2f).
    - `PlCore` gets four functions: `tick_mode` and `set_tick_mode`;
      `time_base()`, one burst read of 0x104 to 0x128 (10 words) into a
      `TimeBase`; `set_counters(&TimeBase)`, 5 writes with `TIME_HI`
      last; and `change_increment(Increment)` of decision 64, with 10
      reads and 10 writes. `time_base()` gives an error if
      `Increment::new` or `TimeBase::set` does not take the values.
    - `ks10-pl cases` and `lockstep` read back `TICK_MODE` and the
      increments after the power on. They must be DEVICE and the
      increments of the model; a difference is DIFFER. After
      CTRL.MASTER_RESET the PS writes no time base register, and neither
      side changes the time base (decision 63).
    - `lockstep` gets `--ucycle-ns X`, in the form of `Increment::parse`.
      After the power-up and before the first image, the core changes
      with `change_increment` and the model with `set_ucycle_ns`, with
      the compares of decision 64. The first line of the text names
      `ucycle_ns X` only with the option, so the texts of version 6 do
      not change.
    - Each full compare of the state (`check_state`) also compares
      `TIME`, `TIME_REM`, `MSEC` and `MSEC_REM` with the `TimeBase` of
      the model. `lockstep` also compares the four counters at each
      LIMIT stop, where it compares the signature. An equal compare
      writes no text, so the texts of `cases` get no new line.
    - `UCYCLE_NS` of `session.rs` goes away. The default is
      `Increment::default()`.
    - `FakeKs10` has the 11 registers, with the write rules of decision
      63 and the staging of the block: a store takes the staged values,
      also old ones. It runs only in DEVICE, and keeps the value of
      `TICK_MODE` for a read; a CTRL.RUN or CTRL.STEP with another
      `TICK_MODE` counts in `time_differ`. It applies the increments as
      the core does, without a scale (`TimeBase::inc` is public), at the
      next store of the counters, CTRL.RUN or CTRL.STEP. It counts in
      `time_differ` each A, B or M that differs from
      `Increment::new(Q, R, D)`, and each store that `TimeBase::set` does
      not take; the tests of the driver require 0. `Fault` gets the
      targets `Time`, `TimeRem`, `Msec` and `MsecRem`.
    - `tests/session.rs` gets four tests: a session with a change to
      1000/3 ns passes; a driver that does not write the counters differs
      at the first compare; two changes, 1000/3 ns and then 2000/7 ns
      (Q 285, R 5, D 7, A 1, B 12 000, M 70 000), with microcycles and a
      `TIME_REM` that is not 0 between them, pass; the fault of each
      counter gives DIFFER.
    - `plio::sim` and `psbus.rs` of `ks10-pl` do not change: the wall
      clock of the Verilator model advances with its clocks, and the
      devices take `STOP_TIME`. `neoks10` has no PL processor before step
      R5, so it does not change.
    - `ks10-pl info` prints `TICK_MODE` and the increment as `Increment`
      prints it (`40`, `1000/3`).
    Reasons:
    - The model is the authority for the time base in `ks10-pl`. One
      function changes both sides in the order of decision 64.
    - The signature has no time field (`spec/capi.toml`, `[signature]`).
      Without the compare of the counters, an error of a read or of a
      store shows only when a tick or `RDTIME` moves: 36 000 to 39 000
      microcycles later in M5. At the LIMIT stops the compare costs 5
      reads for each 1000 microcycles.
    - The fake has no clocks, so it cannot model wall clock.
    - Each session on the Verilator model or the board changes D from 1
      once, so `TIME_REM` is 0 at the change. The third test of
      `tests/session.rs` covers the driver with a `TIME_REM` that is not
      0, and the selftest of `tb_ks10_sys` covers the logic ("Open
      items").
    Rejected: a write of the increments and the counters at each start
    and after each master reset (10 writes with no change); `--ucycle-ns`
    for `cases` (no session needs it, and the texts of `cases` stay
    those of step R2e3); a line with `TIME` and `MSEC` in the texts of
    `cases` (the equal texts of step R2e3 are a check of step R2f).
69. **The second increment of the board is 1000/3 ns** (2026-12-03,
    step R2f).
    - The lockstep session of DSKEC under SUBSM on V117 at the second
      increment is `ks10-pl lockstep DSKEC.txt --load-cram V117.mem
      --ucycle-ns 1000/3`. It has one image, on the bitstream with 3
      clocks and the fill 0.
    - Its expected text comes from `make cosim-sys`
      (`sys-lockstep-v117-u333.txt`, with the variable
      `KS10_LOCK_UCYCLE` = 1000/3). The model gives "END PASS 1.",
      1 107 220 instructions and 10 658 000 microcycles, with the stops
      for the PS I/O 1, DOORBELL 345, DEADLINE 3821 and CTY 8
      **[measured]** 2026-12-03 (M4 of
      [`pl-core-results.md`](pl-core-results.md), "Step R2f").
    - `cosim-sys-quick` runs its lockstep session of DSKAA on the ITS
      microcode twice: at 40 ns, and at 1000/3 ns (M6). Each `make
      cosim` thus changes the increment and stores the counters. The
      second run adds about 634 000 microcycles, about 5 s
      **[estimate]** (the rate of M9).
    Reasons:
    - 1000/3 ns is Q 333, R 1, D 3, A 1, B 11 000, M 30 000. Each of the
      six increment values is not 0, and D is not 1.
    - D changes from 1 to 3, so the PS must write the scaled MSEC
      remainder: 1240 becomes 3720 (M4). A whole number of ns keeps D =
      1 and the remainder: at 250 ns the remainder stays 1240 (M4), and a
      missing write of the counters is not visible.
    - The stop pattern changes: 3821 DEADLINE stops in place of 1079,
      and 1 107 220 instructions in place of 2 729 556 (M1, M4).
    - The session is short: 10 658 000 microcycles, in place of
      18 143 000 at 40 ns. It takes about 200 s on the board and about 85
      s on the Verilator model **[estimate]** (M9).
    - DSKEC does not pass at each increment (M3). From 10 000 ns to
      50 000 ns it fails, and from 70 000 ns no instruction completes
      ("Open items"). A later choice of an increment must run the model
      first, as this decision does.
    Rejected: 40 ns (no new increment); 250 ns, 160 ns and 1000 ns (D =
    1: the scale of decision 64 is not tested; 1000 ns also has 10 084
    DEADLINE stops); 10/3 ns and 10 ns (A = 0; 112 733 000 and
    43 934 000 microcycles, about 34 min and 13 min on the board
    **[estimate]**, the rate of M9); the microcycle time of the real
    KS10 (no source read gives it: the technical manuals in
    `references/` have no text layer).
70. **The checks of step R2f** (2026-12-03). The Plan row names them, and
    "Verification", "The time base registers", gives the details.
    - The proof of `ks10_regs` gets the properties P13 (a) to (f) and
      their covers: the write rules of decisions 62 and 63 in both
      directions; the store `time_we` as a port write in P1, P2, P9 and
      P11d; the latch of `TIME`, and P8 for each 64-bit value with a hold
      register; the read path of the counters.
    - The selftest of `tb_ks10_sys` gets steps 1 to 9.
    - Mutants: `make mutate` with `MATCH` on the new lines of
      `ks10_regs`, `ks10_sys` and `ks10_time`, with `MUTANTS` at least
      the number of candidates. Each mutant is killed or shown
      equivalent. A line with no operator gets hand mutants.
    - `make cosim-sys` gives the texts of step R2e3 for the `cases`
      sessions and for the two lockstep sessions of step R2e3, and the
      new session of decision 69. The reference is a copy of those texts
      made before the change.
    - `make cosim-long` gives 29 jobs equal. The core does not change, so
      this is a check of regression.
    Reasons:
    - Each rule of decisions 62 and 63 has a property or a selftest step
      that fails without it.
    - The equal texts show that version 7 changes nothing that the
      sessions see at 40 ns.
    - The new session and the negative runs of M5 show that the PS
      writes the increments and the counters. In device time the core
      has no event between the writes, so it cannot see their order. The
      order of decision 62 (`TIME_HI` last) matters for the staging
      only, and the selftest checks it.
    - The quick `cases` session of `make mutate` writes no time register.
      So for a mutant of the write path, the selftest with seed 1 is the
      only test that can kill it, and the selftest must reach each bit of
      each field.
    Rejected: a `cases` session at 1000/3 ns on the board (the lockstep
    session and `cosim-sys-quick` already change the increment and store
    the counters).

## Microcycle

A microcycle is one or more clocks of 100 MHz. The core state loads at
the last clock of the microcycle: the clock enable of the core is 1 only
in that clock. A wait for memory or for the PS
keeps the clock enable at 0 and makes the microcycle longer.

**Storage without extra clocks.** A block RAM reads synchronously: the
address goes in at one edge, and the data comes after it. The stores of
the core avoid an extra clock for this:

- The control RAM is a block RAM. The next address goes in at the edge
  that ends the microcycle. Its output is the microinstruction register,
  as in KS10FPGA. The second port is for the PS (decision 9). While the
  core is stopped, the first port reads the word at the microcode address
  in each clock. So a write of the PS reaches the microinstruction
  register in the next clock, and the core runs the word that the model
  reads at that address (`Machine::step_cycle`).
- The dispatch ROM is a block RAM. Its address is the value that loads
  into IR, at the same edge.
- The page table is distributed RAM (decision 33). It reads the entry of
  VMA without a clock, and a page write takes the VMA before the load at
  the edge, as in the model. So it needs no address at the VMA edge and
  no bypass.
- The RAM file and the 2901 registers are distributed RAM (LUTRAM). They
  read without a clock and write at the edge. The model has the same
  order: a microcycle reads the old word, and the new word loads at its
  end (`Machine::step`, `FMWRITE` and RAMFILE WRITE). A block RAM for the RAM file would need its address one clock
  before the data, and thus one clock more in each microcycle.

**The longest path** goes from the microword through the RAM file
address (DPE6), the RAM file, the DBus, the 2901 source and the 40-bit
sum to the skip conditions (AD=0, the carries) and the next control RAM
address. A dispatch on DP and a memory word on the DBus are on similar
paths.

**Timing experiment** **[measured]** 2026-11-29, step R1a: the path
alone in `rtl/ks10-path/` (`make synth-ks10-path`), Vivado 2025.2.1,
`xc7z020clg400-1`, routed. The design has the control RAM in block RAM
(6 RAMB36, its output is the microinstruction register), the RAM file in
distributed RAM (144 RAM256X1S), the 2901 registers in 40 RAM16X1D, the
40-bit unit with the shifts, the skip and dispatch mixers, SCAD, and the
loads of DP at the end of the microcycle. Its functions follow the model
in structure and width; their details are not checked (decision 12). A
clock enable loads the state in the last clock of a microcycle, and the
paths between state elements have a multicycle constraint.

| Clocks of a microcycle | Worst setup slack | Longest path | Data path delay | Logic levels |
|---|---|---|---|---|
| 1 (10 ns) | −8.59 ns | Control RAM output to control RAM address | 17.92 ns | 23 |
| 2 (20 ns) | +0.18 ns | Control RAM output to control RAM address | 19.07 ns | 26 |
| 3 (30 ns) | +2.11 ns | The clock enable to a RAM file write enable (one clock) | 7.06 ns | 2 |

- The longest path of the 1-clock build has these parts: 2.5 ns from the
  clock to the output of the control RAM, 4.6 ns to the RAM file output
  (the address mixer and the RAM file), 6 ns through the D input and the
  adders, and 5 ns for AD=0, the skip and the next address to the
  address pins of the control RAM.
- Routing is about 60 % of the delay.
- With 3 clocks, the clock enable is the longest path: it reaches each
  state element in one clock. It has 90 % routing. A copy of the clock
  enable for each part is a remedy if the whole core needs it.
- The candidates with two or three phases are not necessary: the
  multicycle constraint covers the paths, and decision 13 gives the
  number of clocks.
- If the whole core misses 2 clocks, decision 12 permits a shorter
  structure, if the state at the end of the microcycle does not change.
  Examples: the next address for each value of the skip condition, with
  a late selection; AD=0 from a comparison without the carry chain.

**Speed** **[estimate]**. Basis: the counts of "Workload", the read
latency of B4, and a microcycle of 20 ns or 30 ns. The core has no cache
of the KS10 (decision 29), so each read goes to the PL cache: the main
memory reads of "Workload".

- With the boot workload, 9.05 microcycles take 181 ns at 20 ns, and
  272 ns at 30 ns, without memory waits.
- A memory read that the bridge cache answers adds about 2 clocks. A miss
  adds the read latency, 22 clocks at the median. With r reads for each
  instruction and a miss rate m, each instruction waits r × (2 + 22 m)
  clocks.
- With r = 1.43 and m = 10 %, this gives about 4.1 million instructions
  in each second at 20 ns, and 3.0 million at 30 ns. Without a PL cache,
  it gives 2.0 and 1.7 million. The stops for the PS come in addition.
- Part A of the memory path experiment gives m **[measured]**
  2026-11-30 for the boot to the listing of `SYS;`, on the model
  without the cache of the KS10: 0.56 % for 16 Ki words, lines of 8
  words, 2-way ([`mem-path-experiment.md`](../../../docs/mem-path-experiment.md), A1).
  That is 0.0078 misses for each active instruction. With the cache of
  the KS10, the trace had 1.2 % of 0.67 reads, about the same number of
  misses.
- With 10.08 microcycles, 1.39 reads and m = 0.56 % for each
  instruction of that workload, this gives about 4.3 million
  instructions in each second at 20 ns and 3.0 million at 30 ns; without
  a PL cache, 2.0 and 1.6 million **[estimate]**. The microcycles, not
  the misses, set most of the time.

**Stops inside a microcycle.** Some functions of the PS take place in
the middle of a microcycle of the model. The core keeps the clock enable
at 0 at the same point. The signals of the microcycle stay stable, the
PS does its function, and then the microcycle continues:

| Function | Point in the model | Point in the core |
|---|---|---|
| I/O read, WRU, vector: the command | After the clock of the word that starts the cycle (`io_command`) | After the edge that ends the word |
| I/O write | In the word that completes the cycle, before its clock (`bus::write` in `step_word`) | Before the edge that ends the word |
| Device events: DEADLINE and CTY | In `SPEC/NICOND`, after the I/O cycles of the word and after the inputs of DPEB E167 (`run_devices` from `instruction_boundary`) | After the edge that ends the word, in `DEV_WAIT` (decisions 41, 42 and 47) |
| Doorbell | At the load of APR flag 25 (`cty.doorbell` in `spec`) | After the edge that ends the word, in `DEV_WAIT` (decision 46) |

At a device stop, the PS writes its effects and then `DEV_REPLY`. Its
bit INT10 sets APR flag 31 in that clock, as `Machine::int_10` sets the
flag after the inputs of E167. In the clock after `DEV_REPLY`, the other
stop conditions of the word apply. The core of step R2e2 has the device
stops, and `tb_ks10` serves them (decision 54). From step R2e3, the
register block has `DEADLINE`, `BUS_REQ`, `CTY_WATCH`, `DEV_REPLY` and
`DEV_WAIT` (decisions 48 and 57), and the stop service of `ks10-pl`
serves the stops (decision 56).

A new value of `BUS_REQ` reaches the device part of DPEB E167 at these
edges (decision 44). The co-simulation checks the order (decision 54).

| The PS writes `BUS_REQ` at | The model takes the value at | The core takes the value at |
|---|---|---|
| An IO_WRITE stop, before the edge | This edge: `bus::write` comes before `bus_next` | This edge |
| An IO_READ, WRU or VECTOR stop, after the edge | This edge: `io_command` comes before `bus_next` | The answer, before the next microcycle |
| An IO_READ, WRU or VECTOR stop that a master reset ends | This edge | The master reset |
| A DEADLINE or CTY stop, after the edge | The next edge: `run_devices` comes after `bus_next` | The next edge |
| A DOORBELL stop | The devices do not change | — |

## Parts of the core

The files are in `rtl/ks10/`, as `rtl/memprobe/` is for its design. The
core has the files from `ks10_core_pkg.sv` to `ks10_core.sv`.
`ks10_mem.sv` also has INT OR ERR and the decisions of the I/O cycles of
a word, and `ks10_cra.sv` has the dispatch ROM inputs of DPEA.

| File | Contents | Drawings |
|---|---|---|
| `ks10_core_pkg.sv` | The D input, the byte pattern of BYTES, the PI level | |
| `ks10_cra.sv` | Control RAM with the port of the PS, microinstruction register, next address, skip and dispatch mixers, the stack, NICOND, page fail address | CRA1–CRA3 |
| `ks10_drom.sv` | Dispatch ROM, AREAD, AC dispatch | DPEA |
| `ks10_alu.sv` | The 40-bit unit, its copy with D = 0 (decision 5), the 16 registers, Q, the shift mixers, the E603 flags (DIVIDE, MULTI PREC) | DPE1, DPE2, DPE5 |
| `ks10_dbus.sv` | DBus and DBM mixers, the byte insertion | DPE3, DPM1, DPM2 |
| `ks10_ramfile.sv` | RAM file, its address (AC blocks, XR, VMA, the 74181) | DPE6 |
| `ks10_scad.sv` | SCAD, SC, FE | DPM3, DPM4 |
| `ks10_flags.sv` | Program flags, JFCL, overflow | DPE9 |
| `ks10_mem.sv` | VMA, VMA flags, cycle type, MEM EN and MEM WAIT, PXCT, AC REF, the page table and its port for the PS, the page fail, PF DISP, NXM at `MEM_WORDS` (decision 33). `mem_write` has the rule of a hit of `CTY_WATCH` (decision 47): no page fail, no NXM, no I/O cycle | DPM4, DPM5, DPM6, DPMA, DPMC |
| `ks10_apr.sv` | APR flags and enables, PI, the 1 ms clock, the console inputs, the device part and the APR part of E167, the gate of the doorbell and the preset of INT 10 (decisions 44 to 46) | DPMB, DPEB, DPMC, CSL4 |
| `ks10_bus.sv` | I/O LATCH and its copy for `SKIP/-IO BUSY`, the pending read, the request of an I/O cycle to the PS and the data of a write (decision 34) | CRA2 |
| `ks10_time.sv` | The time base: `TIME`, the MSEC counter, their remainders, the 1 ms tick (decision 36) | DPMC |
| `ks10_seq.sv` | The clock enable of the core, wait clocks, stops, the counts, the decisions of a word at the step (decision 27): the read, the write, the long form, the page fail, NXM and the I/O read and write; the wait of an I/O write for the PS. `STOP_TIME`, the deadline compare `due_q` and the flag of the device stop of a word (decisions 42 and 43) | |
| `ks10_core.sv` | The core without AXI. The compare of `CTY_WATCH` at the write of a word, the pending bit of the watch and the outputs of the device stops (decisions 41 and 47) | |
| `ks10_bridge.sv` | PL cache, write queue, AXI3 master on HP0 | |
| `ks10_regs.sv` | Register block on M_AXI_GP0, from `spec/regmap.toml` (version 7 since step R2f): the run control, the master reset, the ports of the PS, the stop causes, the I/O mailbox, `DEV_WAIT`, `DEV_REPLY` and the device registers (decisions 48 and 57), the time base registers, their staging registers and the store `time_we` (decisions 62 and 63), the interrupt | |
| `ks10_gmem.sv` | Step R1c: the guest memory of `MEM_WORDS` words in block RAM (64 Ki words since step R2c). Step R3 replaces it with the memory bridge | |
| `ks10_sig.sv` | Step R1c: the signature of each microcycle and the trace (decision 23). From step R2e3, it takes a microcycle after its last wait (decision 49) | |
| `ks10_sys.sv` | Step R1c: the register block, the core, the guest memory and the signature; the top of the Verilator model | |
| `ks10_top.sv` | PS7, GP0 (and HP0 from step R3), the interrupt | |

`make gen` writes into `rtl/gen/`:

- `ks10_ucode_pkg.sv`: a function for each field of the microword and of
  the dispatch ROM word, the symbols of the fields, and the used values
  (decision 12). The source is the assembly that also gives
  `emu/ks10-core-uop/src/fields.rs`.
- `ks10_cram.mem` and `ks10_drom.mem`: the words of the control RAM (108
  bits, bit 0 of MICRO in bit 107) and of the dispatch ROM, for
  `$readmemh`.
- `regmap_pkg.sv`: the register package of the block.

`make gen` also writes `tb/gen/ks10_fields.h`, the fields of the microword
for the testbench, from the same assembly.

## Storage

| Store | Size | Kind | Note |
|---|---|---|---|
| Control RAM | 2048 × 108 bits (93 bits carried, `CRAM_CARRIED`) | Block RAM, 6 RAMB36 (2 Ki × 18 each) | Port B for the PS |
| Dispatch ROM | 512 × 36 bits | 1 RAMB18 | Contents in the bitstream |
| RAM file | 1024 × 36 bits | Distributed RAM, one write port and two read ports | One read port is for the core, one for the PS (decision 22). The read address and the write address of the core differ only for `RAMADR` 7 (decision 26) |
| Page table | 512 × 14 bits | Distributed RAM, two halves of 256 × 14 bits, 320 LUTs | A read port by VMA and a port for the PS (decision 33) |
| 2901 registers | 16 × 40 bits | Distributed RAM (RAM32M), 3 read ports | A, B and a port for the PS |
| Stack | 16 × 12 bits | Flip-flops | |
| PL cache | 16 Ki words, lines of 8 words, 2 ways (decision 11) | Block RAM, 16 RAMB36 for 16 Ki × 36 bits; tags of 2 Ki lines | |
| Trace | 1 Ki microcycles × 128 bits | Block RAM, 4 RAMB36 | The last microcycles, for a fault on the board (decision 23) |
| Guest memory of the system | 64 Ki words × 36 bits (`MEM_WORDS`) | Block RAM, 72 RAMB36 | Steps R1c to R2f; step R3 has the memory bridge |

The part has 140 RAMB36 **[manual]** (630 KB of block RAM,
`3rdparty/PYNQ-Z2/docs/fpga.md`; 630 KB / 4.5 KB). Without the guest
memory of the system, the table uses fewer than 30 of them
**[estimate]** (basis: the sizes above). The system of step R2c uses
82.5 of them, 72 for the guest memory **[measured]** 2026-12-01
([`pl-core-results.md`](pl-core-results.md), "Step R2c", "Timing"). 1024 × 36 bits of
distributed RAM are 36 × 4 RAM256X1S cells of 4 LUTs each, 576 LUTs
**[estimate]** (basis: the RAM256X1S cell of the 7 series). The logic of
the data path is not estimated yet; the first synthesis gives it.

## Interface to `neoks10`

### Run loop

`neoks10 run --cpu pl` (step 5 of [`architecture.md`](../../../docs/architecture.md))
keeps the devices, the console and the operator console of `neoks10`.
The processor is the core in the PL. The loop of the machine thread:

1. Set `DEADLINE` to the first device time at which the CTY service or a
   device can do something (`Console::deadline`, `Io::deadline`). Set
   `BUS_REQ` to `Io::requests` and `CTY_WATCH` as decision 47 gives.
2. Start the clock. Wait for a stop: poll `STATUS`, or wait for the
   interrupt after a time without a stop.
3. Read the stop record: the cause, `STOP_TIME`, the instruction count,
   and the I/O request.
4. Do the function of the cause (the table below), with the code of
   `ks10-machine`. If the core waits (`IO_WAIT` or `DEV_WAIT`), write the
   guest memory and each device register that changes, and then the
   reply: `IO_REPLY_HI` or `DEV_REPLY` (decisions 41 and 48).
5. Invalidate the lines of the PL cache that the PS wrote. Continue at
   step 2, or at step 1 after a stop that ends the run.

The causes come in the order of decision 48:

| Cause | Function of the PS | Effect on the core |
|---|---|---|
| I/O read | `bus::read`: an adapter or its device, the console register (decision 51), or the memory status register (decision 39) | `BUS_REQ`, `DEADLINE` and `CTY_WATCH` if they changed, then the reply: the word, and whether it sets I/O LATCH (decision 34) |
| WRU, vector | `bus::read`: the WRU answer of the adapters, or the vector of a device (decision 52) | The same reply |
| I/O write | `bus::write`: an adapter or its device, or the memory status register (decision 39) | `BUS_REQ`, `DEADLINE` and `CTY_WATCH` if they changed; whether a controller takes the write |
| ECC event | The memory status register keeps the first error (decision 39) | None |
| Doorbell | `Console::doorbell` at `STOP_TIME` (decision 46) | A new `DEADLINE`; `DEV_REPLY` with INT10 0 |
| Deadline | `Console::run`, `Io::poll`, `Io::run_events` at `STOP_TIME` (decision 45) | Guest memory, `BUS_REQ`, `DEADLINE`, `CTY_WATCH`; `DEV_REPLY` with INT 10 |
| CTY | As for a deadline: the processor wrote word 32 (decision 47) | As for a deadline |
| Halt, limit, operator, step | The run ends | None |
| Request | An input or a command of the operator console | The PS adds the input to its `Console`, and writes `DEADLINE` and `CTY_WATCH`. No device runs |
| Halt loop | The microcode is in the halt loop with CONTINUE 0 | Operator console prompt |

At a DEADLINE or CTY stop, the PS does these steps (decision 45):

1. Read `STATUS`, `STOP_TIME_LO`, `STOP_TIME_HI`, `INSTRUCTIONS_LO` and
   `INSTRUCTIONS_HI`.
2. `Console::run` with `STOP_TIME` and `INSTRUCTIONS` − 1.
3. `Io::poll` with `STOP_TIME`.
4. If events are pending, `Io::run_events` with `STOP_TIME`.
5. Write the device writes to guest memory.
6. Write `BUS_REQ` = `Io::requests`, if it changed.
7. Write `DEADLINE` = the minimum of `Console::deadline` (with word 32)
   and `Io::deadline`, if it changed.
8. Write `CTY_WATCH` (decision 47), if it changed.
9. Write `DEV_REPLY` with INT10 = the result of `Console::run`.

- At an OPERATOR or LIMIT stop, the model has already run its devices
  for the last word. A `Console::run` at a request would give a
  character one NICOND word early, so no device runs there.
- The bus request lines of the devices (`Io::requests`) are the register
  `BUS_REQ`. The core loads them into the device part of DPEB E167
  (decision 44).
- The CTY service decides its next time from word 32
  (`Console::deadline`), but only while host input waits. While input
  waits, `CTY_WATCH` watches word 32, and the core stops at the first
  NICOND word after a processor write of it (decision 47).
- The answers to I/O cycles come from one module for the model and for
  the run on the PL: `ks10_machine::bus`. `bus::read` gives the word
  and whether it sets I/O LATCH (the fields of `IO_REPLY`), and
  `bus::write` gives whether a controller takes the write (decision 34).
  A write of `IO_REPLY_HI` restarts the core. `ks10-pl` answers the I/O
  stops in this way since step R2d (`psbus.rs`).

The time base (decisions 63 to 65, 68). The PS writes the time base
registers only while the core is stopped and does not wait. It changes
the increment with `PlCore::change_increment(inc)` (decision 64), in
`TICK_MODE` DEVICE or OFF:

1. Read `INC_Q` to `INC_M` and the four counters into a `TimeBase`
   (`Increment::new` and `TimeBase::set`). A value that they do not
   take is an error, and so is an A, B or M that is not that of
   `Increment::new(Q, R, D)`.
2. `TimeBase::set_increment(inc)` on that copy.
3. Write the five increment registers, then the five counter
   registers, `TIME_HI` last.
4. Return the new `TimeBase`.

In `ks10-pl`, the session first reads the core with `time_base()` and
compares it with the model; a difference is DIFFER. It then calls
`change_increment`, which reads the core again (step 1). It calls
`set_ucycle_ns` on the model, reads the core a third time with
`time_base()`, and compares it and the result of step 4 with the
`TimeBase` of the model. In wall clock, the PS first writes
`TICK_MODE` OFF, then the increments. A
change from WALL, and a store in WALL, lose a pending tick (decision
65); step R5 decides how the PS handles it.

### Registers

The block `ks10` of `spec/regmap.toml` is the only definition of the
interface; [`regmap.md`](../../../docs/regmap.md) shows it. Version 7 (step R2f) is
the block that the logic has: the identification, the run control with
`CTRL.MASTER_RESET` (decision 37), STATUS, the console register, the
counts, `MEM_WORDS`, the I/O mailbox (`IO_REQUEST`, `IO_DATA`,
`IO_REPLY`, `STATUS.IO_WAIT` and the causes of the I/O cycles; decision
34), the state after the last microcycle (`S_*`, with the bus state
`S_BUS`), the signature and the memories, with `PAGE_TABLE` (decision
33) and a `GUEST` memory of 64 Ki words. It keeps the offsets of version
2 of step R1c, without `TICKS_LO` and `TICKS_HI` (decision 38). Version
6 adds the device side of the table below, and `STATUS.SCOPE` is gone
(decision 50). `STATUS` has no NXM bit: a word at `MEM_WORDS` or above is
a nonexistent memory of the core ("Memory"). In the trace, word 2 bits
29 to 26 hold E603 bits 1 to 4. Version 7 adds the time base: the third
table below (decision 62).
This list gives the groups of the plan for the later steps; the second
table gives the step that adds each register that version 6 does not
have.

| Group | Registers |
|---|---|
| Identification | `ID`, `VERSION`, `BUILD`, `CAPS` (clock, memory size, trace depth, cache size) |
| Control | `CTRL`: RUN, STOP (at the next instruction boundary), STEP (one microcycle), MASTER RESET (decision 37) |
| Status | `STATUS`: running, stop cause, HALT LOOP, the waits `IO_WAIT` and `DEV_WAIT`, write queue empty, bus error. `IRQ_EN` |
| Console | `CSL`: RUN, CONTINUE, EXECUTE, TRAP EN, 1 MSEC EN, CACHE EN, I/O DATA CYCLE. The console data word is on the PS (decision 51) |
| Time | `STOP_TIME` (the device time of the word of a stop, decision 43), `DEADLINE` (64 bits, decision 42), the live `TIME` (64 bits of nanoseconds, and the remainder), the MSEC counter and its remainder, the increments of each event (Q, R, D, A, B, M of decision 36), `TICK_MODE` (device time, wall clock, off). The counts `INSTRUCTIONS`, `MICROCYCLES` |
| Bus | `BUS_REQ` (7 levels, decision 44). `IO_REQUEST`: address, I/O BYTE, read or write, WRU, vector, PI level. `IO_DATA` (the word of a write). `IO_REPLY`: the word, and the bit that sets I/O LATCH (decision 34). `DEV_REPLY`: INT10, and the end of `DEV_WAIT` (decisions 41 and 45) |
| Watch | `CTY_WATCH`: an address with an enable bit, for the CTY service (word 32; decision 47). It is not a stop of the operator |
| Stops | Breakpoint, watch address, stop count and hit ([`memory-word.md`](../../../docs/memory-word.md), "Watch registers") |
| Memory bridge | `MEM_WORDS` (a word at `MEM_WORDS` or above is a nonexistent memory: NXM ERR and a page fail), `BRIDGE_CTRL` (invalidate all, invalidate a range), counters of hits, misses and wait clocks |
| Memory controller | The ECC event of a stop: the address and the code (decision 39). The ECC counters and the latch of the operator ([`memory-word.md`](../../../docs/memory-word.md), "Errors"). The memory status register of the KS10 is on the PS |
| Record | The last instruction record: the fields of `ks10_record` of `spec/capi.toml` |
| Memories | Control RAM (4 words of 32 bits for each microword), dispatch ROM, RAM file, page table, 2901 registers, trace. Writes only while the core is stopped |

| Step | Registers that version 6 does not have |
|---|---|
| R2f (version 7) | `TICK_MODE` (0x01C), the live `TIME` and MSEC counters with their remainders, the store of the four counters, and the increments of decision 36 (0x104 to 0x128; the table below, decision 62) |
| R3 | The HP memory, BRIDGE_CTRL, INVALIDATE_FIRST, INVALIDATE_COUNT, CACHE_HITS, CACHE_MISSES, WAIT_CLOCKS, the ECC event (decision 39), the ECC registers |
| R5 | BREAKPOINT, WATCH, STOP_AT, HIT, HIT_PC, the instruction record (REC_*) |

Version 6 has these registers of the device side at offsets of the plan
of version 1 (decision 57). `CSL_DATA_LO` and
`CSL_DATA_HI` (0x074, 0x078) stay free (decision 51).

| Register | Offset | Access | Content |
|---|---|---|---|
| `STATUS` | 0x040 | ro | `DEV_WAIT` (bit 7). Bits 17:16 read 0. CAUSE: DEADLINE (5), DOORBELL (6) and CTY (7); the value 17 is not used |
| `STOP_TIME_LO`, `STOP_TIME_HI` | 0x044, 0x048 | ro | The device time of the word of the stop (decision 43) |
| `BUS_REQ` | 0x068 | rw | LINES 6:0 (decision 44). CTRL.MASTER_RESET clears it |
| `DEV_REPLY` | 0x06C | wo | INT10 (bit 0). The write ends `DEV_WAIT` (decisions 41 and 45) |
| `DEADLINE_LO`, `DEADLINE_HI` | 0x080, 0x084 | rw | Decision 42 |
| `CTY_WATCH` | 0x0B0 | rw | ADDRESS 21:0, ENABLE 31 (decision 47) |

Version 7 (step R2f, decision 62) adds the registers of the time base.
Each value is after the configuration of the PL. A PL reset and
CTRL.MASTER_RESET do not change them (decision 63). M is 10 000 × D,
and A + B/M = 41 (Q D + R) / M, as `Increment::new` of
`emu/ks10-machine/src/time.rs` gives them. The reset values are the
increments of 40 ns (`Increment::default`).

| Register | Offset | Access | Bits | Reset | Content |
|---|---|---|---|---|---|
| `TICK_MODE` | 0x01C | rw | MODE 1:0 | 1 | The event of the time base (decision 36): OFF 0 and 3, DEVICE 1, WALL 2 |
| `MSEC` | 0x104 | rw | COUNT 11:0 | 0 | The MSEC counter. A read gives the live value. A write goes to a staging register |
| `MSEC_REM` | 0x108 | rw | 29:0 | 0 | The remainder of the MSEC counter, in units of 1/M counts. Read and write as `MSEC` |
| `TIME_REM` | 0x10C | rw | 15:0 | 0 | The remainder of `TIME`, in units of 1/D ns. Read and write as `MSEC` |
| `TIME_LO` | 0x110 | rw | 31:0 | 0 | `TIME`, bits 31:0. A read gives the live value and latches `TIME_HI`. A write goes to a staging register |
| `TIME_HI` | 0x114 | rw | 31:0 | 0 | `TIME`, bits 63:32. A read gives the latched value. A write stores the four counters in one clock, from the staged values and the written value |
| `INC_Q` | 0x118 | rw | Q 19:0 | 40 | Q of the increment Q + R/D ns |
| `INC_RD` | 0x11C | rw | R 15:0, D 31:16 | 0x0001_0000 | R and D |
| `INC_A` | 0x120 | rw | A 11:0 | 0 | A of the increment A + B/M counts |
| `INC_B` | 0x124 | rw | B 29:0 | 1640 | B |
| `INC_M` | 0x128 | rw | M 29:0 | 10 000 | M |

The write rules of version 7 (decisions 62 and 63):

- A write of each of the 11 registers is accepted only while `RUNNING`
  is 0, no microcycle is in progress, and the core does not wait (no
  `IO_WAIT` and no `DEV_WAIT`): the rule of the ports of the state. A
  write of `INC_Q`, `INC_RD`, `INC_A`, `INC_B` or `INC_M` is also lost
  while `TICK_MODE` is WALL. A lost write sets `BAD_WRITE` and changes
  no value, also no staging register.
- A write in the clock of a PL reset is accepted.
- The staging registers of `MSEC`, `MSEC_REM`, `TIME_REM` and `TIME_LO`
  are 0 after the configuration and keep their values after a store. The PS writes all five counter
  registers, `TIME_HI` last.
- An accepted store, and an accepted write of `TICK_MODE` or of an
  increment register, clears `STATUS.FRESH`. A write of a staging
  register does not.
- In WALL, a store takes the place of the event of its clock, and it
  clears a pending tick, as a change from WALL does (decision 65).

The writes of the PS while the core waits (decision 48). Each lost write
sets BAD_WRITE. Reads are accepted.

| Write | Read, WRU or vector wait | Write wait | `DEV_WAIT` |
|---|---|---|---|
| `GUEST` | Accepted | Lost | Accepted |
| `BUS_REQ`, `DEADLINE`, `CTY_WATCH` | Accepted | Accepted | Accepted |
| `IO_REPLY_LO`, `IO_REPLY_HI` | Accepted | Accepted | Lost (`IO_REPLY_HI`) |
| `DEV_REPLY` | Lost | Lost | Accepted |
| CTRL.STOP, CTRL.HALT_NOW, `IRQ_EN` | Held or accepted | Held or accepted | Held or accepted |
| CTRL.MASTER_RESET | Ends the wait | Lost | Lost |
| CTRL.RUN, CTRL.STEP | Lost | Lost | Lost |
| `CSL`, `FLAGS`, `ALU_REGS`, `RAM_FILE`, `CRAM`, `PAGE_TABLE`, `RUN_LIMIT`, `MEM_WAIT`, CTRL.TICK | Lost | Lost | Lost |
| Version 7: `TICK_MODE`, `MSEC`, `MSEC_REM`, `TIME_REM`, `TIME_LO`, `TIME_HI`, `INC_Q`, `INC_RD`, `INC_A`, `INC_B`, `INC_M` | Lost | Lost | Lost |

A 64-bit value has two registers. A read of the low register latches the
high register, so the PS reads a value that the core changes in one
piece. A 36-bit word of the state has no latch: the PS reads it while the
core is stopped.

**The stop record.** The registers that the PS reads at a stop are one
block, from `STATUS` (0x040) to `IO_DATA_HI` (0x05C): the cause, the
device time, the instruction count, the I/O request and the data of an
I/O write: `STATUS`, `STOP_TIME` (0x044, 0x048), `INSTRUCTIONS`,
`IO_REQUEST` and `IO_DATA`. A deadline stop reads `STATUS`,
`STOP_TIME` and `INSTRUCTIONS`: 5 reads. A stop has 3 to 6 reads and 1
to 6 writes. With the times of "Stop cost", a stop takes about 0.8 to
1.6 µs of register time **[estimate]** (M20 of
[`pl-core-results.md`](pl-core-results.md), "Step R2e").

**Open item: the state of a checkpoint.** A checkpoint needs a path that
reads and loads each item of the processor state
([`checkpoint.md`](../../../docs/checkpoint.md), "What a core in the PL must have").
The RAM file, the 2901 registers, the console inputs, the program flags
and the page table (`PAGE_TABLE`) have registers in version 6; the
memory controller gets them in step R3.
The copies in the hardware (APR enables and flags, the PI registers, the
current and previous AC block, the microcode address and the stack, SC
and FE, and DPEB E167) do not. Two ways are possible: registers for each
of them, as the model sets them at a load (`Machine::set_processor_state`),
or the microcode itself, through EXECUTE of the console with `WRAPR`,
`WRPI` and `WRUBR`. Step R5 makes the choice. A load of E167 writes the
OR of the two parts into the device part, and the APR part loads at the
next edge (decision 44). After a load, the PS writes `BUS_REQ` =
`Io::requests`, `DEADLINE` and `CTY_WATCH`. The pending hit of the watch
is not state: a D that the PS computes from word 32 after the load is
equivalent.

### Memory

Decision 8 gives the form of the guest memory and the rule for the
accesses of the PS. Decision 11 gives the PL cache. Step 5 of "Run loop"
invalidates the lines that the PS wrote. This section adds:

- Guest memory is the first 4 MiB of the reserved region: 512 Ki words
  of 8 bytes, each with its check bits
  ([`memory-word.md`](../../../docs/memory-word.md), "The 64-bit word"). The devices
  of `ks10-machine` reach it through the memory type of
  [`memory-word.md`](../../../docs/memory-word.md), "The PS side", with the store of
  `plio::mmio`.
- The PL cache is write-through. A read that misses waits until the
  write queue has no write to the same line, and until each such write
  has its response. Thus a read does not pass a queued write to the same
  address ([`AGENTS.md`](../../../AGENTS.md), "Rules for the logic"), and the
  design does not rely on the order that B6 observed.
- `MEM_WORDS` gives the words of main memory. A memory cycle of the core
  to a word at `MEM_WORDS` or above is a nonexistent memory. It sets NXM
  ERR, which presets APR flag 27, and page-fails in the same word. No
  memory request goes out for it (`nxm_d` of `ks10_mem`, loaded at the
  step as `nxm` of `ks10_seq`). The model gives the same result in the
  same microcycle (`Machine::nonexistent_memory`). Neither takes the time
  of the three bus cycles of the KS10 ([`unknowns.md`](../../../docs/unknowns.md)).
- The model in the co-simulation and in `ks10-pl` gets the size of the
  system: `ks10_uop_set_memory_words` of the C interface
  (`Machine::set_memory_words`). `neoks10` and the tests of the model
  keep 512 Ki words (`ks10_machine::MEMORY_WORDS`).
- Until step R3, the guest memory of the system is 64 Ki words of block
  RAM (`ks10_gmem`, `MEM_WORDS` 0x10000 in `spec/regmap.toml`). The
  core asks it only for words below `MEM_WORDS`.

### Determinism

- With `TICK_MODE` "device time", the run depends only on the inputs and
  their device times. A run on the PL then equals a run of the model with
  the same inputs, microcycle for microcycle. A record of a run on the
  PL thus replays on `uop` ([`emulator.md`](../../../docs/emulator.md), "Program
  structure").
- An input from the terminal or the socket goes to the core at a stop.
  The PS stamps it with `INSTRUCTIONS` of the stop, the unit of the
  stamps of a record ([`time.md`](../../../docs/time.md), "Records and checkpoints";
  decision 43). The stamp is exact because `Console::run` takes input
  only at a NICOND word.
- `--pace realtime` sets `DEADLINE` to the device time that the wall
  clock allows, and waits at each stop. `--pace fast` sets no such
  limit.
- `--pace normal` uses `TICK_MODE` "wall clock". It cannot be repeated,
  as with the other processors.

### Stop cost

The ITS boot has a stop for each 174 active instructions to IN
OPERATION, and for each 90 to the login ("Workload"). The time of one
stop is a few register accesses on M_AXI_GP0 plus the work of the
device.

**[measured]** 2026-11-29, the PYNQ-Z2 with the memprobe design at
100 MHz (build a4249ad), Linux 6.18.65, the PS idle, `memprobe gp0`
(`emu/memprobe/src/gp0.rs`; two runs, the data in
[`data/gp0-latency.csv`](../../../docs/data/gp0-latency.csv)). The clock is the
free-running FCLK counter of the design:

| Access | Median | 99th percentile | Largest |
|---|---|---|---|
| Register read (100 000) | 150 ns | 150 to 170 ns | 106 µs |
| Register write (100 000) | 120 ns | 130 to 140 ns | 8.2 µs |
| 16 register writes (100 000) | 1.92 µs | 1.93 µs | 199 µs |
| Interrupt: from DONE in the PL to the wake of `read` on the UIO device (2000) | 27.3 to 27.9 µs | 29.9 to 48.3 µs | 96 µs |
| Poll: from DONE to the read of STATUS that sees it (2000) | 150 ns | 180 ns | 480 ns |

Each write waits for its response, because the UIO mapping is strongly
ordered. The largest values are rare stops of the program by Linux.

Results for the design **[estimate]**:

- A stop has 3 to 6 reads and 1 to 6 writes: about 0.8 µs for a
  doorbell stop, 1.1 µs for a deadline stop, and 1.1 to 1.6 µs for an
  I/O stop (M20 of [`pl-core-results.md`](pl-core-results.md), "Step
  R2e"). With the stops of the ITS boot (M2), this is about 1.9 to 2.2
  ms of register time in each second of device time to the login, 12.5
  to 18 ms in each second to IN OPERATION, and 1.2 to 1.4 ms in each
  second in the quiet ITS, before the work of the devices.
- A wake by the interrupt takes about 27 µs, the register time of about
  25 stops **[estimate]**, so the PS must poll while the guest is busy. The interrupt is for a wait of more than
  about 30 µs: the idle loop of the guest, a deadline far ahead. About
  3.2 % of the stops to the login come after such a gap, almost all from
  the DZ poll (M20).
- The stop record is therefore a block of consecutive registers, and a
  stop needs few accesses.

## Verification

- **Co-simulation at each microcycle.** Verilator runs the core, and the
  testbench runs the model through `ks10-capi`. After each microcycle,
  the testbench compares the state of the core with the microcycle
  record of the model (`ks10_uop_step`, `ks10_ucycle` of
  `spec/capi.toml`). The record also has the log of the bus and the
  devices: the answers to I/O cycles, INT 10, the bus request lines and
  the device writes to main memory. The testbench gives the same answers
  to the core at the same microcycles.
- **Programs.** The single-instruction programs of
  `emu/ks10-core-uop/tests/`, then the DEC diagnostics of `make diag`,
  then the ITS boot.
- **Fill.** The model starts with a fill value for the state that no
  reset defines. The testbench writes the same value into the core. Both
  fills of the tests run.
- **Model stops.** If the model stops ("unmodelled"), the comparison
  ends there. The core gives some value; that is not a result. The run
  counts as NOT RUN, and NOT RUN is not a pass: the testbench ends with
  exit status 1. A device read of corrected data of the model also ends
  a run as NOT RUN (decision 45).
- **Formal proofs.** The bridge: a read does not pass a queued write to
  the same line, and each request gets one answer. The register block:
  the AXI protocol. The stack of the CRA. From step R2e3, the proof of
  `ks10_regs` has the properties of the device stops (decision 48), each
  with a cover statement:
  - P4c and P4d with `DEV_WAIT`: STOP and HALT_NOW are held in the clock
    that decides the device stop, in each clock of `DEV_WAIT`, in the
    clock of the write of `DEV_REPLY` and in its pulse clock;
  - a P10 for `DEV_REPLY`: the reply reaches the core only in the clock
    after a write of `DEV_REPLY` in `DEV_WAIT`;
  - `DEV_WAIT` comes only after a word with a device condition;
  - CTRL.RUN, CTRL.STEP and CTRL.MASTER_RESET are lost in `DEV_WAIT`,
    and the state ports are lost in each wait;
  - a master reset in a read wait gives the sample of the signature and
    clears `BUS_REQ`;
  - after the write response of `IO_REPLY_HI` or `DEV_REPLY`, `running`
    is 1 or a stop has come.
  The selftest of `tb_ks10_sys` gives HALT_NOW and STOP at each clock of
  a run with a device stop, as step R2d does for the vector cycle. The
  load of the device part of E167 at that master reset is in `ks10_apr`,
  outside the proof of `ks10_regs`: the selftest checks it.
- **Mutants.** `make mutate` for each module with new behaviour.
- **The system of step R1c.** `tb/ks10/tb_ks10_sys.cpp` is the Verilator
  model of `ks10_sys` without the PS7. Its AXI master answers the protocol
  of `plio::sim`, so `ks10-pl` drives it with the register accesses that
  it makes on the board ("Step R1c").
- **The testbench of the core** is `tb/ks10/tb_ks10.cpp` (`make cosim`).
  It runs one build for each fill and each `CYCLE_CLOCKS` of
  `KS10_CYCLE_CLOCKS`. Its memory answers after a random number of clocks
  from the seed. The case list comes from the Rust side
  (`emu/ks10-core-uop/examples/cosim_cases.rs`), from the same file as
  the test of the model (`emu/ks10-core-uop/src/cases.rs`). It adds RDTIME, which
  the test of the model does not compare with `ks10-core-soft`: its
  result depends on the time base. `make cosim` writes the case files and
  links the testbenches again when the model changes.
- **Loaded control RAM.** The builds with an empty control RAM
  (`CRAM_FILE` "") load the ITS microcode through the port of the PS
  before each run (`tb_ks10 --load-cram`). The model gets the same words
  (`ks10_uop_new_cram`). Then all single-instruction cases run.
- **Random microwords.** `tb_ks10 --fuzz` fills the control RAM of both
  sides with random microwords from the seed of each run, and runs both
  from power on. The words have a bias, so that the model runs many
  microcycles before a stop (`random_word` in the testbench). The runs of
  odd seeds set TRAP EN and 1 MSEC EN on both sides. Each run gives both
  sides the same random `ucycle_ns` and the same random start values of
  the counters of decision 36. Half of the values are whole numbers of
  nanoseconds, and half are fractions with D from 1 to 65 535. Three in
  four runs with TRAP EN and 1 MSEC EN take 100 000 to 999 024 ns, so
  that the 1 ms ticks come often; the other runs spread over the range
  in powers of 2. One run in 8 starts `TIME` near its 64-bit wrap. A stop of
  the model ends such a run; it is not a failure.
  The result is the number of microcycles compared, with the ends counted
  by kind. Any difference fails. A seed whose run once differed goes into
  `tests/ks10-fuzz-seeds.txt`, which `make cosim` runs again.
- **Directed cases.** `tb_ks10 --directed` runs small control RAMs for
  words that random words reach seldom. Each must be equal for 50
  microcycles, with the number of device stops of each cause that the
  case gives.
  With `--coverage`, it prints the counts of each case, for example the
  page fails by kind.
- **Paging.** After each microcycle with a page write, at the start of a
  run with entries from the port and at the end of each run, the
  testbench compares all 512 entries of the page table: the port of the
  PS of the core against `ks10_uop_page_table` of the model. One random
  run in two first writes all 512 entries in random order on both sides
  (the port of the core, `ks10_uop_set_page_table` of the model): three
  in four valid, and three in four with a page below `MEM_WORDS`. The random words have more `SPEC/APR EN` words and the
  dispatches DISP 03, 23, 43 and 63. With `--fuzz --coverage`, the
  testbench counts the page writes (left, right, sweep), the page fails
  by kind, NXM and the reads of PF DISP with PAGING OK.
- **Program cases.** The `prog` lines of the case file
  (`cases::programs` of `ks10-core-uop`) are programs that run with
  CONTINUE and RUN from the halt loop to their HALT. Then the testbench
  compares the memory words and the page table. There are six programs:
  a user program of ITS with page refills and a page fail trap, a halt
  status block at a nonexistent address, and the four programs of the
  I/O cycles of the next item.
  `emu/ks10-core-uop/tests/programs.rs` checks the same programs on the
  model against values from the ITS microcode sources and the ITS system
  sources.
- **DEC diagnostics.** `make cosim-diag` runs DSKAA to DSKAH at each
  microcycle against the model (`tb_ks10 --diag IMAGE`, the images of
  `examples/diag_image.rs`), with 3 clocks and the fill 0. They read
  memory that they do not load as 0, as in `tests/diag.rs`. They run on
  the ITS microcode, and on the DEC microcodes V117, V123 and V130
  through the port of the PS (`--load-cram`). DSKAH has WRU cycles,
  and the testbench answers their stops. DSKEC, the paging diagnostic of
  the DEC microcode, runs under SUBSM on the DEC microcodes. The script
  of the CTY of the model answers the questions of SUBSM, and the
  testbench serves the device stops of the core with the model. It must
  print "END PASS 1." with no "ERROR" on V117, V123 and V130 (decision
  50).
- **The time base.** After each microcycle, the testbench compares
  `TIME`, the MSEC counter, their remainders and the tick with the
  microcycle record of the model. The single-instruction cases set the
  MSEC counter just before its carry, so a tick comes at the end of the
  first microcycle of each case. The directed cases put a tick into a
  `SPEC/CLRCLK` word, a page fail and a `MULTI SHIFT` word with FE SIGN
  0. They read DBM input 2 across a tick, and run at 999 024 ns and at
  10/3 ns with both remainders at their carries.
- **The wall clock.** `tb_ks10 --wall` runs the core alone with
  `TICK_MODE` wall clock and off, with random stops between the
  microcycles. After each clock it compares the counters with exact
  integer arithmetic. After each microcycle, E1 must be set exactly when
  the counter carried since the previous microcycle. The model has no
  wall clock that the core can follow at each clock, so this check has
  no model.
- **I/O cycles** (step R2d). At each stop of the core for an I/O cycle,
  the testbench checks the request against the record of the model (the
  fields `io` to `io_data` of `ks10_ucycle`), waits 0 to 19 clocks in
  which the request must not change, and answers with the answer of the
  model. A word that completes a write and starts a read has both
  stops, the write first. The random control RAMs have words of I/O
  cycles: one in 6 words builds a VMA with I/O flags and the address of
  a register that answers, starts the cycle, completes it, skips on the
  copy of the latch, or clears it. The odd seeds with bit 1 set the
  console input I/O DATA CYCLE. A run that ends with BAD DATA ERR of the
  model ends as a memory error: a write of the memory status register
  can force check bits, and the core has none before step R3. With
  `--coverage`, and at the end of each run, the testbench prints the I/O
  cycles by kind, with and without an answer and with the latch. With a
  control RAM that it loads (`--load-cram`, the directed cases and the
  random words), it also counts the words with `SKIP/-IO BUSY` by the
  copy that they read, and the words with `CLR IO BUSY` and `CLR IO
  LATCH`. The other runs print these counts as not counted. The directed
  cases cover the latch at the command, the copy, a cycle with no
  answer, WRU and vector cycles, `CLR IO BUSY`, a write taken and not
  taken, the console register with I/O DATA CYCLE 0 and 1, the memory
  status register, the PI level before `SPEC/LOAD PI`, a write and a
  read in one word, the copy of the latch in a page fail word, and the
  master reset. The program cases of `cases::programs` run the ITS I/O
  instructions on an adapter, the disk RH11, the memory status register,
  a register with no device (the page fail `%PFNXI`), the console
  register and a program interrupt with a WRU cycle. No vector cycle of
  `cases::programs` or of the random runs has an answer. An answered
  vector cycle, and a WRU answer with the bit of an adapter, need a
  device that requests an interrupt. The device programs of step R2e2
  ("The device side") are in the case file of `make cosim`. In each
  build, its cases answer 3 vector cycles **[measured]** 2026-12-02
  (the coverage line of `tb_ks10`;
  [`pl-core-results.md`](pl-core-results.md), "Step R2e2").
- **The doorbell case and the NOT RUN case** (decision 50). The doorbell
  case (WRAPR 012000, which sets APR flag 25) is a normal case. It runs
  after the master reset of decision 37, which clears the APR flags: the
  fill a5a5a5a5a5 sets flag 25 at power on. The core must stop with
  DOORBELL in the microcycle in which the model sets the flag, and the
  run then continues equal. A second case file has the NOT RUN case: an
  I/O read of 0,,100, at which the model stops. Each build must end it
  as NOT RUN with exit status 1, and `make cosim` checks that status.
- **On the board.** `neoks10 run --cpu pl` records a run; the replay on
  `uop` must give the same CTY output and the same instruction count.

**The device side** (step R2e2, decision 54). `tb_ks10` plays the PS
with the effects of the model. For each microcycle N:

1. Step the model, and keep the record `u`.
2. Run the core to the end of N. At each stop of the core:
   - At an I/O stop, answer as in step R2d. Before the answer, write
     `BUS_REQ` = `u.io_bus_req` and `DEADLINE` = `u.io_deadline`. The
     watch is not written there.
   - At a device stop, write the device writes of N
     (`ks10_uop_device_writes`) into the memory of the testbench,
     `BUS_REQ` = `u.bus_req`, the deadline and the watch of
     `ks10_uop_device_deadline`, and `dev_reply` with INT10 = `events`
     bit 0.
   - At each stop, `o_stop_time` must equal t0.
3. **Stop check.** The testbench predicts the device stop of N from t0,
   D and W: a NICOND word with t0 >= D; a pending hit of the watch, from
   `writes` bit 1 and `mem_address` of the records since the last device
   stop of a NICOND word or master reset; or a rise of APR flag 25 in a
   word that is not a page fail. The cause and the microcycle of the
   core must equal the prediction.
4. **Effect check.** In a microcycle with no I/O stop and no device stop,
   the record must have `events` = 0, no device writes, and `io_bus_req`
   = `bus_req` = R. In a microcycle with an I/O stop and no device stop,
   it must have `events` = 0, no device writes, and `bus_req` =
   `io_bus_req`. Otherwise the result is a difference: "a device effect
   of the model at a word where the core did not stop". `events` bit 1
   (APR flag 29) ends the run as NOT RUN (decision 45).
5. Between microcycles, when the instruction count changes, call
   `ks10_uop_script_tick`. If it returns 1, write a new deadline and
   watch.
6. **Master reset in a wait.** Before the reset, write `BUS_REQ` =
   `u.io_bus_req`. Compare N as in step R2d, except bits 8 to 14 of
   `latches` (E167): in a vector wait that dropped a request, the core
   still has the old value there. Compare those bits after the clock of
   the reset. Then write R, D and W of the model after the reset.
7. Compare `u` (decision 49 gives the clock of the signature).

- **The ITS boot** (`tb_ks10 --its-boot DISK`). Both sides power on, get
  the master reset, all ones in word 0 and the run to the halt loop.
  The model attaches a copy of the disk image and loads the boot program
  (`ks10_uop_attach_disk`, `ks10_uop_boot_disk_load`). The testbench
  copies the memory of the model (512 Ki words) and gives the core
  `BUS_REQ`, `DEADLINE` and the watch of the model. Then both sides run
  EXECUTE of JRST 1000 (`ks10_uop_set_console_data`), CONTINUE and I/O
  DATA CYCLE to the halt loop, and RUN, CONTINUE, TRAP EN, 1 MSEC EN and
  CACHE EN. The script answers "DSKDMP" with `its` and then ESC g. The
  end is "IN OPERATION" on the CTY of the model.
- **Directed cases.** The deadline: `STOP_TIME` one increment before
  `DEADLINE`, equal to it and after it, with the remainders at their
  carries; a word past the deadline that is not NICOND, then a NICOND
  word; a `DEADLINE` in the past when written; a `DEADLINE` written at a
  read stop of a NICOND word; `STOP_TIME` 2^64 − 1 with `DEADLINE` all
  ones. The watch: a write of word 32 before a NICOND word and in it; a
  write of another address; ENABLE 0; a write in a page fail word; a
  write of `CTY_WATCH` while a hit is pending. A NICOND word that writes
  a word that a device write of its stop also writes: the device value
  wins. The doorbell: a rise of flag 25, flag 25 already 1, a page fail
  word, and the case after a master reset with the fill a5a5a5a5a5.
  `BUS_REQ` and E167 at a device stop, a write stop, a read, WRU or
  vector stop, and a master reset in a vector wait with a pending
  request. INT10 in the record of the microcycle of a device stop. An
  I/O read, NICOND and a deadline in one word: the read stop, then the
  device stop. A `set_time` across the DZ deadline, then a NICOND word.
  In `tb_ks10_sys`: CTRL.MASTER_RESET in `DEV_WAIT`, the reset sequence
  of decision 48, STOP and HALT_NOW in `DEV_WAIT`, and a write of a
  state port in each wait; the selftest has these cases from step R2e3.
  [`pl-core-results.md`](pl-core-results.md), "Step R2e2", gives the
  cases of `tb_ks10` in this list that are not built.
- **Device programs** (`cases::device_programs`, beside
  `cases::programs`). `tests/programs.rs` checks each first on the model
  against the device sources. `tb_ks10` runs them from step R2e2, and
  `ks10-pl` from step R2e3, when it has the stop service (decision 56):
  - CH11: a write of the CSR with TCL and TEN. TCL sets TDN, and TEN
    with TDN requests an interrupt at the I/O write. It covers
    `BUS_REQ` at a write stop, the WRU bit of an adapter, an answered
    vector cycle, and a deadline stop with a change of the requests.
  - DZ11 transmit interrupt: a CSR write that sets TIE while TRDY is 1,
    with a line enabled. The PI system is on, with a handler. The
    answered vector cycle drops the request, so E167 changes at the
    answer.
  - CTY output: a character in word 33, a WRAPR doorbell, then a wait
    loop of NICOND words. The service comes 1 ms of device time later
    (25 000 microcycles at 40 ns) at a deadline stop, with INT 10 and the
    device write of word 33.
- **Random words.** They reach device stops: the 1 ms DZ deadline, and
  the doorbell words. The testbench serves them from the model.

**`make cosim-long`** (step R2e2, decision 55). The runs, one process
each, in the order in which they start. The end of each SUBSM program is
that of `tests/diag.rs`. The microcycles are M17a of
[`pl-core-results.md`](pl-core-results.md), "Step R2e".

| Run | Microcode | End | Microcycles |
|---|---|---|---|
| DSKDA, right half of the switches 010000 | V117 | "END PASS 1." | 906.5 M |
| DSKBA | ITS | "END PASS 1." | 614.7 M |
| ITS boot | ITS | "IN OPERATION" | 126.1 M |
| DSKAI to DSKCF under SUBSM (11 runs) | ITS | "END PASS 64." with no "ERROR" | 469.1 M, 39 M to 67 M each |
| DSKCG | ITS | Tests 1 to 8, as `tests/diag.rs` | 18.1 M |
| DSKAI to DSKCF (11 runs), DSKCG, under SUBSM | V117 | "END PASS 64." with no "ERROR" | 469.5 M and 319.2 M |
| DSKBA, DSKEA, under SUBSM | V117 | "END PASS 1." with no "ERROR" | 83.6 M, 50.7 M |

DSKAA to DSKAH, and DSKEC on V117, V123 and V130, stay in `make
cosim-diag`. At 512 Ki words, DSKDA skips its NXM test
([`discrepancies.md`](../../../docs/discrepancies.md), "DSKDA: the NXM test below 256
Ki words").

**The lockstep mode** (step R2e3, decision 56). `ks10-pl lockstep`:

1. **Start.** The power-up in step mode, as in `cases` (decision 21).
   Then, for each image: the guest memory goes to 0 on both sides (each
   word that is not 0, through `GUEST`); the master reset, all ones in
   word 0 and the run to the halt loop; and the start of `tb_ks10
   --diag` on both sides: the words through `GUEST`, PC through
   `ALU_REGS`, and the console bits 073. There is no EXECUTE. Each
   program of `tests/diag.rs` and of `tb_ks10 --diag` starts with a
   memory of 0. Without the clear, PASCNT of one image stays for the
   next, and DSKAB passes at once with the count of DSKAA
   **[measured]** 2026-12-02 (`ks10-pl dry-run lockstep`).
   Before the power-up, `TICK_MODE`, the increments and the four
   counters of the core must be DEVICE and those of the model
   (decision 68). With `--ucycle-ns X`, both sides change the
   increment after the power-up and before the first image: the core
   with `PlCore::change_increment`, the model with `set_ucycle_ns`. The
   time base of the core before the change, the result of the change
   and a new read after it must each be that of the model. One line of
   the text gives the counters before and after the change.
2. **Run.** CTRL.RUN with `RUN_LIMIT` = N.
3. **At each stop:**
   1. Read `STATUS`, `STOP_TIME`, `INSTRUCTIONS`, `MICROCYCLES` and
      `SIGNATURE`, and `IO_REQUEST` and `IO_DATA` if `IO_WAIT` is 1.
   2. Step the model up to `MICROCYCLES`, and fold each record into the
      chain of the signature (`sig::next`). A model microcycle before
      the stop with an I/O cycle, an `events` bit, a device write, a
      change of the requests, a rise of flag 25, or a device stop that
      the PS predicts from its own `DEADLINE` and watch is a difference:
      "the model ran devices, the core did not stop".
   3. Compare CAUSE with the prediction from the last record of the
      model and the `DEADLINE` and watch of the PS; `MICROCYCLES` and
      `INSTRUCTIONS`; `SIGNATURE` (at a read, WRU, vector or device stop
      the chain through the microcycle before the stop; at a stop that
      ends the run the chain through the last microcycle; on a
      difference, the trace gives the first microcycle); and
      `STOP_TIME` with the time of the model before that microcycle.
   4. Serve the stop with the stop service: `GUEST` (only at a read or
      device stop), `BUS_REQ`, `DEADLINE` and `CTY_WATCH` if they change,
      then `IO_REPLY_HI` or `DEV_REPLY`.
   5. Compare the effects of the PS with the record of the model: the
      answer, its latch and whether a write was taken; the device writes;
      INT10; `BUS_REQ` (`io_bus_req` at an I/O stop, `bus_req` at a
      device stop).
   6. At a LIMIT stop: `TIME`, `TIME_REM`, `MSEC` and `MSEC_REM`
      against the time base of the model (5 reads), then the script,
      then CTRL.RUN.
4. **Memory of the PS devices until step R3.** `PsBus.memory` is a copy.
   Before each `Console::run`, the PS reads words 32, 33 and 35 from
   `GUEST`. While host input waits, it reads word 32 before each
   `Console::deadline`, because a processor write of word 32 while no
   input waits makes no stop: each SUBSM program writes word 32 four
   times with no input pending (M6). After `Console::run`, the PS writes
   the words of `take_device_log` through `GUEST`. A PS device that needs
   another word (DMA) ends the session as NOT RUN; the diagnostics have
   none.
5. **Script.** `Script::tick` counts instructions, and the core has no
   stop at an instruction count before step R5. The PS runs the script
   at each LIMIT stop. When the script types, the text goes into both
   consoles at that microcycle boundary, and the PS writes `DEADLINE` and
   `CTY_WATCH`. This is exact because `Console::run` takes input only at
   a NICOND word. The answers come at other instruction counts than in
   `tests/diag.rs`.
6. **End of an image.** HALT, or the pass text, gives the full compare of
   the fast pass: the state, the four counters, the RAM file, all guest
   memory, the page table, and the CTY text of the PS against that of
   the model. A
   program passes with PASCNT, or with "END PASS n." and no "ERROR". A
   stop of the model is NOT RUN, with exit status 1. A halt on V117 at
   64 Ki words writes the halt status block to a nonexistent address and
   can miss the halt loop, so the session has a stall limit, as
   `tests/diag.rs`.
7. **Fill.** Only the bitstream with the fill 0: the diagnostics read
   memory that they do not load as 0.

| Session (one power on each) | `make cosim-sys` (expected text), 3 clocks, fill 0 | `cosim-sys-quick` | Board, after a new load |
|---|---|---|---|
| DSKAA to DSKAH, ITS | Yes | DSKAA only, at 40 ns and at 1000/3 ns | Yes |
| DSKAA to DSKAH, then DSKEC and DSKEA under SUBSM, V117 (`--load-cram`) | Yes | No | Yes |
| DSKEC under SUBSM, V117, `--ucycle-ns 1000/3` (decision 69) | Yes | No | Yes |
| DSKAI on V117; DSKDA on V117 with the right half 014000 (INHBLT and INHNXM) | No | No | Optional |

A lockstep session passes on its own compare: exit status 0 and each
stop equal. If `make cosim-sys` ran the same session, the standard
output must also be equal. Of the sessions of the board, only the
session on V117 has CTY stops: DSKEC and DSKEA have 8 each, and the
texts of `cases` and of the session on ITS have none **[measured]**
(the texts of `make cosim-sys`, 2026-12-03). So that session is the
check of `CTY_WATCH` on the board. `make cosim` stays at about 4 min, so
`cosim-sys-quick` gets at most the DSKAA session on one build. SUBSM on
the ITS microcode does not run at 64 Ki words
([`unknowns.md`](../../../docs/unknowns.md)), so the board runs DSKAA to DSKAH only on
ITS.

**The time base registers** (step R2f, decision 70). The proof of
`ks10_regs` gets the group P13. The counters of the core are free inputs
of the harness, as `cycles` is.

- (a) `TICK_MODE` and the increments change only in the clock after a
  write beat of their offset, while `acc_state` holds, and for the
  increments not in WALL. In the other direction, each such accepted
  beat gives its value, masked to the width of the field, also in the
  clock of a PL reset. A PL reset alone does not change them.
- (b) The same two directions for the four staging registers.
- (c) `time_we` is 1 exactly in the clock after an accepted beat of
  `TIME_HI`, and its data are the staging registers and that beat. P1
  and P2 include `time_we` as a port write, and P11d as a port that is
  lost in each wait. P9 includes `time_we` and the accepted writes of
  `TICK_MODE` and of the increments as writes that clear FRESH; a write
  of a staging register does not clear it.
- (d) A write of the 11 registers that is not accepted sets `BAD_WRITE`
  (P6). In the other direction, an accepted write leaves a `BAD_WRITE`
  of 0 at 0.
- (e) P8 for `TIME`, `STOP_TIME`, `INSTRUCTIONS` and `RUN_CLOCKS`, as for
  `MICROCYCLES`: a read of `_HI` after a read of `_LO` gives bits 63:32
  of the value at that read of `_LO`, also with reads of the other `_LO`
  registers between them.
- (f) A read of `MSEC`, `MSEC_REM` or `TIME_REM` gives, in its field, the
  value of the input in the clock in which the read multiplexer takes
  it. A read of `TIME_LO` gives bits 31:0 of the input in the clock in
  which `rdata` and the hold register load from `v64`. A read of
  `TICK_MODE` or of an increment register gives its value.
- Covers: a store; an increment write after a PL reset; an accepted
  write in the clock of a PL reset; an accepted write with `BAD_WRITE`
  0; a lost write of each class; a read
  of `TIME_HI` after reads of `TIME_LO` and `STOP_TIME_LO` in each order.
- The time limit of the task `prove` is 600 s. If P13 makes the proof
  exceed it, the result is a timeout, not a pass. The limit then goes up
  in `ks10_regs.sby`, with the measured time in the commit.

The selftest of `tb_ks10_sys` gets these steps. The testbench computes
each expected counter itself, with 128-bit integers and the formula of
[`time.md`](../../../docs/time.md), "Two counters, one event". It does not take an
expected value from a read of the core.

1. `VERSION` 7. At power on: `TICK_MODE` 1, the increments of 40 ns, the
   four counters 0, and `TIME_HI` 0 when it is read before `TIME_LO`.
   FRESH falls at the first accepted write of `TICK_MODE`, of `INC_Q`
   and of `TIME_HI`, each from a new power on, and not at a write of
   `MSEC`. The staging registers are 0 after the configuration: a store
   of `TIME_HI` alone takes them.
2. The counters against exact integers: a loop that writes DBM input 2
   to the RAM file at 40 ns, then for each increment below the change of
   decision 64, a run of n microcycles, and the compare of the four
   counters and of DBM input 2.
   - 999 024 ns: Q 999 024 (bit 19 of `INC_Q`), A 4095 (each bit of
     `INC_A`). A tick comes in almost each microcycle.
   - 1 + 65 534/65 535 ns: R 65 534 and D 65 535 (each bit of `INC_RD`
     except bit 0 of R), M 655 350 000 (bit 29 of `INC_M`), and a
     `MSEC_REM` with high bits.
   - 243 + 1/65 535 ns: B 652 925 246 (bit 29 of `INC_B`), R 1.
   - One increment from the seed with D > 1.
   - Before one of the runs, a store of `TIME` 2^32 − 1000: the run
     carries into `TIME_HI`, and the read of `TIME_HI` gives 1.
   - At least one change scales a `TIME_REM` that is not 0.
3. The store and the staging. Writes of `MSEC` to `TIME_LO` without
   `TIME_HI` change no counter. `TIME_HI` stores all four, and DBM input
   2 shows the new MSEC counter in the next microcycle. A second store,
   after writes of `TIME_LO` and `TIME_HI` only, takes the staged
   `MSEC`, `MSEC_REM` and `TIME_REM` of the first store. `STOP_TIME` and
   `DEADLINE` do not change at a store. After the next CTRL.STEP,
   `STOP_TIME` is the stored `TIME`. A read of `TIME_LO` between the
   reads of `STOP_TIME_LO` and `STOP_TIME_HI` does not change the high
   half of `STOP_TIME`, and the reverse order does not change that of
   `TIME`.
4. The tick from a store: `MSEC` 07777 and `MSEC_REM` M − 1 with 1 MSEC
   EN 1. One CTRL.STEP sets the 1 ms flag (`S_LATCHES` bit 1) at the end
   of that microcycle, not before.
5. CTRL.TICK with 1 MSEC EN 0 clears the flag of step 4 (decision 66).
6. Lost writes: each of the 11 registers in a run, in a read wait, in a
   write wait and in `DEV_WAIT`. Each sets `BAD_WRITE` and changes
   nothing, also no staging register. A write of `INC_Q` in the clock
   of a PL reset, with the core stopped, is accepted.
7. Wall clock: with `TICK_MODE` 2 while the core is stopped, `TIME`
   advances by the increment in each clock between two reads; the
   testbench counts the clocks. An `INC_*` write is lost with
   `BAD_WRITE`, and a store is accepted. `TIME_HI` holds the high half
   of the read of `TIME_LO` across a carry of bit 31. The pending tick
   of decision 65: with 1 MSEC EN 1, a stop in WALL longer than one
   tick, then `TICK_MODE` 1 and one CTRL.STEP give no tick; the same
   with a store in place of the change of the mode.
8. OFF: with `TICK_MODE` 0, and again with 3, `TIME` does not change
   over 1000 clocks and over a CTRL.RUN of 100 microcycles, and no tick
   comes. Then back to 1.
9. A PL reset and a CTRL.MASTER_RESET keep `TICK_MODE`, the increments,
   the staging registers and the counters. `DEADLINE` goes to all ones
   at the PL reset, as in version 6.

The quick `cases` session of `make mutate` writes no time register, so
for a mutant of the write path the selftest with seed 1 is the only
test that can kill it. Step 2 therefore uses fixed increments that reach
each bit of each field.

The sessions of step R2f on the board. Each starts after a new load of
the bitstream, with `--build` of its bitstream. The bitstreams are those
of `make synth-ks10` with 3 clocks and both fills. The expected texts
come from `make cosim-sys` in `build/tb/ks10/`.

| Session | Fill | Expected text |
|---|---|---|
| `ks10-pl info` | Both | `VERSION` 7, `TICK_MODE` DEVICE, increment `40` (no file) |
| `ks10-pl cases --mem-wait 0`, `--mem-wait 5`, `--load-cram` | Both | `sys-c3_f<fill>-w0.txt`, `-w5.txt`, `-load.txt`: equal to step R2e3 |
| `ks10-pl cases --quick --not-run-case` | Both | `sys-c3_f<fill>-notrun.txt`: NOT RUN, exit status 1 |
| `ks10-pl lockstep` DSKAA to DSKAH (ITS) | 0 | `sys-lockstep-its.txt`: equal to step R2e3 |
| `ks10-pl lockstep` DSKAA to DSKAH, DSKEC, DSKEA (V117) | 0 | `sys-lockstep-v117.txt`: equal to step R2e3 |
| `ks10-pl lockstep DSKEC.txt --load-cram V117.mem --ucycle-ns 1000/3` | 0 | `sys-lockstep-v117-u333.txt` (new; decision 69) |
| DSKAI and DSKDA with INHNXM, as in step R2e3 | 0 | Optional: exit status 0, no expected text |

That is 11 loads of a bitstream, without the optional sessions. The new
session has 4175 device stops and 10 657 LIMIT stops; DSKEC at 40 ns has
1433 and 18 142 **[measured]** 2026-12-03 (M1 and M4 of
[`pl-core-results.md`](pl-core-results.md), "Step R2f").

## Step R1c

Step R1c puts the core of step R1 on the PYNQ-Z2 and checks it there
against the model (decisions 20 to 27). This section gives the design of
the system, the program `ks10-pl` and the procedure on the board. The
checks on the host come before the run on the board. The results are in
[`pl-core-results.md`](pl-core-results.md), "Step R1c".

**The design.** `ks10_top` has the PS7 cell and `ks10_sys`:

- `ks10_regs`: the register block on M_AXI_GP0, block `ks10` of
  `spec/regmap.toml`, version 7 since step R2f. It takes one
  request at a time and answers each one. It has the run control
  (CTRL.RUN, STEP, STOP, HALT_NOW, TICK, MASTER_RESET, RUN_LIMIT), the
  stop causes, the ports of the state, the reads of the state after the
  last microcycle (`S_*`), and the interrupt.
  The PL reset clears the run control, and it does not end a request
  (2026-11-30). While the reset is 1, the block takes no read address,
  write address or write beat; a request in progress gets its answer.
  Reason: the master of M_AXI_GP0 does not reset with the PL, and a
  request without an answer stops the PS.
- `ks10_core`: the core of step R1, with the read ports of decision 22.
- `ks10_gmem`: `MEM_WORDS` words of guest memory in block RAM (64 Ki
  words since step R2c), with the fill word in each word at power on. It
  answers a read 4 clocks after the request and a write 1 clock after
  it, each from a register, plus `MEM_WAIT` clocks. The core asks only
  for words below `MEM_WORDS`; a larger word is a nonexistent memory of
  the core ("Memory").
- `ks10_sig`: the signature and the trace (decision 23).

FCLK0 at 100 MHz clocks all of it (decision 1). The design has no HP port.

**The run control.** A microcycle starts only while the core is stopped
and no microcycle is in progress. The first microcycle of a run waits for
`settled` (decision 22). In a run, the clock after the end of each
microcycle checks the stop conditions, from registers only: a read,
WRU or vector cycle that waits for the PS (CAUSE IO_READ, WRU or
VECTOR), a device stop that waits in `DEV_WAIT` (CAUSE DOORBELL,
DEADLINE or CTY, in the order of decision 48), the halt rule (HALT),
RUN_LIMIT (LIMIT), and HALT_NOW or CTRL.STOP at a SPEC/NICOND word or in
the halt loop (OPERATOR). Without a condition, the next microcycle
starts in that clock. An I/O write stops the run in the last clock of its
microcycle (CAUSE IO_WRITE). The answer of the PS (`IO_REPLY_HI`)
continues the run: after a read, the clock after the answer checks the
other stop conditions of the microcycle, and the next microcycle waits
for `settled`. `DEV_REPLY` ends a device stop in the same way (decision
48). So a microcycle of a run takes CYCLE_CLOCKS + 1 clocks plus the
memory clocks, and a word of the long form 2 × CYCLE_CLOCKS + 1 clocks
(decision 26).

A CTRL.STOP or CTRL.HALT_NOW from an accepted RUN or STEP to the end of
the run waits in a request. An I/O stop does not end the run: the wait
for the answer is part of the run. The PS cannot know in which clock
its write arrives, so no clock of the run loses it (2026-12-02). STOP
waits in each clock of the run, except the clock in which the run
ends: there it has no effect. HALT_NOW waits in a microcycle, at an I/O
stop and while the I/O cycle waits. HALT_NOW in a clock with no
microcycle and no I/O wait ends the run at once. After the answer, the
stop conditions of the microcycle apply the request. A master reset
that ends a wait clears the requests. From step R2e3, STOP and HALT_NOW
also wait in `DEV_WAIT`, and a master reset in `DEV_WAIT` is lost
(decision 48).

**The program `ks10-pl`** (`emu/ks10-pl`) has these commands:

- `info`: the identification, STATUS and the counts.
- `rom`: the control RAM and the dispatch ROM against the ITS microcode.
- `cases`: a session from one power on (decision 21). The power-up runs
  in step mode. Pass `step` runs each case with CTRL.STEP and compares
  each field of the record, the 2901 registers, Q, the stack, the counts
  and the signature after each microcycle. Pass `fast` runs each case
  with CTRL.RUN to the halt rule, and compares the cause, the counts, the
  signature, the state and the memory words of the case. If the
  signature differs, the trace gives the first microcycle that differs.
  After each pass, it compares the whole RAM file and the guest memory.
  The console actions of a case are those of `tb/ks10/tb_ks10.cpp`.
  After the cases of each pass, the program cases (`cases::programs`)
  run. Before each program and after the last one, both sides get the
  master reset (CTRL.MASTER_RESET and `Machine::ctrl_master_reset`), all
  ones in word 0 and the run to HALT LOOP. The device programs
  (`cases::device_programs`) follow the programs; with `--quick`, pass
  `step` leaves them out. `--no-programs` leaves the programs out. A
  session also compares the 512 entries of the page table. The stop
  service of the PS (`service.rs`, decision 56) serves each stop of the
  core that waits, with its own devices, its `Console` and its memory
  status register (`ks10_machine`), as `neoks10` will. At each such stop
  the model steps to the microcycle of the stop. The cause must be the
  stop that the PS predicts, and the request, `STOP_TIME`,
  `INSTRUCTIONS`, `SIGNATURE` and the effects of the PS must be those of
  the model. A microcycle of the model in which the core does not wait
  must have no I/O cycle and no device effect. The doorbell case runs
  after a master reset at the end of the cases. `--not-run-case` adds
  the NOT RUN case after the cases (decision 50).
- `lockstep`: the DEC diagnostics at full speed, compared at each stop
  ("Verification", "The lockstep mode").
- `dry-run`: the session on a model of the block (`FakeKs10`), without the
  PL.

`--sim TB` drives the Verilator model `tb/ks10/tb_ks10_sys.cpp` in place
of the board, through the same trait `plio::Regs`. The text that `cases`
writes on standard output is the same for the board and for the model of
the same `CYCLE_CLOCKS` and fill. `BUILD` differs: it is the commit in a
bitstream and `5eed0001` in the model. So `cases` writes `BUILD` and the
times to standard error, and `--build HEX` refuses a core with another
value. `make cosim-sys` writes the expected text of each session into
`build/tb/ks10/`.

**Timing.** `make synth-ks10` builds the system for each value of
`KS10_SYNTH_CLOCKS` and each fill with `fpga/ks10/build.sh`. The timing
exceptions of `fpga/ks10/build.tcl` are the multicycle paths of
decision 13: from the state of
the core to the state, to the counts of the sequencer and to the write
data of the guest memory. The paths into the register block and the
signature keep one clock (decisions 22 and 27), and so do the paths from
the time base (decision 36). Decision 25 gives the
number of clocks of the board build. The slacks are in
[`pl-core-results.md`](pl-core-results.md), "Step R1c", "Timing".

The procedure:

1. Build the bitstreams from a commit with no changes: `make synth`. Its
   first 8 hexadecimal digits are `BUILD` (B below). Then run
   `make cosim-sys` and `make cross`. The program is
   `emu/target/armv7-unknown-linux-musleabihf/release/ks10-pl`. Copy it
   to the board.
2. Before each session, load the bitstream with `jtag/load.sh` of the
   board repository: `sh 3rdparty/PYNQ-Z2/jtag/load.sh
   build/fpga/ks10-c3-f0000000000/ks10-c3-f0000000000.bit`. A session
   needs the core at its power on (decision 21).
3. Run each session on the board as root. Save the standard output, and
   compare it with `diff` against the file of `make cosim-sys`. The two
   texts must be equal, and the exit status must be 0.

| Session (after a new load) | Expected text in `build/tb/ks10/` |
|---|---|
| `ks10-pl info --build B`, then `ks10-pl cases --build B` | `sys-c3_f0000000000-w0.txt` (for `cases`) |
| `ks10-pl cases --build B --mem-wait 5` | `sys-c3_f0000000000-w5.txt` |
| `ks10-pl cases --build B --load-cram` | `sys-c3_f0000000000-load.txt` |
| `ks10-pl cases --build B --quick --not-run-case` (exit status 1) | `sys-c3_f0000000000-notrun.txt` |

`info` has no expected text: its exit status checks `BUILD`, and it must
show FRESH 1, and `TICK_MODE 1 (DEVICE)` with the increment 40 ns and
the counters 0. The bitstream
`build/fpga/ks10-c3-fa5a5a5a5a5/ks10-c3-fa5a5a5a5a5.bit` then runs the
same sessions against the files `sys-c3_fa5a5a5a5a5-*.txt`. The NOT RUN
session must end with exit status 1 and the line "NOT RUN [IORD of
controller 0, address 100]".

The lockstep sessions ("Verification", "The lockstep mode") run on the
bitstream with the fill 0, each after a new load. The images and the
file of V117 are those of `make cosim-sys` in
`build/tb/ks10/lockstep/`; copy them to the board.

| Lockstep session (after a new load) | Expected text in `build/tb/ks10/` |
|---|---|
| `ks10-pl lockstep --build B DSKAA.txt DSKAB.txt DSKAC.txt DSKAD.txt DSKAE.txt DSKAF.txt DSKAG.txt DSKAH.txt` | `sys-lockstep-its.txt` |
| `ks10-pl lockstep --build B DSKAA.txt` ... `DSKAH.txt DSKEC.txt DSKEA.txt --load-cram V117.mem` | `sys-lockstep-v117.txt` |
| `ks10-pl lockstep --build B DSKEC.txt --load-cram V117.mem --ucycle-ns 1000/3` | `sys-lockstep-v117-u333.txt` |
| Optional: `ks10-pl lockstep --build B DSKAI.txt --load-cram V117.mem`, and the same with `DSKDA.txt` (the right half 014000) | None (exit status 0) |

## Open items

- Whether the whole core meets timing with a microcycle of 2 clocks
  (decision 13). Step R4 decides it. The system of step R1c misses 2
  clocks by 2.02 to 2.31 ns on the path of two sums of decision 25
  **[measured]** ([`pl-core-results.md`](pl-core-results.md), "Step R1c",
  "Timing"). Candidates: the next address for each value of the SCAD 00
  dispatch and the skip, with a late selection ("Timing experiment").
- A formal proof of the stack of the CRA ("Verification"). The core has
  none yet.
- Whether the long form (decision 26) stays. Step R4 decides it with
  `make synth-ks10`. Without it, 16 words in each control RAM put SCAD
  of 10 bits in series with the sum of 40 bits **[measured]** 2026-11-30
  (static scan). Its share of the microcycles in the ITS boot is not
  measured; in the single-instruction cases it is 0.32 % **[measured]**
  2026-11-30 (decision 26).
- `ks10_seq` has one clock without a microcycle between two microcycles
  of a run: a microcycle takes CYCLE_CLOCKS + 1 clocks plus the memory
  clocks. Microcycles without that clock are a change of step R4. The
  lookup of decision 35 gains most without it. The rule of `tb_ks10_sys`
  that run clocks equal step clocks changes with the lookup (step R3).
- Verilator does not model the read of a block RAM in the clock of a
  write to the same word. The reload of the microinstruction register
  while the core is stopped can read a word in the clock of its write
  through port B; the next clock reads it again, and a microcycle never
  starts in the clock of a port write (decision 22). The board covers it.
- The PL cache of step R3 (decision 35): a write hit updates the line,
  and a write miss allocates no line; a miss of an early lookup does not
  start a refill at first, and step R3 counts these misses. XPCW reads a
  word in the microcycle after its write
  ([`discrepancies.md`](../../../docs/discrepancies.md), "XPCW").
- Whether the PL answers WRU cycles without a stop. Step R5 decides it
  with the stop time measured on the board. The counts are in decision
  52: at most about 2 ms in each second in the measured workloads, and
  below about 0.2 ms in each second outside DSKDA and short bursts
  **[estimate]**.
- The I/O stops of step R2d and the device stops of step R2e are inside
  the microcycle ("Stops inside a microcycle"). A protocol with all
  stops between microcycles moves effects in the model; it is not
  checked.
- The stop for an ECC event of decision 39 comes with the memory bridge
  of step R3. Until then, the memory status register of the PS sees no
  ECC event of the core, and a write of the guest that forces check
  bits has no effect in the core. `tb_ks10` ends a random run in which
  the model sets BAD DATA ERR as a memory error.
- Whether a device read with corrected data sets APR flag 29
  ([`unknowns.md`](../../../docs/unknowns.md)). Step R5 decides it with the path of a
  checkpoint. Until then, a record with the flag ends a run as NOT RUN,
  and the core has no preset for it (decision 45).
- The speed of the lockstep mode on the board: about 54 600
  microcycles in each second, set by the model on the A9 **[measured]**
  2026-12-03 ([`pl-core-results.md`](pl-core-results.md), "Step R2e3").
  DSKEC on V117 takes 331.7 s, and DSKEA 928.2 s. A long session, for
  example the ITS boot, needs the record path of step R5: the board
  records the stops, and the host replays them.
- The memory of the system of 64 Ki words in block RAM. On V117, each
  SMCPU program, DSMMB and DSMMC pass at 64 Ki words on the model, and
  DSKDA passes with INHNXM (M18). DSKDA with its NXM test fails below 256
  Ki words on the model. Step R2e1 found no source that shows the data
  path of the model wrong, and the case stays open
  ([`discrepancies.md`](../../../docs/discrepancies.md), "DSKDA: the NXM test below 256
  Ki words"). So DSKDA runs with INHNXM there. The SUBSM programs on the
  ITS microcode make no progress below 112 Ki words
  ([`unknowns.md`](../../../docs/unknowns.md)). The ITS boot on the board waits for
  step R3: 512 Ki words do not fit in block RAM.
- The 1 ms DZ poll gives 58.8 % of the stops of the ITS boot to the
  login, and almost all the wakes by the interrupt in the quiet ITS (M2b
  and M20 of [`pl-core-results.md`](pl-core-results.md), "Step R2e"). A
  change of `Dz11` could remove it: set a deadline only while a line has
  host input. That changes `ks10-machine` and the state of a checkpoint,
  and its effect on the counts is not measured. Step R5 decides it with
  the stop time on the board. While the poll stays, it hides a missing
  doorbell stop in the long runs; the stop check and the negative run
  with a poll of 50 ms of decision 54 cover that.
- Words and devices that no measured run has: DZ receive input, the IMP,
  the tape on the PS in the lockstep mode, a NICOND word with an I/O
  cycle or with a write of word 32, a doorbell while a CTY service is
  pending, and a read that changes the requests (M7). The directed cases
  of step R2e2 have a NICOND word with an I/O read, a NICOND word with a
  write of word 32, and a doorbell while a CTY service is pending. No
  directed case has a read that changes the requests
  ([`pl-core-results.md`](pl-core-results.md), "Step R2e2"). The devices
  wait for step R5, with DMA through the reserved region of step R3.
- The margin of the timing. Step R2e3 meets timing with 3 clocks by
  0.382 ns (fill 0) and 0.522 ns (fill a5a5a5a5a5) **[measured]**
  ([`pl-core-results.md`](pl-core-results.md), "Step R2e3"); step R2d
  had 0.485 ns and 0.624 ns. The worst path starts in the register block,
  and ends in its read multiplexer or in the trace memory. Some paths from the
  state of the core through the register block have the multicycle
  exception but one clock in function, in the corner of a PL reset;
  they meet one clock in the builds of step R2e3, and no constraint
  guarantees it (the same section). Step R2f adds the registers of version 7 to that
  multiplexer.
- The wall clock (`TICK_MODE` 2, step R5). `STOP_TIME` is the time at
  the start of the word (decision 43), and the device stops and the
  watch work in the same way. `--pace realtime` sets `DEADLINE` from the
  wall clock. No test of step R2e covers this. A change from WALL and a
  store in WALL lose a pending tick (decision 65); step R5 decides both
  cases.
- The paging cases on the DEC microcode V117 with `--load-cram` of the
  Plan row R2c. The paging program of `tb_ks10` and `ks10-pl` uses ITS
  paging (LDBR and the page map of ITS). DSKAA to DSKAG run on V117 in
  co-simulation, but they write no page table entry. DSKEC, the paging
  diagnostic, runs under SUBSM. SUBSM writes its first character to the
  CTY after 4680 microcycles (4679 on V130), before the first test of
  DSKEC. Up to there, the page writes are two sweeps and there is no
  page fail
  ([`pl-core-results.md`](pl-core-results.md), "Step R2c"). From step
  R2e2, DSKEC must pass in `make cosim-diag` on V117, V123 and V130
  (decision 50); it passes at 64 Ki words on the model (M18).
- The path of the state of a checkpoint to the copies in the hardware
  ("Registers", the open item there). A run from a checkpoint of the
  model repeats the saving run only with the page table and the copy of
  the 1 ms flag of the checkpoint
  ([`checkpoint.md`](../../../docs/checkpoint.md), decision 4). The page table has the
  port `PAGE_TABLE`; the register map has no port for that copy yet.
- No session on the Verilator model or the board has a `TIME_REM` that
  is not 0 at a change of the increment. Each session changes D from 1
  once, so `TIME_REM` is 0 at the change, and the scale of the MSEC
  remainder is an exact × 3 (decision 68). The selftest of
  `tb_ks10_sys` checks the logic with a `TIME_REM` that is not 0, and a
  test of `tests/session.rs` checks the driver on `FakeKs10`. Only their
  combination on the Verilator model or the board is missing. Step R5
  decides whether a session needs it.
- From about 70 000 ns for each microcycle, no instruction completes on
  the model: DSKEC on V117 at 70 000, 100 000 and 999 024 ns, and DSKAA
  on the ITS microcode at 70 000 ns, complete no instruction in
  10 000 000 microcycles **[measured]** 2026-12-03 (M3 and M10 of
  [`pl-core-results.md`](pl-core-results.md), "Step R2f"). At 70 000 ns
  a tick comes in each 14.3 microcycles, and the microcode can take each
  tick before it completes an instruction **[estimate]** (basis: the
  interval only). The cause is not examined.
- DSKEC on V117 fails at 10 000, 30 000 and 50 000 ns for each
  microcycle. At PC 031740 it prints "ERROR IN KS10 KL-PAGING TEST -
  INDIRECT PAGE POINTER CHAIN" with CORRECT 777777 770000 and ACTUAL
  000000 034423, then "UNEXPECTED TIME TO SCAN CHAIN" and "END PASS 1."
  **[measured]** 2026-12-03 (M3, "Step R2f"). That the test compares
  the time of the scan with a limit is an **[estimate]** (basis: the
  text of the message). The listing of DSKEC is not in the files of
  `make diag` or of `references/`, so the limit is not examined.
- The offsets of the memory bridge. The plan of version 1 put its
  registers at 0x104 to 0x124. Version 7 uses 0x104 to 0x128 for the
  time base (decision 62), so step R3 must take other offsets.
- The depth of the write queue of the memory bridge. No measurement gives
  it yet: Part C of [`mem-path-experiment.md`](../../../docs/mem-path-experiment.md)
  is to give it, and Part C has not run. Step R3 builds the bridge and
  needs it.
