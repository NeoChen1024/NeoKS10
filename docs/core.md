# The pipelined core

State (2026-12-25): steps P1 to P4 of the plan
([`architecture.md`](architecture.md), "Steps of the pipelined core") are
built ("What is built"). Decisions 3 to 6 of
[`architecture.md`](architecture.md) and "Points decided" are decided. Each
other choice in this document for the steps after P4 is a proposal, which the
step that builds it can change.

The core is a PDP-10 of its own design in the PL. It follows levels A and B
of [`conformance.md`](conformance.md). Its reference is `ks10-core-soft`,
at each instruction. [`perf-model.md`](perf-model.md) gives the estimates of
its speed.

## Decided before this document

| Decision of [`architecture.md`](architecture.md) | Effect on the core |
|---|---|
| 2: the fastest KS10, no copy of its timing | No function has the time of a KS10 |
| 3: a pipelined core of its own design | No microcode in the core |
| 4: ITS first, TOPS-10 and TOPS-20 stay possible | "The boundary for the DEC systems" |
| 5: an instruction that is not in the logic runs on the PS | "The stop for the PS" |
| 6: `ks10-core-soft` is the reference | "The comparison" |

## The shape

The core has 6 stages: F D A M X W, at 100 MHz ("Points decided", 1).

| Stages | Shortest period | CPI (candidate h), boot and MIDAS | Time for one instruction, boot and MIDAS |
|---|---|---|---|
| 5: F D M X W | 10.8 ns | 2.09, 2.05 | 22.6 ns, 22.1 ns |
| **6: F D A M X W** | 9.2 ns | 2.16, 2.13 | **19.9 ns, 19.6 ns** |
| 7: F D A T M X W | 8.8 ns | 2.33, 2.32 | 20.5 ns, 20.4 ns |

**[estimate]** The period is from "The timing experiment", the CPI from
[`perf-model.md`](perf-model.md). The last column is their product, without
the I/O cycles and with the misses at the same number of clocks.

- 5 stages do not reach 100 MHz: the read of the AC, the adder and the page
  table are in one clock.
- 7 stages give a period that is 5 % shorter and need 8 to 9 % more clocks.
- The three shapes have the same limit in X: the condition of a skip or a
  jump gives the address of the next fetch.

## What is built

`rtl/core/` has the pipeline of form 4 ("Waits and bypasses") with these
instructions, with indirect addresses:

- the moves, the halfwords, the Boolean functions, the tests, the compares,
  the skips and the counts: 200 to 217, 250, 252, 253 and 300 to 677;
- ADD, SUB, IMUL, MUL, IDIV, DIV: 220 to 237 and 270 to 277;
- the shifts, with CIRC and JFFO: 240 to 247;
- the double words: DADD, DSUB, DMOVE, DMOVN, DMOVEM, DMOVNM;
- the bytes: IBP, ILDB, LDB, IDPB, DPB;
- the stack: ADJSP, PUSHJ, PUSH, POP, POPJ;
- the floating point: FAD, FSB, FMP, FDV with their modes, DFAD, DFSB, DFMP,
  DFDV, FSC, FIX, FIXR, FLTR;
- BLT, XCT, JSR, JSP, JSA, JRA, JFCL, and JRST except HALT and XPCW;
- LUUO, MUUO, and the functions of 700 to 702 in "Step P4", "Logic or PS";
- the page table with its refill, the interrupts without a vector, and the
  overflow traps;
- XCTR, XCTRI, UMOVE, UMOVEM.

At another instruction, an interrupt with a vector, or a page fail, the core
stops before it with an empty pipeline. If XCT or XCTR gives the instruction,
the core stops before the XCT.

| File | Contents |
|---|---|
| `pdp10_pkg.sv` | The types: the decoded pass, the record |
| `pdp10_decode.sv` | The decoder: what each pass of an instruction does. The use of E comes from `spec/instructions.toml`, through `rtl/gen/pdp10_ops_pkg.sv` |
| `pdp10_alu.sv` | Stage X |
| `pdp10_long.sv` | The unit of the long functions: IMUL, MUL, IDIV, DIV, ASHC, CIRC |
| `pdp10_float.sv` | The floating point unit |
| `pdp10_divide.sv` | The divider of both units |
| `pdp10_page.sv` | The page table and its refill in the form of ITS |
| `pdp10_sys.sv` | The executive state in the form of ITS: the process tables, the AC blocks, the page table pointers, the APR and the PI system |
| `pdp10_core.sv` | The stages, the waits, the passes, the ACs, the start and the stop |
| `pdp10_mem.sv` | The memory bridge: the cache, the write queue, the fill, the AXI port |
| `pdp10_ram.sv` | One block RAM of the cache |
| `pdp10_cpu.sv` | The core with the bridge |
| `pdp10_regs.sv` | The registers of the PS |
| `pdp10_pl.sv` | The core with its registers, for the testbench and the top |
| `pdp10_top.sv` | The top for the PYNQ-Z2, with the PS7 cell |

## Work in the stages

The stages are those of [`perf-model.md`](perf-model.md). An instruction
that must wait does so in D. After D, only a cache miss, a refill of the page
table or a full write queue stops it, and then all stages stop.

| Stage | Work |
|---|---|
| F | The read of the cache and its tags for the fetch; the selection of the way |
| D | The decode; the read of the ACs; the rules for the wait; the target of a jump with its address in the word |
| A | The index register plus Y; the test for an address below 20 (octal); the page table |
| M | The read of the cache and its tags for the operand; the selection of the way |
| X | The function; the condition of a skip or a jump; the change of the PC |
| W | The write of the ACs, the flags and the memory |

- **One place for the results.** Only W changes the state of the machine.
  An instruction reaches W only if it has no page fail, no trap and no
  interrupt. So each event is at an instruction boundary, and the
  instructions after it leave nothing.
- **More than one pass.** An instruction that needs more than one address or
  makes more than one result stays in D and sends more than one pass ("The
  passes").
- **Long functions.** The unit of the long functions and the floating point
  unit are beside the pipeline. D waits for their result.

## The passes

A pass goes through A, M, X and W as an instruction of one pass does. It has
one address for the memory, one result for E and one for an AC.

| Group | Passes |
|---|---|
| Moves, halfwords, Boolean, tests, compares, skips, ADD, SUB, jumps, POPJ | 1 |
| Each level of an indirect address; XCT, XCTR | 1 more. D waits for the word ("The words for D") |
| PUSHJ | 1, or 2 with an index register |
| PUSH, POP | 2: the read, then the write with the change of the AC |
| IBP | 1 |
| ILDB, LDB, IDPB, DPB | 2: the pointer, then the byte. D waits for the pointer |
| BLT | 2 for the addresses and the AC, then 2 for each word: a read and a write. If the source is the word before the destination, there is one read, and then 1 pass for each word |
| DMOVE, DMOVN, DADD, DSUB | 4: the two words of E, then the two ACs |
| DMOVEM, DMOVNM | 2: E+1, then E |
| ROTC, LSHC | 3: the high word turned, then the two results |
| IMUL, MUL, IDIV, DIV, ASHC, CIRC | 1 or 2 with the operands. D waits for the unit. Then 1 for each word of the result |
| JRA | 2. D waits for the AC |
| Floating point | 1, or 2 for a double, with the operands. D waits for the unit. Then 1 for each word of the result |
| MUUO | 4: three words to the user process table, then the new PC word from it |
| LUUO | 3: E, the store at 40, the instruction at 41. D waits for it |
| An interrupt | The instruction from the executive process table, then those of its JSR. D waits for it |
| XJRSTF, XJEN | 2 |
| SPM, LPMR | 3 |
| EXTEND, ADJBP, DMUL, DDIV | None: the PS runs them |

- **D waits** until the pass that gives it something has left X: 4 clocks
  for the pass.
- **No write before the last read.** So a page fail leaves nothing. Two exceptions are those of the KS10: a byte
  instruction writes the pointer and sets the flag First Part Done, and BLT
  writes the AC first ([`emulator.md`](emulator.md), "Processor model").
  DMOVEM and DMOVNM have no read in a pass. They write E+1 before E, as
  `ks10-core-soft` does, so a page fail at E finds E+1 written.
- **The old ACs.** The later passes of a double word, ROTC and LSHC need the
  values from before the instruction. So they take no bypass. The first pass
  waits until both ACs are in the AC file, and the later passes read them
  before the first pass writes.
- **A store to the next instructions** by a pass before the last one: the
  instruction continues, and the instructions after it start again when its
  last pass is in W.
- **The flags** go from W to X without a wait.
- **The stop.** `run` = 0 stops the core before an instruction, also while
  its address or its XCT has no end. After the first pass with a function,
  the core completes the instruction. So only a reset ends the indirect
  address of a byte pointer that has no end. Step P4 gives it the interrupt.

**The unit of the long functions** has a multiplier of 6 DSP blocks (4
clocks), the divider, and one step for each clock for ASHC and CIRC.

**The divider** (`pdp10_divide.sv`) gives 2 bits of the quotient in each
clock. It goes over 6 bits in one clock while the dividend has only zeros
there. Each unit has its own, with its own width.

## The floating point unit

- **One path for both precisions.** A single precision operand is a double
  precision operand with the low word 0. The sum has 124 bits after the point.
  So the unit has each bit that `ks10-core-soft` has, also with unnormalized
  operands.
- **The twos complement to the end.** A negative floating point word is the
  twos complement of the positive word, also with its exponent. So the unit
  makes no magnitude for a sum or a product. The result without rounding is
  the sum without its low bits. The rounding adds 1 if the dropped part is 1/2
  or more of a positive number, or more than 1/2 of a negative number.
- **The operands do not wait** for the signal that the instruction starts
  again. Only the start of the work does.

| Step | FAD, FSB, FSC, FLTR, FIX | FMP | FDV |
|---|---|---|---|
| X | The exponents, the exchange of the operands | The exponent | The exponent |
| 1 | The alignment, 0 to 255 places | 12 products of 25 by 18 bits | The magnitudes |
| 2 | The sum | Two sums of the products | The compare: does the quotient fit |
| Then | The normalization, 4 bits at a time; the last 3 bits, the rounding and the exponent | The sum, and the same | 14 or 32 steps, the sign, the sum, and the same |

The clocks from the instruction in D to the next one in D (`make
cosim-core` tests them):

| Instruction | Clocks |
|---|---|
| FAD, FSB, FSC, FIX, FIXR, FLTR | 7 |
| FMP | 8 |
| FDV | 23 |
| DFAD, DFSB | 9 |
| DFMP | 10 |
| DFDV | 43 |
| IMUL, MUL | 7, 8 |
| IDIV, DIV | 15 to 25, 16 to 26. 7 and 8 if there is no quotient |

The last bits follow the rule of `ks10-core-soft`, not each accident of the
microcode ([`conformance.md`](conformance.md), "Rules for the levels").

## Waits and bypasses

The later forms change only the time, so the comparison of the first form is
also theirs. The core has form 4. Form 3 is not built ("Step P7").

| Form | Rule | Candidate of [`perf-model.md`](perf-model.md) |
|---|---|---|
| 1 | D waits until each AC that the instruction reads is in the AC file. The fetch waits at each instruction that can change the PC | a |
| 2 | The bypass to X and to the address adder. The fetch goes on with PC+1 | c |
| 3 | The fetch goes past a jump after a skip. A stack of return addresses | d, e |
| 4 | A table of targets, and a table of return addresses | h |

The parameter `TARGETS` = 0 of the logic gives form 2. `BYPASS` = 0 and `AHEAD` = 0
give form 1. So a fault can be tested against the form before it.

**The bypass.** An instruction in A or M reads the AC file, and takes each
later value on its way to X:

| The value comes from | It goes to | Wait |
|---|---|---|
| The result at the end of X | The operands of the next instruction, and the address adder of the instruction in D | 0 clocks for an operand, 2 for an address |
| The right half of a count at the end of A ("The counts for an address") | The address adder of the instruction in D | 0 clocks |
| The word that W writes to an AC | The instructions in D, A and M | 0 |
| The word that W stores | The instruction in M that reads the same address | 0 |

- An AC of an address must have its value before A, so D waits for it. An
  indexed store in A can write an AC. This is rare, so D does not wait for it ("The counts
  for an address").
- Three results are complete only in W: the word of a store, the low word of
  a product or a double word, and an AC that a store writes. The next
  instruction waits one clock in M for them.

**The fetch at a jump.** The table of targets ("Step P7") says if an instruction
jumps or skips, and to which word of its page.

- If the table is right, the next instruction comes 1 clock after the jump, as after
  each other instruction.
- If the table has no entry, the fetch goes on with PC+1. A jump to Y of its word,
  without an index register, changes the fetch in D and costs 1 clock more than
  another instruction. POPJ changes the fetch in D too, and costs 2 clocks more. At
  each other jump, the fetch waits.
- If the fetch is wrong, the instructions after the jump do not end, and W starts the
  fetch again. The next instruction comes 6 clocks after the jump, or 7 if the
  page table must give the address.
- If a skip without an entry skips and M has the only pass of the next instruction,
  only this pass goes away. Then the instruction at PC+2 comes 2 clocks after the skip.

## The fetch

- The PC of the fetch is a physical address with its virtual address. The
  next word of the same DEC page (512 words) needs no page table.
- The cache gives a segment of 4 words into a buffer of 8 words. D takes one
  word from the buffer.
- X, A and D can change the PC, in this order of priority: the oldest
  instruction wins.
- **Code that changes itself** is level A. W compares the address of each
  store with the words in F, D and the buffer. If one is equal, the
  instructions after the store start again. The same rule holds for a
  write of an AC, if the PC is below 20 (octal). **[estimate]** 2026-12-25,
  `make perf`: outside the idle loop, the waits for this rule are 0.000
  clocks for each instruction.

## The ACs

- 8 blocks of 16 words. A read has the current block, or the previous block
  for XCTR ([`conformance.md`](conformance.md), "Level A").
- One copy of LUT RAM for each read port: the index register, the AC, and
  the AC at E. One write port. An instruction that writes two ACs uses W
  twice.

## Memory

- **The cache** is that of [`mem-path-experiment.md`](mem-path-experiment.md),
  "Decisions": 16 Ki words, lines of 8 words, 2 ways, write-through, no
  allocation on a write.
- **Two copies of the cache**, one for the fetch and one for the data. A
  write goes to both. Thus a write needs no read port, and the fetch and
  the data never wait for each other. One copy uses 18 RAMB36 of the 140 of
  the chip.
- **The page table** has 512 entries, as on the KS10, with a second copy
  for the jumps in D. Both have the same content.
- **The refill** reads the word of the ITS page table through the cache of
  the data, clears the age bit with a write, and loads two entries.
  **[measured]** 2026-12-25 (a temporary counter in the pager of
  `ks10-core-soft`, the workload of [`perf-model.md`](perf-model.md)): ITS
  clears the page table 41 648 times. That causes nearly all of the
  453 519 refills. Only 1076 refills (0.2 %) come from an entry that the
  other mode had replaced. So a table for each mode gives no speed. A fast
  refill does.
- **The write queue** and the order of the reads after the writes: "Step P5".
- **ECC**: the memory bridge checks and corrects a word when it loads a
  line ([`memory-word.md`](memory-word.md)). A line with bad data is not
  valid in the cache; the read of the word gives the page fail.

## Traps, interrupts and page fails

"Step P4" gives the details.

An event takes the place of the next instruction, at the boundary that
`ks10-core-soft` uses:

1. A page fail in F, A or M: the instruction gives up in W, and the PS does
   it.
2. The trap flags and one-proceed: tested before each instruction.
3. An interrupt request: tested before each instruction.

The sequences of the events are passes in D. They are the only part that knows
the addresses of the process tables.

## The stop for the PS

The core stops before an instruction when all instructions before it are
complete and each store is in the memory. `STATUS` gives the state:

| STATE | Cause | Function of the PS |
|---|---|---|
| `PS` | The logic does not have the instruction, or the interrupt before it, or it has a page fail | `ks10-core-soft` does it on the state of the core |
| `BOUNDARY` | The limit, which is the next event of a device, or a request | The work of the 8080, the timer and the devices |
| `IO` | An I/O instruction waits in X | The bus cycle, with the code of `ks10-machine` |

- `emu/ks10-core-pl` is the driver. It has a `ks10-core-soft` machine, which has
  the devices, the memory and the instruction count.
- After a stop, the driver reads only the parts of the state that it needs and
  that changed in the core. Before a start, it writes only the words that changed on
  the PS, and clears the lines of the cache that the PS wrote.
- For the idle loop of ITS, the driver does the passes up to the next event at once,
  as `ks10-core-soft` does.
- An instruction without an end, for example an XCT of itself, does not stop. After
  200 ms without an instruction, the driver requests a stop.
- A register read takes 150 ns and a write 120 ns **[measured]**
  ([`data/gp0-latency.csv`](data/gp0-latency.csv)).

## The register block

`spec/regmap.toml`, block `core`, gives the registers ([`regmap.md`](regmap.md)):

- the identification, the version, the build and the sizes;
- the start, the request to stop, the limit and the count of the instructions;
- the I/O instruction and its answer, each in few accesses: `STATUS` has the state
  and the address in one word;
- the state of the processor;
- the clear of lines of the cache, the place and the size of the memory;
- the PC words after the last 512 instructions, for a fault on the board;
- the clocks of the core, and those in which an I/O instruction waited.

## The time

The timer is on the PS. The core needs no time: the limit is an instruction count.
With `--pace fast`, a tick of the 1 ms clock comes after a number of instructions
(`--mips`, 25 by default). With `--pace normal`, it comes from the clock of the host
([`time.md`](time.md)).

So the same input gives the same run on the core and on `ks10-core-soft`, with each
event at the same instruction. A cache miss changes only the clocks.

## The comparison

In simulation, the core gives a record for each completed instruction, and
`ks10-core-soft` follows it:

| Field | Contents |
|---|---|
| The instruction | The PC, the mode, the word |
| The result | Up to two ACs with their values, the flags, the next PC |
| The memory | The address and the word of each write |
| The event | An interrupt or a trap in place of the instruction |

- The follower does the same instruction. Then it compares the result and the
  memory.
- At an I/O instruction, the core waits. The follower does the instruction with the
  devices of `ks10-core-soft`, compares the address and the word of the bus cycle,
  and gives the core the answer.
- `make diag-core` runs the DEC diagnostics that need no paging, with the
  same comparison. `ks10-core-soft` has the devices and the 8080. It tells
  how many instructions the core can do before the next event. The step with
  the event, and each instruction that the logic does not have, run on
  `ks10-core-soft` alone. The core gets their result.
- `make its-boot-core` boots ITS from the disk, logs in and assembles STINK
  with MIDAS, with the same comparison and the same devices. The work has 8
  parts, which run in parallel. `ks10-core-soft` alone goes to the start of
  each part. The idle loop runs on `ks10-core-soft` alone too.
- `make cosim-core` uses random programs: `emu/ks10-cosim` runs the testbench
  `tb/core/` as a child process. `ks10-core-soft` does
  the instruction of each record and compares it. If the core stops at an
  instruction that it does not have, `ks10-core-soft` does it and writes the
  result into the core. The testbench makes the memory wait at random.
- The core gives a record for each pass. The follower compares the sum of the
  records of an instruction.
- If the core stops before the end of an instruction, for example at a page
  fail, the comparison has two results: `ks10-core-soft` from the state before
  the instruction, and `ks10-core-soft` from the state and the memory that the
  core left. The second one is what the PS does on the board. The two must
  agree.
- Some programs end with a reset at a random clock. If it divides an
  instruction, the follower takes the passes that are done.
- One seed runs on form 1 of the core.
- A table of short programs has the clocks of each instruction, by hand from
  the diagram of the stages. It finds a wait that is not necessary, which
  the comparison of the results cannot see.
- `make cosim-pl` and `make its-boot-pl` use the driver of the PS and the
  registers, without records. The machine with the core and a `ks10-core-soft`
  machine must have the same state at the same instruction count, and at the end
  the same memory. `its-boot-pl` does the work of `its-boot-core`. It also runs
  `neoks10 --cpu pl` with a record, and the replay on `--cpu soft` must give the
  same state.
- On the board, `neoks10 run --cpu pl --pace fast --record FILE --stats` gives the
  hash of the state and of the memory at the end. The replay on another computer
  with `--cpu soft` must give the same hash at the same count.
- The records of two instructions in one clock are possible: the interface
  has a count of 0 to 2.

## The boundary for the DEC systems

These parts have an interface, and one form for ITS now:

| Part | ITS | The DEC systems |
|---|---|---|
| The refill of the page table | DBR1 to DBR4, two half words in a word | The tables of TOPS-10 and of TOPS-20 |
| The page fail word | The form of ITS | The form of the DEC microcode |
| The events | The places in the process tables that `ks10-core-soft` uses | Other places |
| The internal I/O instructions 701 and 702 | LDBR, SDBR, LPMR, SPM and others | Other functions of the same opcodes |
| XCTR and one-proceed | Yes | PXCT, and no one-proceed |

- The column for the DEC systems is a first list. It is not checked against
  a source yet.
- The page table has a place for the bits of both forms.
- No other part uses a name of ITS.
- `ks10-core-uop` with a DEC microcode is the reference for a DEC form. The
  comparison is the same, with another follower.

## The implementation-defined cases

[`impldef.md`](impldef.md) has the choice `open` for this core in 14 of its
cases. The core takes the choice of `ks10-core-soft` in each case, because
it is the reference ("Points decided", 3). Then the comparison needs no
mask.

## Two instructions in each clock

The long-term goal under consideration. It has no logic now.
[`dual-issue.md`](dual-issue.md) has the measurements, the cost and the points to decide.
The interface of the records permits two in one clock.

## The timing experiment

The experiment has the paths that decide the number of stages, with the widths
that the core needs. It has no complete function. Its builds for the
`xc7z020clg400-1` go to the routed design. It ended with this decision, and it
is in [`archive/core-path`](../archive/core-path/README.md).

**[measured]** 2026-12-25, Vivado 2025.2.1, one build for each cell. The
value is the longest path into the stage, with the setup time:

| Path | 5 stages, 8 ns | 6 stages, 8 ns | 7 stages, 8 ns | 5 stages, 10 ns | 6 stages, 10 ns |
|---|---|---|---|---|---|
| X to the address of the next fetch | 9.86 ns | 9.21 ns | 8.78 ns | 10.38 ns | 9.85 ns |
| The address of the data: AC or bypass, adder, page table | 10.80 ns | 9.05 ns | 7.31 ns | 10.88 ns | 9.61 ns |
| F: the cache to the instruction register | 8.55 ns | 6.92 ns | 6.84 ns | 8.00 ns | 7.49 ns |
| D: the ACs to the address adder | — | 7.10 ns | 6.65 ns | — | 7.61 ns |
| M: the cache to the operand | 8.29 ns | 7.25 ns | 7.13 ns | 7.95 ns | 7.47 ns |
| X: the function to the result | 8.26 ns | 7.91 ns | 8.00 ns | 8.41 ns | 8.15 ns |
| Setup slack of the build | −2.80 ns | −1.21 ns | −0.78 ns | −0.88 ns | +0.15 ns |

- With the period of 8 ns, no build meets it. The tools then make the paths
  as short as they can, so these columns give the shortest period.
- With 10 ns, 6 stages meet the period and 5 stages do not.
- 80 % of the worst path of 5 stages is the delay of the wires. The design
  uses 2000 LUTs, 1000 registers and 36 RAMB36.
- A first version without the addresses from an indirect word, a byte
  pointer and a stack pointer gave 9.45 ns for 5 stages. These sources
  decide against 5 stages.

Limits of the experiment:

- The core has more logic than the experiment. The slack of 0.15 ns is
  small. The traps, the passes and the second form of the fetch are not in
  it.
- One build for each cell. The place and route differs from build to build.

**The design of step P7** (`make synth`): the core with its memory bridge on
the port HP0 and its registers on GP0. **[measured]** 2026-12-25, Vivado
2025.2.1, one build for each period:

| Period | Setup slack | Longest path |
|---|---|---|
| 10 ns | +0.10 ns | X to the alignment of the floating point unit, 9.73 ns |
| 8 ns, without the return addresses | −1.13 ns | The address adder in A and the page table to the address of the block RAM, 8.59 ns |

It uses about 11100 LUTs, 4800 registers, 18 DSP blocks and 39.5 RAMB36:

| Part | LUTs | Registers | DSP blocks |
|---|---|---|---|
| The pipeline, with the 8 AC blocks and the two tables of the fetch | 3400 | 2000 | 0 |
| The page table | 1000 | 100 | 0 |
| The executive state | 1100 | 300 | 0 |
| The floating point unit | 3300 | 1000 | 12 |
| The unit of the long functions | 1200 | 400 | 6 |
| The memory bridge | 500 | 300 | 0 |
| The registers of the PS | 600 | 500 | 0 |

The tools stop when the period is met. With 8 ns to reach, they got to 9.13 ns.

One build is not exact. The same bridge in a design without the registers had a
slack of 0.01 ns. With the same logic, before the bridge, the default
options of the tools gave −0.11 ns, and those of `fpga/core/build.tcl` gave
+0.09 ns. 70 to 85 % of the delay of the longest paths is in the wires. Each
step of the core repeats the build.

## Steps after this one

Step P3 has four parts, each with its comparison:

1. Done: the pipeline of form 1 with the instructions of one pass, on a
   memory of the testbench. The mode of `ks10-core-soft` for the events of
   the core comes with step P4, which has the first events.
2. Done ("The passes"): XCT, indirect addresses, bytes, stack, BLT, doubles;
   the multiplier and the divider.
3. Done ("The floating point unit"): single and double precision.
4. Done ("Waits and bypasses"): form 2, and the DEC diagnostics that need no
   paging, against the same records.

## Step P4

Decided on 2026-12-25 ("Points decided", 7 to 12). Its four parts are done.

Step P4 adds paging, the executive functions, traps and interrupts, up to the
ITS boot in simulation.

### How frequent the functions are

**[measured]** 2026-12-25: temporary counters in `ks10-core-soft`, the
workload of `make perf`, for each million instructions outside the idle loop.
FORTRAN gives the largest value of its four programs.

| Function | Boot | MIDAS | MacLisp | FORTRAN |
|---|---|---|---|---|
| Refills of the page table | 19 824 | 15 557 | 19 888 | 7605 |
| Clears of the page table | 1853 | 1288 | 1710 | 772 |
| 700 to 702, the functions for the logic ("Logic or PS") | 7150 | 4330 | 6338 | 2238 |
| 700 to 702, the others | 25 | 4 | 4 | 7 |
| JRST with an AC field above 1 | 1640 | 759 | 1604 | 458 |
| XCTR, XCTRI | 758 | 555 | 826 | 247 |
| UMOVE, UMOVEM | 492 | 516 | 733 | 413 |
| MUUO | 141 | 309 | 299 | 253 |
| LUUO | 28 | 2 | 1 | 12 |
| I/O instructions, 710 to 725 | 2867 | 388 | 839 | 71 |
| Interrupts without a vector | 549 | 225 | 354 | 143 |
| Interrupts with a vector | 65 | 17 | 43 | 2 |
| Overflow traps | 15 | 211 | 24 | 0 |
| Page fails | 13 | 5 | 37 | 0 |
| One-proceed traps | 0 | 0 | 0 | 0 |

- A stop for the PS takes about 1000 clocks ("The stop for the PS"). If the
  PS does all of these functions except the I/O instructions and the refills,
  they add 11, 7 and 10 clocks to each instruction of the boot, MIDAS and
  MacLisp **[estimate]**. So most of them must be in the logic.
- Each of the 13 939 interrupts has a JSR as its instruction. Each of the
  1273 traps has a CAI, which does nothing.
- In each refill, the age bit was 0 already.

### Logic or PS

A small number in the table is not a sufficient reason for the PS. The last
column gives a reason that does not depend on the workload.

| Function | Place | Reason |
|---|---|---|
| Refill, clear of the page table | Logic | Frequent |
| WRAPR, WRPI, RDPI and the tests of APR and PI; RDUBR, WRUBR, RDEBR, WREBR, CLRPT, CLRCSH, RDPCST, WRPCST; LDBR, SDBR, SPM, LPMR | Logic | Frequent, or a move of the same registers as a frequent one |
| JRSTF, JEN, JRST 10, XJRSTF, XJEN, SFM; XCTR, UMOVE, UMOVEM | Logic | Frequent, or a few more lines of the decoder |
| HALT, XPCW | PS | ITS did not use XPCW. Its form in the ITS microcode differs from that of the PRM ([`discrepancies.md`](discrepancies.md), "XPCW: the address of the new flags"), so it belongs to the form of the DEC systems |
| MUUO | Logic | Each system call |
| LUUO | Logic | It is the call of compiled MacLisp code (`src/l/defns.240` of ITS: `CALL=:14_33`), so another program can have many |
| Interrupt without a vector, with a JSR | Logic | Frequent |
| Overflow trap | Logic | The instruction of the trap runs as that of an XCT |
| Interrupt with a vector | PS | The device that gives the vector is on the PS |
| Interrupt with another instruction | PS | ITS did not use one |
| Page fail | PS | The handler of ITS and, for a page on the disk, the disk take much longer than the stop |
| One-proceed | PS | A debugger uses it, for one instruction at a time |
| APRID, RDAPR; the time, the interval, the halt status block | PS | The time and the interval are on the PS in this step. The others give constants or a state that seldom changes |
| I/O instructions | Logic, with the bus cycle on the PS ("Step P6") | The devices are there |
| EXTEND, ADJBP, DMUL, DDIV, BLTBU, BLTUB | PS | No change. Step P7 looks at them again |

With this division, the stops without the I/O instructions add 0.10, 0.03 and
0.08 clocks to each instruction of the boot, MIDAS and MacLisp
**[estimate]**. The I/O instructions add 2.9, 0.4 and 0.8 clocks with the full
stop, and 0.5, 0.1 and 0.1 clocks with a short stop of 160 clocks. The short
stop is a function of the register block, so it comes with step P6.

### The page table

- **Two copies** of 512 entries in distributed RAM: one for the address in A,
  one for the fetch. An entry has the user bit, the write bit, the page of 11
  bits and a clear number of 6 bits. An entry is valid if its number is the
  current number of its mode ("The clears of the page table").
- **A clear** adds 1 to the current number of a mode, in one clock. When the number
  returns to 0, a counter clears the 512 entries. This is 8 clocks for each
  clear on average.
- **A** translates E. If the entry is not good, the instruction goes to M
  with a mark, and M waits for the refill. The late signal goes only into one
  register.
- **The fetch** uses the page of the last fetch until the end of the page. A
  jump in D reads the copy of the fetch with Y. The other jumps take the
  physical address that A made from E. After a POPJ, after a serial
  instruction and at the start of a new page, the fetch needs one more clock
  for the table.
- **A fetch without an entry** gives D an instruction without a word. D starts
  the refill when it knows that no interrupt and no trap comes first, and then
  the fetch starts again.
- **The PS** changes the page tables and has its own copy of the table. So it
  clears the table of the core after an instruction that it did.
- **A refill is alone.** It waits until all older instructions are complete.
  Then the instruction that needs it certainly runs, so a wrong fetch changes
  neither the table nor the age bits. The order of the refills is that of
  `ks10-core-soft`, and the comparison is exact.
- The refill writes the word back only if the age bit is 1. The memory is the
  same in both cases.
- A refill takes 5 clocks and the read of the word, after the older
  instructions, which take up to 2 clocks. [`perf-model.md`](perf-model.md)
  assumes 10.

### Serial instructions

An instruction that changes the mode, the AC block, the page table or the
interrupt system is **serial**: the fetch starts again after its W. So no
other part must look at a change of this state. The next instruction comes 6
clocks after it. The instruction itself does not wait, because only W changes
the state. An instruction that only reads this state is not serial.

- **The 8 blocks of ACs** are in the same distributed RAM as the ACs now,
  with 3 more bits of address. These bits change only at a serial
  instruction.
- **MUUO** waits until all older instructions are complete. D then knows the
  flags.
- **XCTR and UMOVE** are not serial. Each pass has the context of its
  reference: that of the program, or the previous one. The bits of XCTR and
  the kind of the reference select it. The context gives the user bit and the
  AC block for E. D waits for the word that XCTR reads, so all older
  instructions are complete before the instruction of XCTR starts. After that,
  only a write of an AC of the previous block must not go to a reader of the
  current block. One bit of the write in W and one compare do this.
- **A jump under XCTR** does not use the physical address that A made, if E
  was in the previous context. The fetch looks in the page table.

### Events

- **MUUO, LUUO, the trap and the interrupt** are passes in D, as those of BLT.
  Their addresses come from EBR and UBR. The table of these passes is the
  only part that knows the places of ITS.
- **An interrupt or a trap** is found between two instructions. The passes of
  the event follow the older instructions, as those of the instruction in D
  would do. If an instruction sets a trap flag, the fetch starts again after
  its W, and D finds the flag.
- **An interrupt does not divide a BLT** in step P4. `ks10-core-soft` does not
  divide it either. A BLT of one ITS page takes about 20 µs, and one of 256 Ki
  words 5 ms. When the requests come at any time (step P6), an interrupt can
  end a BLT with the function that a page fail needs, below.
- **A long indirect address or a chain of XCT** ends for an interrupt, because
  it has changed nothing.
- **A page fail** has no page fail word in the core. The pass gives up (next
  point) and the core stops before the instruction. The PS does the
  instruction again with `ks10-core-soft`, which finds the page fail and does
  the complete event. This is correct because each instruction can start again
  after a page fail: a byte instruction has the flag First Part Done, and the
  other stores before the page fail give the same words again. Only a BLT
  needs more: the core first writes the addresses of the word that failed into
  the AC, as `ks10-core-soft` does.
- **Give up.** An instruction that has changed nothing can go through W without
  a write, and start again in D as an instruction for the PS. These forms use
  it: a JRSTF that starts one-proceed, a WRAPR that interrupts the 8080, a WRPI
  with a bit that must be 0, a process table that is not in the memory, and a
  trap whose instruction has more than one pass. An interrupt without a JSR
  stops in D in the same way. So a rare form needs no logic.
- **An LUUO** stores at 40 before the instruction at 41. If that one is for the
  PS, the PS does the LUUO again from its start, with the same result.

### The parts of the step

Each part has its comparison, its mutants and a build for the timing.

| Part | Contents | Check |
|---|---|---|
| 1, done | The state, the 8 AC blocks, serial instructions, 700 to 702, JRST, LUUO, MUUO, interrupts | Random programs with these instructions in both modes. `make diag-core` has fewer stops |
| 2, done | The page table, the refill, page fails, traps | Random programs with random page tables |
| 3, done | XCTR, UMOVE | Random programs with each value of the bits |
| 4, done | The ITS boot and MIDAS on the core in simulation (`make its-boot-core`) | Each instruction against `ks10-core-soft` |

- `ks10-core-soft` needs no new mode in this step. Its devices work at an
  instruction count, and the core stops at that count, as in
  `make diag-core`. So a request changes only at a stop, and both take the
  interrupt at the same instruction. The mode for events from outside comes
  with step P6.
- **The risk is the timing.** The slack at 100 MHz is 0.10 ns, and a build for 8 ns
  gets to 9.13 ns ("The timing experiment").

## Step P5

Decided on 2026-12-25 ("Points decided", 13 to 18), and done. Step P5 adds the
memory bridge: the cache, the write queue and the AXI master to the PS memory.
"Memory" and
[`mem-path-experiment.md`](mem-path-experiment.md), "Decisions", give what is
decided already.

### What the numbers say

**[estimate]** 2026-12-25, before the bridge: `ks10-perf` with a temporary change for each row.
The values are clocks for each instruction, added to 2.8 to 3.0.

| Change | Boot | MIDAS | MacLisp |
|---|---|---|---|
| The write queue has 4 words, not 16 | +0.006 | +0.017 | +0.011 |
| 8 words | +0.003 | +0.005 | +0.007 |
| 32 words | −0.002 | −0.001 | 0.000 |
| A miss waits for the answers of all writes (12 clocks **[measured]**, M2b) | +0.014 | +0.023 | +0.021 |
| A miss waits for the complete line, not for its first word | +0.070 | +0.050 | +0.040 |
| The cache has 8 Ki words, not 16 Ki | +0.186 | +0.173 | +0.171 |
| 32 Ki words | −0.055 | −0.072 | −0.055 |

### The design

`rtl/core/pdp10_mem.sv` is the memory bridge. `rtl/core/pdp10_cpu.sv` is the
core with the bridge.

- **One content in two copies.** The fetch and the data read their own copy.
  A store and a fill write both, so one look of a store is enough. The words
  and the tags are in block RAM.
- **A miss does not stop the stages at once.** The hit comes at the end of the
  clock, so it only goes into a register. An instruction without its operand
  goes to X and waits there. An instruction without its own word goes to D and
  waits there. Thus the compare of the tags is not in the paths that hold the
  stages, and a hit costs no clock.
- **A store** looks for its line in M, as a read does. In W, it writes the
  word to the cache if the line is there, and always to the write queue. If
  the queue of 16 words is full, W waits.
- **After a miss**, the bridge looks in the cache again, because a fill can
  have brought the line. Then it waits until no older instruction can store,
  the queue is empty and each write has its answer. So a read never passes a
  write, and no compare of addresses is necessary.
- **The fill** is one burst of 8 words that starts with the word of the core.
  A buffer gives the core each word of the line as soon as it is there. A store
  and a miss of another line wait for the end. The line is valid after its last
  word.
- **The way** for a new line is an empty one, or the one that was not the last
  to give a hit.
- **ECC.** The queue adds the check bits, and the fill checks them
  ([`memory-word.md`](memory-word.md)). If a word has an error, or if the port
  gives an error, the line does not become valid. The instruction that needs
  the word gives up, and the PS does it with `ks10-core-soft`, which has the
  memory controller with its status register.
- **The PS** reads and writes the memory only while the core is stopped and
  the bridge has no work. After its writes, it gives the bridge the first line
  and the number of lines. The bridge clears each of these lines that is in the
  cache, in 2 clocks for each. 1024 lines are the complete cache.
- **The board** gives the address of the guest memory and its size.

The bridge does not know the force check bits and ECC OFF of the memory status
register. While the guest has set one of them, `ks10-core-soft` does all
instructions.

### The checks

- **The cosimulation** has the bridge and a model of the AXI port. The model
  gives the worst order that AXI permits: a read takes its words when the port
  accepts the address, and a write changes the memory only at its answer. The
  times are random, or those of the board
  ([`mem-path-experiment.md`](mem-path-experiment.md), B1, B2, M2b).
- `make cosim-core` runs three designs: the complete core, the core with a cache
  of 64 words, and form 1. The small cache replaces its lines often.
- A part of the random programs has words with one or two wrong bits. The port
  also gives errors.
- **The proof** (`make formal MODULE=pdp10_mem`) has a cache of 2 sets. Without
  a bound: a read address goes out only if each store has its answer, and each
  store goes out one time, in order, with its check bits. With a bound of 20
  clocks: each word that the bridge gives is the last one stored. One complete
  fill needs 14 of these clocks.

### The speed of the core now

**[measured]** 2026-12-25, `make its-boot-core`, with the times of the memory of
the board: 3.66 clocks for each instruction in the logic after step P5, and 3.65 with
the I/O instructions of step P6. `make its-boot-pl` gives 3.60. A memory without a
wait gave 3.39 before the bridge. The difference agrees with the estimate of
the model, 0.25 to 0.31 clocks for the misses and the queue. At 100 MHz, this is
27 million instructions in each second, without the time of the PS.

- An operand that is not in the cache costs 24 to 33 clocks on average in the 8
  parts, and a word of the program 27 to 30.

## Step P6

Decided on 2026-12-25 ("Points decided", 19 to 22). Step P6 runs the core on the
board, with `neoks10` on the PS.

### What the numbers say

Before this step, `make its-boot-core` had 27.4 million instructions in the logic at
3.66 clocks, and 50 891 stops for the PS. 48 314 of them are I/O instructions. The access times
are those of the board: 150 ns for a register read, 120 ns for a write
**[measured]** ([`data/gp0-latency.csv`](data/gp0-latency.csv)).

| An I/O instruction | Its time | Speed |
|---|---|---|
| Stops the core, and `ks10-core-soft` does it | 10 µs | 18 MIPS |
| Waits in X for a word from the PS | 1.6 µs | 25 MIPS |
| Takes no time | 0 | 27 MIPS |

**[estimate]** The speeds have no time for the programs of the devices.

- 38 % of the I/O instructions are reads of the disk controller, 16 % reads of the
  DZ11, and 16 % writes of the map registers of the Unibus adapter **[measured]**
  (2026-12-25, `ks10-core-soft`, the same work).
- The disk moves 890 000 words. At 27 ns for a write and 133 ns for a read of the
  uncached memory, this is about 3 % of the time **[estimate]**.
- ITS writes the memory status register one time, without a force check bit and
  without ECC OFF.

### The design

- **`ks10-core-soft` keeps the machine.** Its `Machine` has the devices, the 8080,
  the timer and the instruction count. The logic does the instructions between two
  events in its place. The PS takes the state from the core at a stop, and can go
  on with `ks10-core-soft` at each instruction boundary.
- **The core stops at an instruction count.** The PS gives a limit, and the core
  stops exactly there. Near the limit, D starts an instruction only when the
  pipeline is empty. So a device event comes at the same instruction as in
  `ks10-core-soft`, and the same input gives the same run on both.
- **An I/O instruction** waits until all instructions before it are complete and the
  bridge has no work. Then it waits in X. The PS reads its address and its word, and
  gives the answer. If no device answers, the instruction gives up, and
  `ks10-core-soft` does the page fail.
- **The requests of the devices** change only while the core is stopped or waits for
  the PS. So an interrupt does not divide an instruction, also not a BLT.
- **The PS does the work of a device** while the core is stopped.
- **The PS reads only what changed.** The core has one bit for each AC block and one
  for the executive state.
- **`ks10-core-soft` does all instructions** while a breakpoint, a watch address,
  one-proceed, a force check bit or ECC OFF is active.
- **The guest memory** is a mapping of the reserved region. In simulation it is a
  mapping of a file that the testbench has too, so the PS code is the same.

### What the PS does

**[measured]** 2026-12-25, `make its-boot-pl`, the boot, the login and MIDAS on the
Verilator model, 1000 instructions for each ms:

| | Number |
|---|---|
| Instructions, interrupts and traps in the logic | 28 721 981 |
| I/O instructions that wait in X | 57 197 |
| Instructions that `ks10-core-soft` does | 3429 |
| Starts of the core | 46 538 |

Most of the starts are for the ticks of the 1 ms clock.

### The speed on the board

**[measured]** 2026-12-25 on the PYNQ-Z2, the bitstream of commit 6e8688b,
`neoks10 run --cpu pl --pace fast` with the default rate of 25 000 instructions for
each ms. The program is a loop of MacLisp that adds the sines of square roots:

| | Number |
|---|---|
| Instructions | 322 306 174 |
| Clocks for each instruction | 2.96 |
| Rate in the logic | 33.8 MIPS |
| Rate with the time of the PS | 30.9 MIPS |
| Starts of the core | 45 191, one for 7132 instructions |
| Time of the PS for each start | 20 µs |

- The numbers are the difference of two runs with 1024 and 262 144 passes, so they do
  not have the boot.
- The starts are for the ticks and for the end of a batch of `neoks10`, which has
  10 000 instructions. The core does not stop for a poll of the DZ11 without input
  ([`machine.md`](machine.md)).
- An I/O instruction waits 3.0 µs for the PS on average in the boot, the login and
  MIDAS. This work takes 5.7 s.
- The driver sees the idle loop of ITS only at a stop. Until then, the core does the
  passes of the loop, which takes time with `--pace fast` ("The time of the PS").

### The check on the board

`neoks10` records each input with its instruction count. The same record on
`ks10-core-soft` must give the same state at the same count. The logic also keeps
the PC words of the last 512 instructions, for a fault.

With `KS10_PL_MODEL=board`, the tests `small` and `its_boot` of `ks10-core-pl` run on
the board. `its_boot` compares the state with `ks10-core-soft` each
`KS10_PL_GRAIN` instructions.

### The parts

| Part | Contents | Check |
|---|---|---|
| 1, done | The limit and the I/O instructions in the core | `make cosim-core`, `make its-boot-core` |
| 2, done | The register block, the driver, `neoks10 --cpu pl` | `make cosim-pl`, `make its-boot-pl`, a proof of the registers (`make formal MODULE=pdp10_regs`) |
| 3, done | The top with the PS7 cell | `make synth`, the timing report |
| 4, done | The board | The ITS boot, the login and MIDAS, and a replay on another computer with the same state and the same output |

## Step P7

Decided on 2026-12-25 ("Points decided", 23 to 25). A table of targets, a wrong fetch
that starts again from W, and a table of return addresses.

### What the numbers say

**[measured]** 2026-12-25, in simulation, the work of `make its-boot-core` without the
idle loop of ITS, 21 million instructions. The core of step P6 needs 3.31 clocks for each
instruction. The clocks from a jump or skip to its target, more than for other
instructions:

| Cause | Instructions | Clocks for each instruction |
|---|---|---|
| A skip that skips, before a jump | 9.3 % | 0.42 |
| A conditional jump that jumps | 9.6 % | 0.41 |
| A jump to Y of its word | 23.2 % | 0.23 |
| Another jump: POPJ, with an index or an indirect address | 2.5 % | 0.13 |
| Another skip that skips | 2.4 % | 0.12 |

- Form 3 is for the first line only. In the model, it makes the loops of FORTRAN
  slower: LIN needs 2.66 clocks with form 2 and 2.77 with form 3
  (`make perf`) **[estimate]**. A table is for all lines but the fourth one.
- The simulation of a table on the same instructions: 1024 entries with a target
  in the page of the jump are right for 88 % of the jumps and skips. 512 entries give
  86 %, 2048 give 88 %, and 1024 with any target give 94 %.

### The design

- The table has 1024 entries in one block RAM: a counter of 2 bits, 10 bits of the
  address, and the low 9 bits of the target. The fetch reads it with the address of
  the instruction in the memory. So it does not depend on the page table or the mode.
- If an entry says that the instruction jumps, the next fetch is at its target in the
  same page. Only the low 9 bits of the address change.
- An entry is only a guess. X compares it with the next PC of each instruction for
  which the fetch used it, also if the word is not a jump any more.
- X writes the table. The counter goes up at a jump and down at an instruction that
  does not jump. An instruction in the ACs, an interrupt and a jump to a word
  from the memory have no entry.
- At a wrong fetch, W starts the fetch again, not X. This costs one clock more, but
  the longest path of the core goes away: from the condition in X to the address of
  the cache in the same clock.

### The return addresses

**[measured]**, the same work: 1.4 % of the instructions are POPJ. Each one cost 7 clocks
to its target.

| What predicts the target | Right |
|---|---|
| A stack of 16 return addresses that PUSHJ and POPJ count | 60 % |
| 16 return addresses, with the low 4 bits of the stack address, from PUSHJ | 78 % |
| The same, also from AOS | 86 % |

- Programs change the stack pointer themselves, for example to drop a return
  address. Then a stack that counts is wrong until it is empty. The low bits of the
  stack address have no such error.
- A subroutine uses AOS to return to the word after the next one.
- W writes the table, in the order of the program. So a wrong fetch does not change it.
- D reads it with the low bits of the AC of the POPJ. X compares the guess with the
  word from the stack. The page table gives the page, so the target comes 3
  clocks after the POPJ.
- In the core, 2.62 clocks for each instruction become 2.59. The table does not see an
  AOS or a PUSHJ that is less than 5 clocks before.

### The candidates

**[measured]** 2026-12-25. The clocks are those of the work above, without the return addresses. Each build is one
run of Vivado 2025.2.1.

| Candidate | Clocks for each instruction | Slack at 10 ns | Shortest period with 8 ns to reach |
|---|---|---|---|
| Step P6 | 3.31 | +0.06 ns | 8.75 ns |
| A: the table, start again from X | 2.57 | +0.02 ns | 9.76 ns |
| **B: the table, start again from W** | 2.62 | +0.28 ns | 9.17 ns |

B uses 180 LUTs and one RAMB36 more than the core of step P6. A has the logic of
both ways to start again, so its numbers are those of a prototype. "The timing
experiment" has the complete design of B.

### The words for D

An indirect address, an XCT and a byte instruction read a word that D needs. The next
pass started 4 clocks after the first one: X gave the word to D.

- X does nothing with the word. So D takes it at the end of M, and the next pass starts 3
  clocks after the first one. If the cache does not have the word, X gives it.
- The word goes through X in three cases: an older instruction in X makes it, XCTR
  reads it, or it is in a process table.
- ILDB and IDPB can go to the next word. X finds this one clock later, when the address
  is already on its way. The address adder in A then adds 1, as for the second word of a double word.
- **[measured]** 2026-12-25, the work of "What the numbers say": 2.59 clocks for each
  instruction become 2.53.

### The counts for an address

**[measured]** 2026-12-25, the work of "What the numbers say": D waited 0.177 clocks for each
instruction for an index register or a stack pointer.

| D waited for | Clocks for each instruction |
|---|---|
| A count: AOBJN, AOJx, SOJx, PUSH, POP, PUSHJ, POPJ | 0.11 |
| A store with an index register: its E can be an AC | 0.03 |
| MOVE, HRRx, HLRx | 0.01 |
| Other results, for example of ILDB and ADDB | 0.03 |

- The right half of a count is that of the AC plus or minus 1. A has this AC in the
  register of its address adder, if E needs no other AC. So the next instruction gets the number at the
  end of A and does not wait.
- If a skip before the count can remove only the count, D waits as before.
- A later pass of an instruction keeps the number that its first pass had in A. The AC file can still
  have the old one.
- A store with an index register can go to each AC, but nearly always goes to the memory. So D
  does not wait for its E. M compares E with the AC of the next address. If they are the same, the
  instructions after the store start again.
- 2.53 clocks for each instruction become 2.41.
- A word that MOVE, HRRx or HLRx reads could go to the address adder at the end of M. This
  gave 2.40 in a prototype. It needs a repair after a miss of the cache, so it is not in the core.

### The clears of the page table

**[measured]** 2026-12-25, the work of "What the numbers say": M waited 0.11 clocks for each
instruction, and D 0.07. Nearly all of this is refills of the page table. A read after a store to
the same word is only 0.005.

- **The comparison made too many.** `ks10-cosim` cleared the page table after each step of
  the PS and of the devices, 40 913 times. ITS cleared it 35 468 times. Now `ks10-cosim` clears it only if
  `ks10-core-soft` did. This changes the measurement, not the core: 2.41 clocks for each
  instruction become 2.32. The driver of the board always had few such clears.
- **The clears of ITS** caused 11.7 refills each, and each refill took 7.1 clocks: 0.14 clocks for
  each instruction. But ITS changes few page tables: WRUBR and LPMR clear the table also for
  another AC block or for the same user.
- **The core keeps the entries that a refill would give again.** A clear gives the executive or the
  user a new number only if one of its two page tables changed after its last new number:
  another pointer (LDBR, LPMR), a store to the table, or a write of the PS to one of its lines. A
  clear by the PS always gives new numbers.
- The result is exact: until the clear, the old entries stay in use, as on `ks10-core-soft`.
- 94 % of the refills go away. 2.32 clocks for each instruction become 2.21.

### The speed on the board in step P7

**[measured]** 2026-12-25 on the PYNQ-Z2, the loop of MacLisp of "The speed on the
board" in step P6:

| Bitstream | Clocks for each instruction | Rate in the logic | Rate with the time of the PS |
|---|---|---|---|
| Step P6 | 2.96 | 33.8 MIPS | 30.9 MIPS |
| 3290837: the table of targets | 2.70 | 37.0 MIPS | 33.3 MIPS |
| 5ce91b4: the return addresses | 2.67 | 37.5 MIPS | 33.8 MIPS |
| 92ef7bb: the words for D | 2.64 | 37.9 MIPS | 34.2 MIPS |
| c248a5b: the counts for an address | 2.54 | 39.5 MIPS | 35.3 MIPS |
| 5382766: the clears of the page table | 2.53 | 39.5 MIPS | 35.4 MIPS |

- The loop has much floating point and few jumps, so it gets less than the work of
  "What the numbers say". It also has few clears of the page table.
- An instruction in the ACs has no entry. A jump there costs 6 clocks, 5 before. The
  idle loop of ITS is such a jump. So the boot, the login and MIDAS take 5.9 s with
  `--pace fast`, 5.7 s before: most of the time of this work is the idle loop.

### The time of the PS

If the PS is slow, the core waits. Two parts of the work of the PS took more time than
necessary:

- **The transfers of the disk.** The guest memory has no CPU cache for the PS. The
  driver of the disk moved each half of a word alone: two reads, two writes and four
  calculations of the check bits for each word. Now it moves a word at once if no word
  can have wrong check bits, and a table gives the check bits.
- **The idle loop.** After a tick of the clock, the core did up to 10 000 passes of the
  idle loop before the driver saw it. Now the first start after the idle loop has at most
  256 instructions, and each next start has twice the number.

**[measured]** 2026-12-26 on the PYNQ-Z2, the bitstream of commit 9995495, `neoks10 run
--cpu pl --pace fast --mips 30`, one run each. The compile is `FILE-COMPILE` of
`COMBAT;MASTER` with the MUDDLE compiler. Its time is the difference of two runs:

| Program | Boot and login | Compile |
|---|---|---|
| Before | 10.19 s | 5.74 s |
| The transfers of the disk | 9.08 s | 4.10 s |
| The transfers and the idle loop | 4.73 s | 4.10 s |

- The compile has 99 million instructions. MUDDLE reads and writes the disk often, so it
  gets the most from the first change.
- The logic needs 2.65 s of the 4.10 s.
- First starts of 128 and 1024 instructions gave 4.80 s and 5.46 s for the boot and the
  login.

## Points decided

Design decisions of 2026-12-25:

1. The core has 6 stages: F D A M X W. Reason: "The shape".
2. Floating point runs in the logic, single and double precision. Reason: in a small program of MacLisp, 1.2 % of
   the instructions are floating point ([`perf-model.md`](perf-model.md),
   "The instruction mix"). At 10 µs for each one on the PS, they add 12
   clocks to each instruction **[estimate]**, and the program runs at about
   one sixth of the speed.
3. In each implementation-defined case, the core takes the choice of
   `ks10-core-soft`.
4. A page fail of MOVNM saves the old flags, as `ks10-core-soft` does.
   Reason: this is level A of [`conformance.md`](conformance.md) for a page
   fail at E, and W changes the flags last. The microcode saves the new
   flags ([`emulator.md`](emulator.md), "Open items").
5. The core counts the wall clock. In a comparison, the core gives the
   instruction of each event, and `ks10-core-soft` follows.
6. Step P3 starts with form 1 of "Waits and bypasses".
7. The division between the logic and the PS is that of "Logic or PS". Page
   fails, one-proceed and interrupts with a vector run on the PS.
8. A refill of the page table is alone, and does not write an age bit that is
   0 already.
9. The instructions that change the executive state are serial.
10. An interrupt does not divide a BLT before step P6.
11. The I/O instructions use the full stop in step P4, and the short stop from
    step P6.
12. Step P4 has four parts, in the order of "Step P4".
13. A cache miss waits until the write queue is empty and each write has its
    answer. Reason: it costs 0.5 to 0.8 % of the clocks **[estimate]**, and
    the order of a read after a write needs no compare of addresses.
14. The write queue has 16 words.
15. After a miss, the core goes on at the first word of the line.
16. The cache stays at 16 Ki words. Reason: 32 Ki words make the core 2 to 3 %
    faster **[estimate]**, but take about half of the block RAM of the chip and
    make the wires of the longest path longer.
17. The PS does an instruction that reads a word with an ECC error.
18. Forms 3 and 4 of "Waits and bypasses" come after ITS runs on the board
    (step P6). Reason: they change only the time.
19. An I/O instruction waits in X for the word of the PS. The registers of the
    devices stay on the PS. Reason: registers in the logic make the core at most
    7 % faster.
20. The requests of the devices change only at an instruction boundary where the
    core is stopped or waits. Reason: the logic needs no event at any time, and
    each event has an instruction count. The longest BLT, 256 Ki words, delays an
    interrupt by about 5 ms. This ends the question of point 10.
21. The core is stopped while the PS does the work of a device. Reason: it costs
    about 3 %. A measurement can change this.
22. The check of a run on the board is a record and its replay on
    `ks10-core-soft`.
23. Form 4 without form 3. Reason: form 3 is only for a jump after a skip, and it
    makes some loops slower **[estimate]**. The table is for all jumps and skips
    with a target in their page.
24. A wrong fetch starts again from W. Reason: it costs 2 % of the clocks, and the
    longest path of the core goes away.
25. POPJ takes its target from a table with the low bits of the stack address, not from
    a stack that counts. Reason: it is right more often, and a wrong fetch does not
    damage it.
