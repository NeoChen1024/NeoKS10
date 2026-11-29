# The first core in the PL

This document is the design of the first processor core in the PL and of
its interface to `neoks10`. The core runs the assembled ITS microcode on
a data path with the structure of the KS10 data path (decision 12). Its
reference is the microcode-level model
`emu/ks10-core-uop` ([`microcode-model.md`](microcode-model.md)): the two
are compared at each microcycle, exactly.

State (2026-11-29): steps R1, R1b and the host part of R1c are done. The
core in `rtl/ks10/` has the data path and the microsequencer, without
paging and I/O. The PS can load its control RAM. It agrees with the model
at each microcycle in the single-instruction programs, also after a load
of the control RAM, and with random microwords ("Step R1", "Step R1b").
The system of step R1c puts the core behind the register block of the PS,
with a guest memory in block RAM; its Verilator model passes the check
program `ks10-pl`, and so does the bitstream on the board ("Step R1c").
The sections "Decisions" and "Interface to
`neoks10`" give the plan of the other steps. The section "Plan" gives
their order.

## Goal and limits

- The core runs the microcode of `spec/micro.py` (`KSHACK; MCR 262`) and
  boots ITS on the PYNQ-Z2, with the devices of `emu/ks10-machine` on the
  PS.
- At each microcycle, the state of the core is the state of the model
  after the same microcycle. The number of clocks of a microcycle is free.
- The part is the `xc7z020clg400-1` of the board (`3rdparty/PYNQ-Z2`,
  `docs/fpga.md`).
- The core is multi-cycle. It has no pipeline
  ([`AGENTS.md`](../AGENTS.md), "Rules for the logic").
- The DEC 8080 program does not run in the PL. The console is the
  high-level console of `neoks10` ([`console-interface.md`](console-interface.md)).

## Inputs to the design

### The model

The model gives the data path, the order of the effects in a microcycle,
and the bus timing in microcycles. The RTL copies the behaviour, not the
code. Facts from [`microcode-model.md`](microcode-model.md) that set the
structure of the RTL:

- The control RAM has 4000 (octal) words of 96 bits, and the dispatch ROM
  has 512 words of 36 bits **[manual]** (EK-OKS10-TM-002 5.4.3, 5.4.4.1).
- The RAM file has 1024 words of 36 bits **[manual]** (5.5.3). It holds
  the AC blocks, the workspace and the cache data at 1000 to 1777.
- The page table has 512 entries by VMA 18–26, and the cache directory
  has 512 entries by VMA 27–35 **[manual]** (MP00540 DPM6 rev C, DPM7
  rev B).
- The arithmetic unit is ten Am2901 slices with 16 registers and Q. The
  model computes it for the whole 40-bit word (`alu.rs`). Before that
  change, 20 million random cases gave no difference from the slices
  **[measured]** ([`microcode-model.md`](microcode-model.md), "Arithmetic
  unit").
- A memory function takes two microinstructions: one starts the cycle,
  one completes it **[manual]** (5.6). If the data is not there, the
  processor clock waits **[manual]** (5.6.1).
- The model counts the I/O bus timing in microcycles: I/O BUSY, the data
  cycle and I/O LATCH ([`microcode-model.md`](microcode-model.md), "I/O
  cycles"). Some of these times are estimates.
- The devices run at the `SPEC/NICOND` word, before the instruction count
  increases (`Machine::instruction_boundary`). The device time is the
  instruction count plus the time with the clock stopped.

### Workload

**[measured]** 2026-11-29: the ITS boot of `ks10-core-uop/tests/its_boot.rs`
(BT, `its` ESC G, a login, `:listf sys;`), commit 612bfaf, fill 0,
`step_idle`, 1000 instructions for each millisecond. Method: counters
added to `machine.rs` for this run only, at the main memory read and
write, at the I/O cycles, at `Io::run_events` and at the doorbell. The
counts are in [`data/uop-bus-counts.csv`](data/uop-bus-counts.csv).
"Active" excludes the passes of the idle loop that `step_idle` did at
once.

| Quantity | To `IN OPERATION` | To the listing of `SYS;` |
|---|---|---|
| Active instructions | 9 778 667 | 19 319 613 |
| Microcycles for each active instruction | 9.05 | 10.08 |
| Ticks for each active microcycle | 2.26 | 2.27 |
| Main memory reads for each active instruction | 0.80 | 0.67 |
| Main memory writes for each active instruction | 0.21 | 0.19 |
| Reads that the cache of the RAM file answered, share of all reads | 44 % | 52 % |
| Reads completed in the microcycle after the start | 84 % | 83 % |
| I/O, WRU and vector cycles | 32 856 | 68 620 |
| Runs of device events | 114 308 | 332 252 |
| Doorbells | 175 | 1 061 |

Results for the design:

- Most reads give no time to hide the memory latency. The word after the
  start takes the data. So each main memory read stops the core for the
  latency of the memory bridge.
- In the boot, one action of the PS (an I/O cycle, a device event or a
  doorbell) comes for each 66 active instructions. If the core runs
  3 million instructions in each second, this is about 45 000 stops in each
  second **[estimate]** (basis: the counts above and the speed estimate
  below).
- **[estimate]** A KS10 with a 150 ns tick (EK-OKS10-TM-002 5.2.1) and no
  memory waits takes 2.26 × 150 ns = 339 ns for each microcycle, and
  3.1 µs for each instruction of the boot: about 0.33 million
  instructions in each second. Basis: the ticks of the model. The
  instruction times of the KS10 are still open ([`unknowns.md`](unknowns.md)).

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
   of clocks. The `T` field does not set the length. The core counts the
   ticks (2 + `T`) as the model does.
3. **Exact at the microcycle.** The core and the model agree at the end
   of each microcycle. A wait for memory adds clocks and no microcycle,
   as on the KS10. The I/O bus timing is in microcycles in both.
4. **The arithmetic unit is one 40-bit unit,** as in the model and in
   KS10FPGA. No 2901 slices.
5. **No combinational loop through DP: the D input never takes F.** The
   model computes the DBus once in a word, with DP before the clock
   (`Alu::early`). It uses that DBus for the D input, the RAM file write,
   IR and XR. The same DBM word gives the RAM file address of `RAMADR` 7
   and the input of `SPEC/FLAGS` (`Machine::step_word`). The core does the
   same (revised for step R1b, 2026-11-29):
   - A second copy of the function of the 2901 unit gives Y with D = 0
     (`ks10_alu.sv`, `y0`). If the model defines DP before the clock, it
     is this Y: no source uses D, `DEST/A` selects the A register, or F
     is the same for each D (OR with all ones, AND with 0).
   - The DBus, DBM and the copy of SCAD for DBM take Y with D = 0
     (`ks10_dbus.sv`, `ks10_scad.sv`). The copy of SCAD for the loads of
     SC and FE, the dispatch on SCAD 00 and EXP TEST takes DP of the word.
   - If the model does not define DP before the clock, it stops when the
     DBus needs DP, with two exceptions. DBM inputs 1 and 2 take the bits
     of DP that are the same for D = 0 and for D of all ones: these are
     bits of Y with D = 0 (`Machine::dp_bit`, `Machine::dbm_exp`). The
     byte insertion of DBM input 3 takes 0 outside the byte (the byte
     loop of `Machine::dbm`); a signal of the unit selects this case
     (`early_ok`).
   - Reason: the core gives the results of the model for each microword
     (decision 12), not only for the words of the ITS microcode. The
     cost is a second 40-bit function without the shift mixers. Its sum
     and the sum of the D input were in series on the paths of the D
     input and of the `RAMADR` 7 address; the long form of decision 26
     removes this series.
6. **The devices stay on the PS.** An I/O cycle stops the core. The PS
   computes the answer with the code of `ks10-machine`, and the core
   continues. The bus timing (I/O BUSY, data cycle, I/O LATCH) runs in
   the PL. The answer gives its times in microcycles. Thus the timing
   values stay in one place, the Rust code.
7. **The device time is in the PL.** The core counts the device time and
   runs the 1 ms clock from it, as `Machine::run_devices` does. It stops
   at a device time that the PS gives (the deadline). In daily use, a
   timer of the PL gives the 1 ms ticks from the wall clock.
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
      16 Ki words take about 0.8 % of the time of an instruction, and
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
    - Lines of 16 words gave 0.75 % misses against 1.15 % for 8 words
      (A1), about 0.3 % of the time of an instruction **[estimate]**. A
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
    - 2 clocks give about 4.6 million instructions in each second, 3
      clocks about 3.2 million ("Speed").
14. **The power-on state is the initial value of each register.** The
    core has no reset input. The parameter `FILL` gives the state that no
    reset defines, as the fill of the model (`Machine::new`). Reasons: the
    configuration of the FPGA sets the initial values, and a reset cannot
    clear the RAM file in distributed RAM in one clock. The master reset
    of the PS runs the microcode, as in the model (step R2).
15. **A read of main memory loads MB before the microcycle continues.**
    The word that completes a read sends its request at the start of the
    microcycle. MB takes the answer, and then the microcycle takes its
    `CYCLE_CLOCKS` clocks. Reasons: in the model, DBM input 6 of that word
    gives the new word (`Machine::step_word` loads MB before the DBus), so
    no bypass is necessary, and the paths from MB keep the multicycle
    constraint. A write goes out in the last clock with DP of the word.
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
    memory of 16 Ki words in block RAM; version 2 of the register map
    describes it. Reason: otherwise steps R4 and R5 meet the silicon for
    the first time with paging, I/O and the memory bridge in the design.
21. **The board runs the cases in sequence from one power on.** The core
    has no reset (decision 14 stays): a master reset runs the microcode
    (step R2), and a test reset would add a path into the CRA. The
    comparison needs the same state on both sides, not a known state.
    - The model on the PS starts at the same power on, with `wall_clock`
      set, so it runs no 1 ms clock from the device time.
    - The model gets each console action at the same microcycle boundary
      as the core.
    - A difference or a NOT RUN ends the session; the next session needs a
      new load of the bitstream.
    - `ks10-pl dry-run` runs the whole session on the model: no case
      leaves the scope of R1 in the sequence ("Step R1c").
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
      shows it, and a microcycle outside the scope of R1 stops a run with
      CAUSE SCOPE.
    - The halt rule of a run is "HALT LOOP goes from 0 to 1 in the
      microcycle". The register block and the program use the same rule.
25. **The board build of step R1c uses 3 clocks for each microcycle**
    (revised 2026-11-30). With the long form of decision 26, the routed
    system meets timing with 3 clocks for both fills, and misses 2 clocks
    by 2.02 to 2.31 ns ("Step R1c", "Timing"). The longest path of the
    core now has two sums in series: the RAM file gives the D input of the
    2901 function, and SCAD of its DP gives the dispatch of the next
    address.
    Reason: the board check needs a bitstream that meets timing, and the
    state at the end of a microcycle does not depend on the number of
    clocks (decision 13). Before the long form, the same design missed 3
    clocks by 2.65 ns on a path of three sums (the copy of the 2901
    function with D = 0, the RAM file through the `RAMADR` 7 address, the
    D input and SCAD). Step R4 restructures the path of two sums for 2
    clocks (decision 12 permits it).
26. **A word that needs DP before the clock in the D input or in the RAM
    file read takes the long form** (2026-11-30). A register (`dp_q` of
    `ks10_core`) takes Y with D = 0, the byte insertion bits of decision
    5 and SCAD of it. The D input of the 2901 function and the read
    address of `RAMADR` 7 take them from this register. All other users
    (the RAM file write, its write address, IR, XR, SPEC/FLAGS) take them
    from the unit in the same microcycle. A word of the long form takes
    2 × CYCLE_CLOCKS clocks, and the register loads after the first
    CYCLE_CLOCKS (`early_load` of `ks10_seq`). The rule takes the fields
    of the word only:
    - the D input takes DP or a DBM input of DP (`DBUS` 1, or `DBUS` 3
      with `DBM` 0 to 4), and a source of the 2901 function uses D; or
    - `RAMADR` 7 takes a DBM input of DP, the DBus can take the RAM file
      (`DBUS` 2, or 3 with FORCE RAMFILE), and the DBus goes to the D
      input, a RAM file write (FMWRITE, MEM, SPEC/MEM WAIT, SPEC/MEM CLR),
      IR or XR.
    Reasons:
    - No path has the sum with D = 0 and the sum with D in series. Each
      path from the register to the state, and from the state to the
      register, has CYCLE_CLOCKS clocks, so the multicycle constraint of
      decision 13 stays one rule.
    - The state at the end of each microcycle, the ticks and the count of
      microcycles do not change (decision 12). The co-simulation checks
      the clocks of each microcycle and the clock of the load against
      the rule.
    - Few words need it. The rule selects 92 words in each of these
      control RAMs **[measured]** 2026-11-30 (`tb_ks10 --long-words`):
      the ITS microcode (1980 words that are not 0), the DEC microcode
      V117 of the diagnostic tape (2010), V123 of the microcode tape
      (2023) and V130 of its listing in KS10FPGA (2024). In the
      single-instruction cases of the co-simulation, 1049 of 322 899
      microcycles have the long form (0.32 %) **[measured]**.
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

## Microcycle

A microcycle is one or more clocks of 100 MHz. The core state loads at
the last clock of the microcycle: the clock enable of the core is 1 only
in that clock. A wait for memory, for an I/O data cycle or for the PS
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
- The page table and the cache directory are block RAMs. Their address is
  the value that loads into VMA, at the same edge. A write in the same
  edge needs a bypass, because the model writes the table with the VMA
  before the load.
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
latency of B4, and a microcycle of 20 ns or 30 ns.

- With the boot workload, 9.05 microcycles take 181 ns at 20 ns, and
  272 ns at 30 ns, without memory waits.
- A memory read that the bridge cache answers adds about 2 clocks. A miss
  adds the read latency, 22 clocks at the median. With a miss rate m,
  each instruction waits 0.8 × (2 + 22 m) clocks.
- With m = 10 %, this gives about 4.7 million instructions in each
  second at 20 ns, and 3.3 million at 30 ns. Without a PL cache, it
  gives 2.7 and 2.2 million. The stops for the PS come in addition.
- Part A of the memory path experiment gives m **[measured]** for the
  boot to the listing of `SYS;`: 1.2 % for 16 Ki words, lines of 8
  words, 2-way ([`mem-path-experiment.md`](mem-path-experiment.md), A1).
  With 10.08 microcycles and 0.67 reads for each instruction of that
  workload, this gives about 4.6 million instructions in each second at
  20 ns and 3.2 million at 30 ns; without a PL cache, 2.9 and 2.2
  million **[estimate]**. The microcycles, not the misses, set most of
  the time.

**Stops inside a microcycle.** Some functions of the PS take place in
the middle of a microcycle of the model. The core keeps the clock enable
at 0 at the same point. The signals of the microcycle stay stable, the
PS does its function, and then the microcycle continues:

| Function | Point in the model | Point in the core |
|---|---|---|
| I/O read, WRU, vector: the command | After the clock of the word that starts the cycle (`io_command`) | After the edge that ends the word |
| I/O write | In the word that completes the cycle, before the bus timing (`write_cycle`) | Before the edge that ends the word |
| Device events | In `SPEC/NICOND`, after the memory write of the word and after the latch of the bus request lines (`instruction_boundary`) | Before the edge that ends the word. The memory write of the word goes to the bridge first, and the queue empties |
| Doorbell | At the load of APR flag 25 (`cty.doorbell`) | Before the edge that ends the word |

INT 10 from a device event loads at that edge. A new value of `BUS_REQ`
reaches the latch of DPEB E167 at the next edge, because the model
latches the request lines before the devices run. The co-simulation
checks the order.

## Parts of the core

The files are in `rtl/ks10/`, as `rtl/memprobe/` is for its design. Step
R1 has the files from `ks10_core_pkg.sv` to `ks10_core.sv`, except
`ks10_pag.sv` and `ks10_bus.sv`. In R1, `ks10_mem.sv` also has INT OR ERR
and the page fail, and `ks10_cra.sv` has the dispatch ROM inputs of DPEA.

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
| `ks10_mem.sv` | VMA, VMA flags, cycle type, MEM EN and MEM WAIT, PXCT, AC REF | DPM4, DPM5, DPMA |
| `ks10_pag.sv` | Page table, cache directory, page fail, cache hit, NXM | DPM6, DPM7, DPMC |
| `ks10_apr.sv` | APR flags and enables, PI, the 1 ms clock, the console inputs | DPMB, DPEB, DPMC, CSL4 |
| `ks10_bus.sv` | I/O bus timing, I/O LATCH, the mailbox to the PS | CRA2 |
| `ks10_seq.sv` | The clock enable of the core, wait clocks, stops, device time, deadline, the counts | |
| `ks10_core.sv` | The core without AXI | |
| `ks10_bridge.sv` | PL cache, write queue, AXI3 master on HP0 | |
| `ks10_regs.sv` | Register block on M_AXI_GP0, from `spec/regmap.toml` (version 2 in step R1c): the run control, the ports of the PS, the stop causes, the interrupt | |
| `ks10_gmem.sv` | Step R1c: the guest memory of 16 Ki words in block RAM. Step R3 replaces it with the memory bridge | |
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
| Page table | 512 × 15 bits | 1 RAMB18 | Read address at the VMA load |
| Cache directory | 512 × 11 bits | 1 RAMB18 | The same |
| 2901 registers | 16 × 40 bits | Distributed RAM (RAM32M), 3 read ports | A, B and a port for the PS |
| Stack | 16 × 12 bits | Flip-flops | |
| PL cache | 16 Ki words, lines of 8 words, 2 ways (decision 11) | Block RAM, 16 RAMB36 for 16 Ki × 36 bits; tags of 2 Ki lines | |
| Trace | 1 Ki microcycles × 128 bits | Block RAM, 4 RAMB36 | The last microcycles, for a fault on the board (decision 23) |
| Guest memory of step R1c | 16 Ki words × 36 bits | Block RAM, 16 RAMB36 | Only in step R1c; step R3 has the memory bridge |

The part has 140 RAMB36 **[manual]** (630 KB of block RAM, `docs/fpga.md`
of the board repository; 630 KB / 4.5 KB). The table uses fewer than 30
of them **[estimate]** (basis: the sizes above). 1024 × 36 bits of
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
| I/O read | `Io::read_cycle`, the console register, or the memory status register | Reply: a word or no answer; the I/O BUSY time, the time to the data cycle, I/O DATA CYCLE |
| WRU, vector | `Io::wru`, `Io::vector` | The same reply |
| I/O write | `Io::write_cycle` | The I/O BUSY time |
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
  the run on the PL: `ks10_machine::bus`. `bus::read` gives the word, the
  I/O BUSY time, the time to the data cycle and I/O DATA CYCLE (the
  fields of `IO_REPLY`). `bus::write` gives the I/O BUSY time of a
  write.

### Registers

The block `ks10` of `spec/regmap.toml` is the only definition of the
interface; [`regmap.md`](regmap.md) shows it. Version 2 (step R1c) is the
block that the logic has: the identification, the run control, STATUS,
the console register, the counts, the state after the last microcycle
(`S_*`), the signature and the memories. It keeps the offsets of version
1. This list gives the groups of the plan for the later steps; the
second table gives the step that adds each register that version 2 does
not have.

| Group | Registers |
|---|---|
| Identification | `ID`, `VERSION`, `BUILD`, `CAPS` (clock, memory size, trace depth, cache size) |
| Control | `CTRL`: RUN, STOP (at the next instruction boundary), STEP (one microcycle), CRAM RESET, DP RESET. `DIAG_ADDRESS`: the CRA diagnostic address |
| Status | `STATUS`: running, stop cause, HALT LOOP, write queue empty, bus error. `IRQ_EN` |
| Console | `CSL`: RUN, CONTINUE, EXECUTE, TRAP EN, 1 MSEC EN, CACHE EN, I/O DATA CYCLE. `CSL_DATA_LO`, `CSL_DATA_HI`. `INT10` |
| Time | `TIME` (device time, 64 bits), `DEADLINE` (64 bits), `PER_MS`, `LAST_TICK` (64 bits), `TICK_MODE` (device time, wall clock, off). The counts `INSTRUCTIONS`, `MICROCYCLES`, `TICKS` |
| Bus | `BUS_REQ` (7 levels). `IO_REQUEST`: address, I/O BYTE, read or write, WRU, vector, PI level. `IO_DATA` (the word of a write). `IO_REPLY`: the word, a controller answers, I/O BUSY microcycles, microcycles to the data cycle, I/O DATA CYCLE |
| Watch | `CTY_WATCH`: an address with an enable bit, for the CTY service (word 32). It is not a stop of the operator |
| Stops | Breakpoint, watch address, stop count and hit ([`memory-word.md`](memory-word.md), "Watch registers") |
| Memory bridge | `MEM_WORDS` (larger addresses are nonexistent memory), `BRIDGE_CTRL` (invalidate all, invalidate a range), counters of hits, misses and wait clocks |
| Memory controller | The memory status register of the KS10, with the force check bits. The ECC counters and the latch of the operator ([`memory-word.md`](memory-word.md), "Errors") |
| Record | The last instruction record: the fields of `ks10_record` of `spec/capi.toml` |
| Memories | Control RAM (4 words of 32 bits for each microword), dispatch ROM, RAM file, page table, cache directory, 2901 registers, trace. Writes only while the core is stopped |

| Step | Registers that version 2 does not have |
|---|---|
| R2 | CTRL.CRAM_RESET, CTRL.DP_RESET, DIAG_ADDRESS, TICK_MODE, TIME, IO_REQUEST, IO_DATA, IO_REPLY, BUS_REQ, INT10, CSL_DATA, DEADLINE, PER_MS, LAST_TICK, PAGE_TABLE, CACHE_DIR, MEMSTAT |
| R3 | The HP memory, BRIDGE_CTRL, INVALIDATE_FIRST, INVALIDATE_COUNT, CACHE_HITS, CACHE_MISSES, WAIT_CLOCKS, the ECC registers |
| R5 | CTY_WATCH, BREAKPOINT, WATCH, STOP_AT, HIT, HIT_PC, the instruction record (REC_*) |

A 64-bit value has two registers. A read of the low register latches the
high register, so the PS reads a value that the core changes in one
piece. A 36-bit word of the state has no latch: the PS reads it while the
core is stopped.

**The stop record.** The registers that the PS reads at a stop are one
block, from `STATUS` (0x040) to `IO_DATA_HI` (0x05C): the cause, the
device time, the instruction count, the I/O request and the data of an
I/O write. A stop at a deadline needs `STATUS` and `TIME`: 3 reads. A stop
for an I/O write needs the 8 registers. With the times of "Stop cost",
the reads of a stop take 0.45 to 1.2 µs **[estimate]**.

**Open item: the state of a checkpoint.** A checkpoint needs a path that
reads and loads each item of the processor state
([`checkpoint.md`](checkpoint.md), "What a core in the PL must have").
The RAM file, the 2901 registers, the console inputs and the program
flags have registers in version 2; the page table, the cache directory
and the memory controller get them in steps R2 and R3.
The copies in the hardware (APR enables and flags, the PI registers, the
current and previous AC block, the microcode address and the stack, SC
and FE) do not. Two ways are possible: registers for each of them, as the
model sets them at a load (`Machine::set_processor_state`), or the
microcode itself, through EXECUTE of the console with `WRAPR`, `WRPI`
and `WRUBR`. The choice comes with step R2.

### Memory

- Guest memory is the first 4 MiB of the reserved region: 512 Ki words
  of 8 bytes, each with its check bits
  ([`memory-word.md`](memory-word.md), "The 64-bit word"). The devices
  of `ks10-machine` reach it through the memory type of
  [`memory-word.md`](memory-word.md), "The PS side", with the store of
  `plio::mmio`.
- The PS uses the slice only while the core is stopped and `STATUS`
  shows an empty write queue. After its writes, it invalidates the PL
  cache for the written words.
- The cache of the KS10 (RAM file 1000 to 1777 and the cache directory)
  does not see writes of the PS. This is the behaviour of the model.
- The PL cache is write-through. A read that misses waits until the
  write queue has no write to the same line, and until each such write
  has its response. Thus a read does not pass a queued write to the same
  address ([`AGENTS.md`](../AGENTS.md), "Rules for the logic"), and the
  design does not rely on the order that B6 observed.
- The PL cache has 16 Ki words, lines of 8 words and 2 ways
  (decision 11). A refill is an 8-beat WRAP burst from the word of the
  processor. A write of the PS invalidates the line of the word.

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
  At 4.6 million instructions in each second ("Microcycle") and one stop
  for each 66 instructions, there are about 70 000 stops in each second:
  about 75 ms of register time in each second, before the work of the
  devices.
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
  microcycles before a stop (`random_word` in the testbench). A stop of
  the model or the end of the scope ends such a run; it is not a failure.
  The result is the number of microcycles compared, with the ends counted
  by kind. Any difference fails. A seed whose run once differed goes into
  `tests/ks10-fuzz-seeds.txt`, which `make cosim` runs again.
- **Directed cases.** `tb_ks10 --directed` runs small control RAMs for
  words that random words reach seldom. Each must be equal for 50
  microcycles, or end the scope of R1 with an expected scope bit.
- **The 1 ms clock.** The core has no device time before step R2
  (decision 7). If the model runs the 1 ms clock from the device time
  (after 1000 instructions), the scope of R1 ends.
- **The edge of the scope.** A second case file has cases that must
  leave the scope of R1: an I/O read (IORDI), and a halt status block at
  the nonexistent address 2000000 (WRHSB). Each build must end the first
  with scope bit 1 and the second with scope bit 2
  (`tb_ks10 --expect-scope`). The model must have the same event in the
  same microcycle: an I/O cycle for bit 1, and NXM ERR going to 1 for
  bit 2. A run of IORDI without that option must fail. If the core asks
  for a nonexistent address without scope bit 2, the run differs.
- **On the board.** `neoks10 run --cpu pl` records a run; the replay on
  `uop` must give the same CTY output and the same instruction count.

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
`CYCLE_CLOCKS` 3 and the fill 0):

| Module | Killed | Surviving mutants |
|---|---|---|
| `ks10_core_pkg` | 0 of 2 | Bit 35 of BYTES, which no user reads; PI level 1, no PI in the cases |
| `ks10_alu` | 18 of 20 | The power-on value of E603 FL 02 and FUNC 01: the first word loads E603 before a word reads it |
| `ks10_drom` | 0 of 0 | The module has no operator to mutate |
| `ks10_cra` | 17 of 20 | TXXX and DP CRY1 with both inputs 1; the skip of an unused select value |
| `ks10_scad` | 5 of 8 | SCAD function A*2 and SCADA PTR44, which the cases do not reach |
| `ks10_dbus` | 12 of 12 | |
| `ks10_ramfile` | 2 of 2 | |
| `ks10_flags` | 18 of 20 | PCU in user mode: the cases run in executive mode |
| `ks10_mem` | 17 of 20 | FORCE USER, PXCT, NXM ERR apart from BAD DATA ERR |
| `ks10_apr` | 13 of 20 | The power-on values of the MSEC COUNT state, which the tick before each case sets; SPEC/APR FLAGS with NXM ERR, TRAP EN, PI NEW |
| `ks10_seq` | 16 of 20 | Power-on and start values of the clock count, and the write strobe of a read: no change of the state |
| `ks10_core` | 13 of 20 | The checks of `o_scope`, which no run sets, and the hold of INTERRUPT REQ in a MULTI SHIFT word: no PI in the cases |

The cases do not use these parts of the core: the page fail, the PAGE
FAIL dispatch, CRAM RESET and the diagnostic address, the program
interrupts, the user mode, PXCT ON, DBM inputs 0 and 1, and the
special functions APR FLAGS, PXCT EN (16) and CLR 1 MSEC
**[measured]** (`tb_ks10 --coverage`, the same runs). The diagnostics and
the ITS boot of step R2 use them.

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
against the model (decisions 20 to 25). The run on the board comes after
the checks on the host of this section.

**The design.** `ks10_top` has the PS7 cell and `ks10_sys`:

- `ks10_regs`: the register block on M_AXI_GP0, block `ks10` of
  `spec/regmap.toml`, version 2. It takes one request at a time and
  answers each one. It has the run control (CTRL.RUN, STEP, STOP,
  HALT_NOW, TICK, RUN_LIMIT), the stop causes, the ports of the state, the
  reads of the state after the last microcycle (`S_*`), and the interrupt.
  The PL reset clears the run control, and it does not end a request
  (2026-11-30). While the reset is 1, the block takes no read address,
  write address or write beat; a request in progress gets its answer.
  Reason: the master of M_AXI_GP0 does not reset with the PL, and a
  request without an answer stops the PS.
- `ks10_core`: the core of step R1, with the read ports of decision 22.
- `ks10_gmem`: 16 Ki words of guest memory in block RAM, with the fill
  word in each word at power on. It answers a read 4 clocks after the
  request and a write 1 clock after it, each from a register, plus
  `MEM_WAIT` clocks. A word from 40000 to 1777777 (octal) gets an answer
  without data and `STATUS.SCOPE` bit 5; a word at 2000000 or above gets
  `STATUS.NXM`. An answer without data comes 1 clock after the request,
  plus `MEM_WAIT` clocks, with data 0, and a write to such a word is lost.
- `ks10_sig`: the signature and the trace (decision 23).

FCLK0 at 100 MHz clocks all of it (decision 1). The design has no HP port.

**The run control.** A microcycle starts only while the core is stopped
and no microcycle is in progress. The first microcycle of a run waits for
`settled` (decision 22). In a run, the clock after the end of each
microcycle checks the stop conditions, from registers only: a scope bit or
an answer without data (CAUSE SCOPE), the halt rule (HALT), RUN_LIMIT
(LIMIT), and HALT_NOW or CTRL.STOP at a SPEC/NICOND word or in the halt
loop (OPERATOR). Without a condition, the next microcycle starts in that
clock. So a microcycle of a run takes CYCLE_CLOCKS + 1 clocks plus the
memory clocks, and a word of the long form 2 × CYCLE_CLOCKS + 1 clocks
(decision 26).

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
  With `--scope-case IORDI` or `WRHSB`, that case runs last and must end
  with its scope bit (1 or 2). The model must have the same event in the
  same microcycle, as in `tb_ks10 --expect-scope`. In pass `fast`, the
  entry of the trace of the microcycle before the stop must also be
  equal.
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
a run against the rule of "The run control". From one power on, 640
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
RTL, `BUILD` 528707fc), `ks10-pl` of `make cross`, the procedure below
without `--build`. Each session gave exit status 0, and its standard
output was equal to the text of `make cosim-sys`:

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
| `ks10-pl cases --build B --quick --scope-case IORDI` | `sys-c3_f0000000000-iordi.txt` |
| `ks10-pl cases --build B --quick --scope-case WRHSB` | `sys-c3_f0000000000-wrhsb.txt` |

`info` has no expected text: its exit status checks `BUILD`, and it must
show FRESH 1. The bitstream
`build/fpga/ks10-c3-fa5a5a5a5a5/ks10-c3-fa5a5a5a5a5.bit` then runs the
same sessions against the files `sys-c3_fa5a5a5a5a5-*.txt`.

## Plan

| Step | Result | Check |
|---|---|---|
| R0 | `make gen` writes the field package and the memory files. The I/O answer moves to `ks10-machine`. The C interface gets the microcycle functions | `make check`, `make microcode` |
| R1a | The timing experiment: the longest path of "Microcycle" alone, synthesized for the `xc7z020clg400-1` | Timing report; the selection of a candidate |
| R1 | The data path and the microsequencer without paging and I/O, on a memory of the testbench, with the parts of memory control, APR and PI that power-up uses. Done ("Step R1") | Co-simulation with the single-instruction programs |
| R1b | The control RAM with the port of the PS (decision 9). The core follows the model for each microword that the model runs (decision 12): no shortcut from the values of the ITS microcode. A C interface function makes the model with a given control RAM. A co-simulation of random microwords, and of the ITS microcode loaded through the port. Done ("Step R1b") | Co-simulation: the single-instruction programs after a load of the control RAM, and random microwords |
| R1c | The R1 core on the board: the register block (version 2), a guest memory in block RAM, the signature and the trace, the program `ks10-pl` (decisions 20 to 25) | The Verilator model of the system with `ks10-pl`, a formal proof of the register block, mutants, the timing report; then the same sessions on the board |
| R2 | Memory control, page table, cache directory, APR, PI, the I/O mailbox, device time | Co-simulation with the diagnostics and the ITS boot |
| R3 | The memory bridge with an AXI model of random latency | Co-simulation, formal proof of the order |
| R4 | The register block of the whole core, the top level, `make synth` at 100 MHz with 3 and 2 clocks (decisions 13 and 25) | Timing report, resource counts |
| R5 | `neoks10 run --cpu pl` with `plio` | ITS boot on the board, replay on `uop` |

## Open items

- Whether the whole core meets timing with a microcycle of 2 clocks
  (decision 13). Step R4 decides it. The system of step R1c misses 2
  clocks by 2.02 to 2.31 ns on the path of two sums of decision 25
  **[measured]** ("Step R1c", "Timing"). Candidates: the next address for
  each value of the SCAD 00 dispatch and the skip, with a late selection
  ("Timing experiment").
- A formal proof of the stack of the CRA ("Verification"). Step R1 has
  none.
- The share of the microcycles of the long form (decision 26) in the
  ITS boot is not measured. In the single-instruction cases it is
  0.32 %.
- `ks10_seq` has one clock without a microcycle between two microcycles
  of a run: a microcycle takes CYCLE_CLOCKS + 1 clocks plus the memory
  clocks. Microcycles without that clock are a change of step R4.
- Verilator does not model the read of a block RAM in the clock of a
  write to the same word. The reload of the microinstruction register
  while the core is stopped can read a word in the clock of its write
  through port B; the next clock reads it again, and a microcycle never
  starts in the clock of a port write (decision 22). The board covers it.
- The time base of the core: [`time.md`](time.md) proposes one count of
  nanoseconds that each microcycle advances, in place of the instruction
  count of decision 7. Under discussion.
- The speed of Verilator for the ITS boot (904 million microcycles).
- The path of the state of a checkpoint to the copies in the hardware
  ("Registers", the open item there).

Five of these items are also in [`unknowns.md`](unknowns.md), section
"The first core in the PL": the timing with 2 clocks, the share of the
long form, the read of a block RAM in the clock of a write, the speed of
Verilator and the path of the checkpoint state. The others are work of
later steps, not unknown values.
