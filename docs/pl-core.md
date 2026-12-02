# The first core in the PL

This document is the design of the first processor core in the PL and of
its interface to `neoks10`. The core runs the assembled ITS microcode on
a data path with the structure of the KS10 data path (decision 12). Its
reference is the microcode-level model
`emu/ks10-core-uop` ([`microcode-model.md`](microcode-model.md)): the two
are compared at each microcycle, exactly.

State (2026-12-02): steps R1, R1b, R1c and R2a to R2d are done in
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
(2026-11-30) give the design of step R2.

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
| R2e | The deadline, `BUS_REQ`, INT 10, the doorbell, `CTY_WATCH`; a lockstep mode of `ks10-pl`; `make cosim-long` | In co-simulation: SMCPU on ITS and on the DEC microcode, DSKDA, the ITS boot to IN OPERATION; lockstep diagnostic sessions on the board |
| R2f | The registers of steps R2b to R2e in a new version of the register map, the formal proof of `ks10_regs`, mutants of the new modules, `make synth` with 3 clocks (2 clocks for the record) | Timing report; the sessions on the board |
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
  ([`AGENTS.md`](../AGENTS.md), "Rules for the logic").
- The DEC 8080 program does not run in the PL. The console is the
  high-level console of `neoks10` ([`console-interface.md`](console-interface.md)).

## Inputs to the design

### The model

The model gives the data path, the order of the effects in a microcycle,
and the point of each I/O cycle in a microcycle. The RTL copies the behaviour, not the
code. Facts from [`microcode-model.md`](microcode-model.md) and
[`data-path.md`](data-path.md) that set the structure of the RTL:

- The control RAM has 4000 (octal) words of 96 bits, and the dispatch ROM
  has 512 words of 36 bits **[manual]** (EK-OKS10-TM-002 5.4.3, 5.4.4.1).
  MICRO assembles a word of 108 bits in the layout of its listing. The
  core, the port of the PS and the C interface use this 108-bit form.
  The control RAM keeps the 93 bits of it that the RAM file carries
  (`CRAM_CARRIED`, "Storage") **[microcode]** (`ks10`, `.RAMFILE`;
  [`microcode-model.md`](microcode-model.md), "The control RAM").
- The RAM file has 1024 words of 36 bits **[manual]** (5.5.3). It holds
  the AC blocks, the workspace and the cache data at 1000 to 1777. The
  model and the core keep no cache data there (decision 29).
- The page table has 512 entries by VMA 18–26, and the cache directory
  has 512 entries by VMA 27–35 **[manual]** (MP00540 DPM6 rev C, DPM7
  rev B). The core has no cache of the KS10 (decision 29).
- The arithmetic unit is ten Am2901 slices with 16 registers and Q. The
  model computes it for the whole 40-bit word (`alu.rs`). Before that
  change, 20 million random cases gave no difference from the slices
  **[measured]** ([`data-path.md`](data-path.md), "Arithmetic unit").
- A memory function takes two microinstructions: one starts the cycle,
  one completes it **[manual]** (5.6). If the data is not there, the
  processor clock waits **[manual]** (5.6.1).
- The model has no I/O bus time: an answered I/O cycle sets I/O LATCH
  at once ([`microcode-model.md`](microcode-model.md), "I/O cycles";
  decision 34).
- The devices run at the `SPEC/NICOND` word, before the instruction count
  increases (`Machine::instruction_boundary`). Each microcycle adds
  `ucycle_ns` to the device time, and the 1 ms tick is the carry of the
  MSEC counter (decision 36; [`time.md`](time.md)).

### Workload

**[measured]** 2026-11-30: the ITS boot of `ks10-core-uop/tests/its_boot.rs`
(BT, `its` ESC G, a login, `:listf sys;`) on the model of step R2a,
without the cache of the KS10 (decision 29), commit 14153bf, fill 0,
`step_idle`, 1000 instructions for each millisecond. Method: counters
added to `machine.rs` for this run only, at the main memory read and
write, at the start of a read, at the I/O cycles, at `Io::run_events`
and at the doorbell. The run did only the passes of the ITS idle loop at
once, not those of other loops ("Loops at once" of
[`microcode-model.md`](microcode-model.md)), as the model of the first
measurement did. The counts are in
[`data/uop-bus-counts.csv`](data/uop-bus-counts.csv). "Active" excludes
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
- In the boot, one action of the PS (an I/O cycle, a device event or a
  doorbell) comes for each 66 active instructions. At 3.0 to 4.3 million
  instructions in each second, this is about 45 000 to 65 000 stops in
  each second **[estimate]** (basis: the counts above and "Speed" in
  "Microcycle").

### The memory path

From [`mem-path-experiment.md`](mem-path-experiment.md) **[measured]**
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
   deadline, step R2e).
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
     **[measured]** ([`microcode-model.md`](microcode-model.md), "The
     dispatch ROM").
   - Other versions of the microcode run on the same core: the DEC
     microcode for the DEC diagnostics, and later versions of the ITS
     microcode.
   - The high-level console of the PS does the work of MEM2CRAM of the
     8080, so the core does not need the diagnostic writes of 12 bits
     (cmds.m80, MEM2CRAM).
10. **The console registers are in the PL.** They are the inputs of the
    `Csl` structure of the model: RUN, CONTINUE, EXECUTE, TRAP EN, 1 MSEC
    EN, CACHE EN, the console instruction register and I/O DATA CYCLE.
11. **The PL cache has 16 Ki words, lines of 8 words, and 2 ways.** A
    refill is one 8-beat WRAP burst on HP0 that starts at the word of
    the processor, and the processor continues at the first beat.
    Reasons:
    - The microcycles set most of the time of the first core. With the
      miss rates of Part A (A1 of
      [`mem-path-experiment.md`](mem-path-experiment.md)), the misses of
      16 Ki words take about 0.7 % of the time of an instruction, and
      those of 64 Ki words about 0.4 % **[estimate]** (basis: "Speed").
    - The first beat comes after 19 cycles for each burst length, then
      one beat in each cycle **[measured]** (B1 to B3). A WRAP burst
      passes the AFI of an HP port, and its first beat, the word at the
      start, also comes after 19 cycles **[measured]** (M3 of
      [`mem-path-experiment.md`](mem-path-experiment.md)). A longer line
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
      (bit 1), and bit 0 is 0; step R2e removes it.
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
      `[estimate]`, or it is an item of [`unknowns.md`](unknowns.md);
    - no supported microcode (ITS 262; DEC V117, V123 and V130) and no
      applicable diagnostic can see a difference.
    Each such change is a design decision with its date. Reasons:
    - The design goal is the fastest KS10, not a copy of the timing of a
      KS10 ([`architecture.md`](architecture.md), decision 2).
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
      memory error ([`data-path.md`](data-path.md), "The cache").
      Without the cache, each read gets the word in main memory, with
      its memory error.
    - ITS clears the cache after each device write that it reads, and
      the microcode sweeps it when the page map changes
      ([`data-path.md`](data-path.md), "The cache"). Without a memory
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
      apply ([`verification.md`](verification.md), "Diagnostics").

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
      ([`unknowns.md`](unknowns.md), "Effects that no ITS word shows").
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
    [`unknowns.md`](unknowns.md).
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
      (`uop_page_table` of [`state.md`](state.md)), and so does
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
      ([`architecture.md`](architecture.md), decision 2).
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
    remainder** (built in step R2b). [`time.md`](time.md), "Points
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
      while the core is stopped. Until step R2f, `ks10_sys` gives the
      increments of 40 ns from its parameters `UCYCLE_Q`, `UCYCLE_R` and
      `UCYCLE_D`, in device time, and does not write the counters.
    - `ks10_time.sv` has the counters. Its cells are not in the set
      STATE of decision 13: in wall clock they load in each clock, so
      each path from them has one clock.
    Reasons: [`time.md`](time.md). The core needs no divider for MSEC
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
    ([`memory-word.md`](memory-word.md), decisions 4 to 6). The core has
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
  words, 2-way ([`mem-path-experiment.md`](mem-path-experiment.md), A1).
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
| Device events | In `SPEC/NICOND`, after the memory write of the word and after the latch of the bus request lines (`instruction_boundary`) | Before the edge that ends the word. The memory write of the word goes to the bridge first, and the queue empties |
| Doorbell | At the load of APR flag 25 (`cty.doorbell`) | Before the edge that ends the word |

INT 10 from a device event loads at that edge. A new value of `BUS_REQ`
reaches the latch of DPEB E167 at the next edge, because the model
latches the request lines before the devices run. The co-simulation
checks the order.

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
| `ks10_mem.sv` | VMA, VMA flags, cycle type, MEM EN and MEM WAIT, PXCT, AC REF, the page table and its port for the PS, the page fail, PF DISP, NXM at `MEM_WORDS` (decision 33) | DPM4, DPM5, DPM6, DPMA, DPMC |
| `ks10_apr.sv` | APR flags and enables, PI, the 1 ms clock, the console inputs | DPMB, DPEB, DPMC, CSL4 |
| `ks10_bus.sv` | I/O LATCH and its copy for `SKIP/-IO BUSY`, the pending read, the request of an I/O cycle to the PS and the data of a write (decision 34) | CRA2 |
| `ks10_time.sv` | The time base: `TIME`, the MSEC counter, their remainders, the 1 ms tick (decision 36) | DPMC |
| `ks10_seq.sv` | The clock enable of the core, wait clocks, stops, deadline, the counts, the decisions of a word at the step (decision 27): the read, the write, the long form, the page fail, NXM and the I/O read and write; the wait of an I/O write for the PS | |
| `ks10_core.sv` | The core without AXI | |
| `ks10_bridge.sv` | PL cache, write queue, AXI3 master on HP0 | |
| `ks10_regs.sv` | Register block on M_AXI_GP0, from `spec/regmap.toml` (version 5 since step R2d): the run control, the master reset, the ports of the PS, the stop causes, the I/O mailbox, the interrupt | |
| `ks10_gmem.sv` | Step R1c: the guest memory of `MEM_WORDS` words in block RAM (64 Ki words since step R2c). Step R3 replaces it with the memory bridge | |
| `ks10_sig.sv` | Step R1c: the signature of each microcycle and the trace (decision 23) | |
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

`neoks10 run --cpu pl` (step 5 of [`architecture.md`](architecture.md))
keeps the devices, the console and the operator console of `neoks10`.
The processor is the core in the PL. The loop of the machine thread:

1. Set `DEADLINE` to the first device time at which the CTY service or a
   device can do something (`Console::deadline`, `Io::deadline`).
2. Start the clock. Wait for a stop: poll `STATUS`, or wait for the
   interrupt after a time without a stop.
3. Read the stop record: the cause, the device time, and the I/O request.
4. Do the function of the cause (the table below), with the code of
   `ks10-machine`.
5. Invalidate the lines of the PL cache that the PS wrote. Continue at
   step 1.

| Cause | Function of the PS | Effect on the core |
|---|---|---|
| I/O read | `bus::read`: an adapter or its device, the console register, or the memory status register (decision 39) | Reply: the word, and whether it sets I/O LATCH (decision 34) |
| WRU, vector | `bus::read`: the WRU answer of the adapters, or the vector of a device | The same reply |
| I/O write | `bus::write`: an adapter or its device, or the memory status register (decision 39) | Whether a controller takes it |
| ECC event | The memory status register keeps the first error (decision 39) | None |
| Deadline | `Console::run`, `Io::poll`, `Io::run_events` at the device time | `BUS_REQ`, INT 10, memory |
| Doorbell | `Console::doorbell` at the device time | None; the PS sets a new deadline |
| Watch | As for a deadline: the processor wrote word 32 (CTY input) | As for a deadline |
| Request | An input or a command of the operator console | As for a deadline |
| Halt loop | The microcode is in the halt loop with CONTINUE 0 | Operator console prompt |

- The bus request lines of the devices (`Io::requests`) are the register
  `BUS_REQ`. The core latches them at each microcycle, as DPEB E167
  does.
- The CTY service decides its next time from word 32
  (`Console::deadline`). The model runs the service at each instruction.
  The core stops after a processor write to a watched address, so the PS
  sees each change of word 32 at the next instruction boundary.
- The answers to I/O cycles come from one module for the model and for
  the run on the PL: `ks10_machine::bus`. `bus::read` gives the word
  and whether it sets I/O LATCH (the fields of `IO_REPLY`), and
  `bus::write` gives whether a controller takes the write (decision 34).
  A write of `IO_REPLY_HI` restarts the core. `ks10-pl` answers the I/O
  stops in this way since step R2d (`psbus.rs`).

### Registers

The block `ks10` of `spec/regmap.toml` is the only definition of the
interface; [`regmap.md`](regmap.md) shows it. Version 5 (step R2d) is the
block that the logic has: the identification, the run control with
`CTRL.MASTER_RESET` (decision 37), STATUS, the console register, the
counts, `MEM_WORDS`, the I/O mailbox (`IO_REQUEST`, `IO_DATA`,
`IO_REPLY`, `STATUS.IO_WAIT` and the causes of the I/O cycles; decision
34), the state after the last microcycle (`S_*`, with the bus state
`S_BUS`), the signature and the memories, with `PAGE_TABLE` (decision
33) and a `GUEST` memory of 64 Ki words. It keeps the offsets of version
2 of step R1c, without `TICKS_LO` and `TICKS_HI` (decision 38).
`STATUS.SCOPE` bit 1 is the doorbell and bit 0 is 0, and `STATUS` has no
NXM bit: a word at `MEM_WORDS` or above is a nonexistent memory of the
core ("Memory"). In the trace, word 2 bits 29 to 26 hold E603 bits 1 to
4. This list gives the groups of the plan for the later steps; the
second table gives the step that adds each register that version 5 does
not have.

| Group | Registers |
|---|---|
| Identification | `ID`, `VERSION`, `BUILD`, `CAPS` (clock, memory size, trace depth, cache size) |
| Control | `CTRL`: RUN, STOP (at the next instruction boundary), STEP (one microcycle), MASTER RESET (decision 37) |
| Status | `STATUS`: running, stop cause, HALT LOOP, write queue empty, bus error. `IRQ_EN` |
| Console | `CSL`: RUN, CONTINUE, EXECUTE, TRAP EN, 1 MSEC EN, CACHE EN, I/O DATA CYCLE. `CSL_DATA_LO`, `CSL_DATA_HI`. `INT10` |
| Time | `TIME` (device time, 64 bits of nanoseconds, and the remainder), `DEADLINE` (64 bits), the MSEC counter and its remainder, the increments of each event (Q, R, D, A, B, M of decision 36), `TICK_MODE` (device time, wall clock, off). The counts `INSTRUCTIONS`, `MICROCYCLES` |
| Bus | `BUS_REQ` (7 levels). `IO_REQUEST`: address, I/O BYTE, read or write, WRU, vector, PI level. `IO_DATA` (the word of a write). `IO_REPLY`: the word, and the bit that sets I/O LATCH (decision 34) |
| Watch | `CTY_WATCH`: an address with an enable bit, for the CTY service (word 32). It is not a stop of the operator |
| Stops | Breakpoint, watch address, stop count and hit ([`memory-word.md`](memory-word.md), "Watch registers") |
| Memory bridge | `MEM_WORDS` (a word at `MEM_WORDS` or above is a nonexistent memory: NXM ERR and a page fail), `BRIDGE_CTRL` (invalidate all, invalidate a range), counters of hits, misses and wait clocks |
| Memory controller | The ECC event of a stop: the address and the code (decision 39). The ECC counters and the latch of the operator ([`memory-word.md`](memory-word.md), "Errors"). The memory status register of the KS10 is on the PS |
| Record | The last instruction record: the fields of `ks10_record` of `spec/capi.toml` |
| Memories | Control RAM (4 words of 32 bits for each microword), dispatch ROM, RAM file, page table, 2901 registers, trace. Writes only while the core is stopped |

| Step | Registers that version 5 does not have |
|---|---|
| R2 | TICK_MODE, TIME, the MSEC counter, the increments of decision 36, BUS_REQ, INT10, CSL_DATA, DEADLINE, CTY_WATCH |
| R3 | The HP memory, BRIDGE_CTRL, INVALIDATE_FIRST, INVALIDATE_COUNT, CACHE_HITS, CACHE_MISSES, WAIT_CLOCKS, the ECC event (decision 39), the ECC registers |
| R5 | BREAKPOINT, WATCH, STOP_AT, HIT, HIT_PC, the instruction record (REC_*) |

A 64-bit value has two registers. A read of the low register latches the
high register, so the PS reads a value that the core changes in one
piece. A 36-bit word of the state has no latch: the PS reads it while the
core is stopped.

**The stop record.** The registers that the PS reads at a stop are one
block, from `STATUS` (0x040) to `IO_DATA_HI` (0x05C): the cause, the
device time, the instruction count, the I/O request and the data of an
I/O write. In version 5, `STATUS`, `INSTRUCTIONS`, `IO_REQUEST` and
`IO_DATA` have their places in the block, and 0x044 and 0x048 are free
for `TIME` (step R2f). A stop at a deadline needs `STATUS` and `TIME`:
3 reads. A stop for an I/O write needs the 8 registers. With the times of "Stop cost",
the reads of a stop take 0.45 to 1.2 µs **[estimate]**.

**Open item: the state of a checkpoint.** A checkpoint needs a path that
reads and loads each item of the processor state
([`checkpoint.md`](checkpoint.md), "What a core in the PL must have").
The RAM file, the 2901 registers, the console inputs, the program flags
and the page table (`PAGE_TABLE`) have registers in version 5; the
memory controller gets them in step R3.
The copies in the hardware (APR enables and flags, the PI registers, the
current and previous AC block, the microcode address and the stack, SC
and FE) do not. Two ways are possible: registers for each of them, as the
model sets them at a load (`Machine::set_processor_state`), or the
microcode itself, through EXECUTE of the console with `WRAPR`, `WRPI`
and `WRUBR`. Step R5 makes the choice. For the long co-simulation of
step R2e, the testbench copies the state of the model into the Verilator
model of the core through public signals. That path is for tests only
and is not synthesized; an element that it misses gives a difference.

### Memory

Decision 8 gives the form of the guest memory and the rule for the
accesses of the PS. Decision 11 gives the PL cache. Step 5 of "Run loop"
invalidates the lines that the PS wrote. This section adds:

- Guest memory is the first 4 MiB of the reserved region: 512 Ki words
  of 8 bytes, each with its check bits
  ([`memory-word.md`](memory-word.md), "The 64-bit word"). The devices
  of `ks10-machine` reach it through the memory type of
  [`memory-word.md`](memory-word.md), "The PS side", with the store of
  `plio::mmio`.
- The PL cache is write-through. A read that misses waits until the
  write queue has no write to the same line, and until each such write
  has its response. Thus a read does not pass a queued write to the same
  address ([`AGENTS.md`](../AGENTS.md), "Rules for the logic"), and the
  design does not rely on the order that B6 observed.
- `MEM_WORDS` gives the words of main memory. A memory cycle of the core
  to a word at `MEM_WORDS` or above is a nonexistent memory. It sets NXM
  ERR, which presets APR flag 27, and page-fails in the same word. No
  memory request goes out for it (`nxm_d` of `ks10_mem`, loaded at the
  step as `nxm` of `ks10_seq`). The model gives the same result in the
  same microcycle (`Machine::nonexistent_memory`). Neither takes the time
  of the three bus cycles of the KS10 ([`unknowns.md`](unknowns.md)).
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
  PL thus replays on `uop` ([`emulator.md`](emulator.md), "Program
  structure").
- An input from the terminal or the socket goes to the core at a stop.
  The PS stamps it with the device time of the stop.
- `--pace realtime` sets `DEADLINE` to the device time that the wall
  clock allows, and waits at each stop. `--pace fast` sets no such
  limit.
- `--pace normal` uses `TICK_MODE` "wall clock". It cannot be repeated,
  as with the other processors.

### Stop cost

The stops come about every 66 active instructions ("Workload"). The time
of one stop is a few register accesses on M_AXI_GP0 plus the work of the
device.

**[measured]** 2026-11-29, the PYNQ-Z2 with the memprobe design at
100 MHz (build a4249ad), Linux 6.18.65, the PS idle, `memprobe gp0`
(`emu/memprobe/src/gp0.rs`; two runs, the data in
[`data/gp0-latency.csv`](data/gp0-latency.csv)). The clock is the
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

- A stop with 4 reads and 4 writes takes about 1.1 µs of register time.
  At 3.0 to 4.3 million instructions in each second ("Speed" in
  "Microcycle") and one stop for each 66 instructions, there are about
  45 000 to 65 000 stops in each second: about 50 to 72 ms of register
  time in each second, before the work of the devices.
- An interrupt for each stop would take about 1.9 s in each second, so
  the PS must poll while the guest is busy. The interrupt is for a wait
  of more than about 30 µs: the idle loop of the guest, a deadline far
  ahead.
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
- **Model stops and the scope.** If the model stops ("unmodelled"), or
  if a microcycle leaves the scope of the step, the comparison ends
  there. The core gives some value; that is not a result. The run counts
  as NOT RUN, and NOT RUN is not a pass: the testbench ends with exit
  status 1.
- **Formal proofs.** The bridge: a read does not pass a queued write to
  the same line, and each request gets one answer. The register block:
  the AXI protocol. The stack of the CRA.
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
  the model or the end of the scope ends such a run; it is not a failure.
  The result is the number of microcycles compared, with the ends counted
  by kind. Any difference fails. A seed whose run once differed goes into
  `tests/ks10-fuzz-seeds.txt`, which `make cosim` runs again.
- **Directed cases.** `tb_ks10 --directed` runs small control RAMs for
  words that random words reach seldom. Each must be equal for 50
  microcycles, or end the scope of the core with an expected scope bit.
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
  the DEC microcode, runs under SUBSM on the DEC microcodes. Its pass
  criterion is the text "END PASS 1." on the CTY, so it must end at the
  first doorbell as NOT RUN until step R2e.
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
  the cases or of the random runs has an answer. An answered vector
  cycle, and a WRU answer with the bit of an adapter, need a device
  that requests an interrupt (step R2e).
- **The edge of the scope.** A second case file has the case that must
  leave the scope of the core: the doorbell (WRAPR 012000, which sets
  APR flag 25). It runs after the master reset of decision 37, which
  clears the APR flags: the fill a5a5a5a5a5 sets flag 25 at power on.
  Each build must end it with scope bit 1 (`tb_ks10 --expect-scope
  2`). The model must set APR flag 25 in the same
  microcycle. A run of that case without the option must fail.
- **On the board.** `neoks10 run --cpu pl` records a run; the replay on
  `uop` must give the same CTY output and the same instruction count.

## Step R1c

Step R1c puts the core of step R1 on the PYNQ-Z2 and checks it there
against the model (decisions 20 to 27). This section gives the design of
the system, the program `ks10-pl` and the procedure on the board. The
checks on the host come before the run on the board. The results are in
[`pl-core-results.md`](pl-core-results.md), "Step R1c".

**The design.** `ks10_top` has the PS7 cell and `ks10_sys`:

- `ks10_regs`: the register block on M_AXI_GP0, block `ks10` of
  `spec/regmap.toml`, version 2 (version 5 since step R2d). It takes one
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
VECTOR), a scope bit (CAUSE SCOPE), the halt rule (HALT), RUN_LIMIT
(LIMIT), and HALT_NOW or CTRL.STOP at a SPEC/NICOND word or in the halt
loop (OPERATOR). Without a condition, the next microcycle starts in that
clock. An I/O write stops the run in the last clock of its microcycle
(CAUSE IO_WRITE). The answer of the PS (`IO_REPLY_HI`) continues the
run: after a read, the clock after the answer checks the other stop
conditions of the microcycle, and the next microcycle waits for
`settled`. So a microcycle of a run takes CYCLE_CLOCKS + 1 clocks plus the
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
that ends a wait clears the requests.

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
  ones in word 0 and the run to HALT LOOP. `--no-programs` leaves the
  programs out. A session also compares the 512 entries of the page
  table. The PS answers each I/O stop of the core with its own devices
  and memory status register (`ks10_machine::bus`, `psbus.rs`), as
  `neoks10` will. In pass `step` each request and each answer must be
  those of the record of the model; in pass `fast` the list of the I/O
  cycles of a run must be that of the model. With `--scope-case
  DOORBELL`, the doorbell case runs last, after a master reset, and must
  end with scope bit 1.
  The model must set APR flag 25 in the same microcycle, as in `tb_ks10
  --expect-scope`. In pass `fast`, the entry of the trace of the
  microcycle before the stop must also be equal.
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
| `ks10-pl cases --build B --quick --scope-case DOORBELL` | `sys-c3_f0000000000-doorbell.txt` |

`info` has no expected text: its exit status checks `BUILD`, and it must
show FRESH 1. The bitstream
`build/fpga/ks10-c3-fa5a5a5a5a5/ks10-c3-fa5a5a5a5a5.bit` then runs the
same sessions against the files `sys-c3_fa5a5a5a5a5-*.txt`.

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
  ([`discrepancies.md`](discrepancies.md), "XPCW").
- Whether the PL answers WRU cycles without a stop. Step R2e counts the
  interrupts first.
- The I/O stops of step R2d are inside the microcycle of the I/O cycle
  ("Stops inside a microcycle"). A protocol with all stops between
  microcycles moves effects in the model; it is not checked.
- The stop for an ECC event of decision 39 comes with the memory bridge
  of step R3. Until then, the memory status register of the PS sees no
  ECC event of the core, and a write of the guest that forces check
  bits has no effect in the core. `tb_ks10` ends a random run in which
  the model sets BAD DATA ERR as a memory error.
- The device time of an I/O stop in `ks10-pl` is the count of
  microcycles before the I/O microcycle times 40 ns (`psbus.rs`,
  `session.rs`). The core has no `TIME` register before step R2f; then
  the PS takes the device time from `TIME`.
- Decision 10 and the tables of "Registers" put the console registers in
  the PL, with `CSL_DATA_LO` and `CSL_DATA_HI` in the plan of step R2.
  The core of step R2d stops for an I/O read of the console register as
  for any I/O read. `ks10-pl` answers it from the PS (`psbus.rs`):
  `bus::read` gives the word of its own `ConsoleRegister`, and I/O DATA
  CYCLE is a copy of the bit that the PS writes to `CSL`. Step R2e
  decides whether `CSL_DATA` comes into the PL or the answer stays on
  the PS.
- After a write of `IO_REPLY_HI`, `ks10-pl` reads `STATUS` at once. The
  value is the new one because a register read of the PS takes more
  clocks than the restart of the core. No rule of `spec/regmap.toml`
  states this order yet.
- The devices of `ks10-pl` answer the I/O cycles, but they do not run
  their events and do not write the guest memory. A device event of the
  model ends a session as NOT RUN until step R2e builds the deadline
  and the device events.
- Whether a device read with corrected data sets APR flag 29
  ([`unknowns.md`](unknowns.md)). Step R5 decides it with the path of a
  checkpoint.
- The speed of Verilator for the ITS boot (3203 million microcycles to
  the listing of `SYS;` at 40 ns since step R2b).
  `make cosim` stays at about 4 minutes; `make cosim-long` (step R2e)
  runs the diagnostics and the ITS boot to IN OPERATION. The testbench
  runs 173 000 microcycles in each second, and 600 000 with a fast
  comparison, -O3 and 1 clock for each microcycle **[measured]**
  2026-11-30 (the core of step R1).
- The memory that DSKBA, DSKDA, DSKEA and DSMMB need, for the guest
  memory of 64 Ki words in block RAM of step R2c. The ITS boot on the
  board waits for step R3: 512 Ki words do not fit in block RAM.
- The paging cases on the DEC microcode V117 with `--load-cram` of the
  Plan row R2c. The paging program of `tb_ks10` and `ks10-pl` uses ITS
  paging (LDBR and the page map of ITS). DSKAA to DSKAG run on V117 in
  co-simulation, but they write no page table entry. DSKEC, the paging
  diagnostic, runs under SUBSM. SUBSM writes its first character to the
  CTY after 4680 microcycles (4679 on V130), before the first test of
  DSKEC. Up to there, the page writes are two sweeps and there is no
  page fail
  ([`pl-core-results.md`](pl-core-results.md), "Step R2c"). DSKEC can
  pass in co-simulation when the core has the doorbell and the
  testbench has the CTY of the 8080 (step R2e).
- The path of the state of a checkpoint to the copies in the hardware
  ("Registers", the open item there). A run from a checkpoint of the
  model repeats the saving run only with the page table and the copy of
  the 1 ms flag of the checkpoint
  ([`checkpoint.md`](checkpoint.md), decision 4). The page table has the
  port `PAGE_TABLE`; the register map has no port for that copy yet.
- The registers of the time base in step R2f: `TICK_MODE`, Q, R, D, A,
  B, M and the write of the four counters. The ports exist on the core.
  `ks10_sys` drives them from registers with `DONT_TOUCH` that its reset
  loads, and does not write the counters. Step R2f connects them to the
  register block and removes `DONT_TOUCH`. The PS changes the
  increments only with `TICK_MODE` off, or in device time while the
  core is stopped: in wall clock, a new increment takes effect in the
  next clock. The core keeps the two remainders in the units of the old
  increment. The model scales them to the new denominators
  (`TimeBase::set_increment`). So after a change of Q, R or D, the PS
  also writes the four counters, with the remainders scaled as the model
  scales them. If both remainders are 0, the write is not necessary.
- The command `TICK` of the PS (`CTRL`) sets E1 at once, as
  `Machine::millisecond` of the model. It is not part of the time base.
  The sessions of `ks10-pl` use it before each case. Step R2f keeps it,
  or replaces it with a write of the MSEC counter just before its
  carry, as `tb_ks10` does. A replacement changes the sequence of the
  sessions and the description in `spec/regmap.toml` together.
- `ks10-pl` cannot read `TIME` or the MSEC counter of the system before
  step R2f. Only the selftest of `tb_ks10_sys` checks the increments of
  the system: it compares DBM input 2 after two runs of 60 000
  microcycles with the arithmetic of 40 ns.
- The depth of the write queue of the memory bridge. No measurement gives
  it yet: Part C of [`mem-path-experiment.md`](mem-path-experiment.md)
  is to give it, and Part C has not run. Step R3 builds the bridge and
  needs it.
