# Performance model of the pipelined core

State (2026-12-25): step P1 of the plan ([`architecture.md`](architecture.md),
"Steps of the pipelined core") is done. This document gives the method, the
assumptions and the results. The section "Proposals for step P2" is not
decided.

`emu/ks10-perf` runs a workload of ITS on `ks10-core-soft`. It gives each
executed instruction to a model of each candidate pipeline. A candidate is
a set of functions, for example a bypass, on a shape of 5 to 8 stages. The
result is the number of clocks for each instruction (CPI), divided into its
causes. `make perf KS10_ITS_DISK=<rp0.dsk>` prints the report in about 65 s.

## Method

**The workload** is that of `make mips`: ITS boots from the disk, a user
logs in, and MIDAS assembles STINK. Then MacLisp adds the sines of the
square roots of 1 to 1024. At the end, the FORTRAN compiler F40 of the
image compiles four numeric programs of `tests/perf/`, and they run:

| Program | Function |
|---|---|
| `lin.f4` | 40 linear equations, Gauss elimination, single precision |
| `dlin.f4` | The same in double precision |
| `fft.f4` | The Fourier transform of 512 points, and back |
| `orbit.f4` | An orbit with 1500 steps of the Runge-Kutta method |

The programs come through TECO on the CTY, so they need no tape. Each one
tests its result. The report has seven parts: the boot to the login, the
assembly, MacLisp with its start, and each numeric program without its
compilation. The passes of the idle loop are not in the counts.

**The trace** (`trace.rs`) has these data for each instruction:

- the address of the fetch;
- the ACs that the address calculation and the execution read, and the ACs
  that the instruction writes;
- each reference to main memory;
- the next PC.

An XCT and the instruction that it executes are two instructions. An
interrupt, a trap or a page fail is one instruction of the class Exception.

**The pipeline** (`pipe.rs`) is in order. It starts at most one instruction
in each clock, or two in the candidates of "Two instructions in each
clock". An instruction that must wait does so in D. The stages are:

| Stage | Work |
|---|---|
| F | The fetch from the cache |
| D | The decode, and the read of the ACs |
| A | The address: Y plus the index register |
| T | The page table |
| M | The read of the operand from the cache |
| X | The execution. A skip or a conditional jump is known at its end |
| W | The write of the AC |

The shape of 6 stages does T in A. The shape of 5 stages does A and T in D.
The shape of 8 stages has two stages F.

## Assumptions

Each of these values is an input of the model, not a result:

| Value | Clocks | Basis |
|---|---|---|
| A miss of the cache | 22 | The median read latency with random addresses at 100 MHz ([`mem-path-experiment.md`](mem-path-experiment.md), B4). The pipeline stops until the word is there |
| A write from the queue to the memory | 2 | One port accepts about 57 million writes in each second (M2b). The queue has 16 words |
| A refill of the page table | 10 | None: no design exists |
| IMUL, MUL | 4 | None. A multiplier of DSP slices with 4 registers |
| IDIV, DIV | 38 | None. A divider with 1 bit in each clock |
| FAD, FMP, FDV | 5, 6, 31 | None |
| An I/O cycle that the PS answers | 160 | 1.1 to 1.6 µs of register time for a stop of the archived core ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Stop cost") |

- These clocks of the long functions are from before the design. [`core.md`](core.md),
  "The floating point unit", has those of the logic.
- The cache has 16 Ki words, lines of 8 words and 2 ways, for the fetch and
  the data together. A fetch and a data reference can use it in one clock.
- The clock is 100 MHz for each shape. No synthesis shows that a shape can
  reach it. A shape with fewer stages has more logic in each stage.
- The page table is the table of `ks10-core-soft`: 512 entries, which user
  and executive mode share.

## Checks

**[measured]** 2026-12-25, `make perf`:

- The boot and MIDAS have 141 760 364 instructions, with 118 516 885 in the
  idle loop. The sum is the sum of the record of `make mips` for `ks10-core-soft`:
  23 384 751 and 118 375 613
  ([`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md),
  "Step R2b"). `make mips` counts some passes of the idle loop as
  instructions.
- The decoder of the model (`operands.rs`) takes the operands from
  `spec/instructions.toml` and the PRM. The processor gives the ACs that
  change and its memory references. The two agree in each of the
  25 048 659 instructions compared. `make perf` fails if they differ.
- The boot has 0.40 reads and 0.16 writes for each instruction. Part A of
  [`mem-path-experiment.md`](mem-path-experiment.md) has 0.41 and 0.19 on
  the microcode-level model. Its counts also have the reads and writes of
  the refills of the page table, 0.02 of each.
- MacLisp prints −52.214211. A calculation with double precision outside the
  emulator gives −52.2142107.
- The unit tests of `pipe.rs` compare the clock of each instruction of short
  programs with values made by hand from the diagram of the stages.

## The instruction mix

**[measured]** 2026-12-25, `make perf`:

| Quantity | Boot | MIDAS | MacLisp |
|---|---|---|---|
| Instructions | 19 343 685 | 4 503 305 | 1 821 561 |
| Skips that skip, and do not skip | 17.5 %, 20.7 % | 17.2 %, 9.3 % | 13.9 %, 7.0 % |
| A jump after the skip, in these two cases | 9.2 %, 7.5 % | 9.9 %, 4.5 % | 9.8 %, 3.8 % |
| Conditional jumps that jump, and do not jump | 8.0 %, 3.8 % | 3.4 %, 0.7 % | 2.8 %, 4.6 % |
| Jumps with the target in the word | 12.6 % | 11.5 % | 10.3 % |
| POPJ | 0.8 % | 4.3 % | 3.4 % |
| Instructions with an index register | 23.4 % | 17.6 % | 33.3 % |
| The instruction before writes an AC of the address | 6.5 % | 7.7 % | 14.0 % |
| Misses of the cache for each instruction | 0.0100 | 0.0072 | 0.0058 |
| Refills of the page table for each instruction | 0.0194 | 0.0156 | 0.0199 |
| Floating point | 0.001 % | 0.000 % | 1.211 % |
| I/O cycles | 0.287 % | 0.039 % | 0.084 % |
| Instructions in the ACs, outside the idle loop | 0.0 % | 0.0 % | 6.7 % |

- Skips and jumps are 64 % of the instructions of the boot, and 48 % of
  those of MIDAS.
- The programs differ much. MacLisp has 1000 times more floating point than
  the boot, more code in the ACs, and twice the dependencies of the address.
  So one program does not show that an instruction is rare. MacLisp also
  interprets this loop: a compiled numeric program has more floating point
  ("The numeric programs").
- EXTEND, the double-precision floating point, DMUL and DDIV occur 2 times
  in the three parts.

### The numeric programs

**[measured]** 2026-12-25, `make perf`; the last rows are **[estimate]**,
candidate h with 6 stages of "Results":

| Quantity | LIN | DLIN | FFT | ORBIT |
|---|---|---|---|---|
| Instructions | 412 484 | 521 943 | 462 574 | 809 193 |
| Floating point, single precision, with FSC | 13.2 % | 0.9 % | 17.9 % | 25.0 % |
| Floating point, double precision | 0 | 9.5 % | 0 | 0 |
| Multiplications | 5.6 % | 4.4 % | 6.9 % | 10.3 % |
| Divisions | 0.6 % | 0.5 % | 0.4 % | 3.7 % |
| FSC | 0.8 % | 0.6 % | 1.1 % | 3.0 % |
| IMUL, for the subscripts | 7.4 % | 5.8 % | 0.4 % | 0.0 % |
| DMOVE, DMOVEM, DMOVNM | 0 | 11.8 % | 0 | 0 |
| CPI | 2.56 | 1.88 | 2.63 | 3.42 |
| Of it, execution clocks and references after the first | 1.14 | 0.50 | 1.18 | 2.10 |
| MIPS | 39.1 | 53.3 | 38.1 | 29.2 |
| MIPS, if the PS runs the double precision in 160 clocks for each instruction | 38.9 | 5.8 | 37.9 | 29.1 |

- The CPI of DLIN has no time for the double-precision instructions, so its
  MIPS value is an upper limit. With the clocks of the floating point unit
  ([`core.md`](core.md)), they add 0.9 clocks: about 36 MIPS **[estimate]**.
- F40 uses DFAD, DFSB, DFMP, DFDV, DMOVE and DMOVNM. So the double precision
  in the logic can make such a program up to 9 times faster.
- In LIN, FFT and ORBIT, the execution clocks are the largest part of the
  CPI. In ORBIT, the divisions are 3.7 % of the instructions. With 31 clocks
  each, they cost 1.1 clocks for each instruction. IMUL costs 0.2 clocks in
  LIN.
- F40 and its library also use the instructions without rounding: FAD, FSB,
  FMP and FDV are 12 % of the single-precision operations without FSC.
- The output routine of the library uses DFN for a negative number. The KS10
  does not have DFN, so the programs print no negative number.

## Results

**[estimate]** 2026-12-25, `make perf`: the CPI of the model with the
assumptions above. MIPS is at 100 MHz, with the time of the I/O cycles.

| Candidate | Stages | CPI, boot | CPI, MIDAS | MIPS, boot | MIPS, MIDAS |
|---|---|---|---|---|---|
| a: no bypass, wait at each branch | 7 | 4.88 | 4.31 | 18.7 | 22.9 |
| b: a with the bypass | 7 | 4.73 | 4.06 | 19.3 | 24.3 |
| c: b, the fetch continues with PC+1 | 7 | 3.18 | 3.28 | 27.5 | 29.9 |
| d: c, the fetch goes past a jump after a skip | 7 | 3.04 | 3.02 | 28.6 | 32.5 |
| e: d, backward jumps and a return stack | 7 | 2.91 | 2.86 | 29.7 | 34.3 |
| f: e with a table of 1024 targets | 7 | 2.39 | 2.48 | 35.1 | 39.4 |
| g: e with early results for the address | 7 | 2.88 | 2.74 | 30.0 | 35.6 |
| h: f with early results for the address | 7 | 2.33 | 2.32 | 35.8 | 41.9 |
| i: h, a write does not stop a read | 7 | 2.23 | 2.23 | 37.3 | 43.6 |
| c with early results: the core of step P6 | 6 | 2.87 | 2.85 | 30.0 | 34.3 |
| d with early results | 6 | 2.75 | 2.65 | 31.2 | 36.9 |
| g | 6 | 2.63 | 2.52 | 32.4 | 38.7 |
| g | 5 | 2.48 | 2.40 | 34.0 | 40.7 |
| h | 8 | 2.37 | 2.37 | 35.3 | 41.1 |
| h | 6 | 2.16 | 2.13 | 38.2 | 45.6 |
| h | 5 | 2.09 | 2.05 | 39.2 | 47.3 |

The clocks of three candidates for each cause, MIDAS:

| Cause | a, 7 stages | g, 6 stages | h, 6 stages |
|---|---|---|---|
| One clock for each instruction | 1.00 | 1.00 | 1.00 |
| The change of the PC | 1.98 | 0.64 | 0.25 |
| The wait for an address AC | 0.30 | 0.08 | 0.08 |
| The wait for another AC or a store | 0.17 | 0.00 | 0.00 |
| More references or execution clocks than 1 | 0.52 | 0.46 | 0.46 |
| Misses | 0.16 | 0.16 | 0.16 |
| Refills of the page table | 0.16 | 0.16 | 0.16 |
| The write queue is full | 0.03 | 0.03 | 0.03 |

- MacLisp gives 4.18 for a (7 stages), and 2.51 for g and 2.15 for h with 6
  stages. These are near the values of MIDAS. The floating point runs in the logic here.
- Each candidate is above the goal of 4.5 MIPS
  ([`architecture.md`](architecture.md), "Plan"), also the simplest one.
- The change of the PC is the largest cause. The bypass alone gives only 3
  to 6 %. The fetch of PC+1 gives 19 to 33 %.
- Each stage before X costs clocks at each wrong fetch. With the table, 7
  stages need 12 to 13 % more clocks than 5 stages. So the shape of 7 stages
  is faster only if its clock is more than 13 % faster.
- The refills cost as much as the misses, with the assumption of 10 clocks.

## Two instructions in each clock

**[estimate]** 2026-12-25, `make perf`. These candidates start two
instructions in one clock (a pair) under these conditions:

- The second instruction does not need a result of the first one.
- Each of the two has one clock of work.
- The first one does not change the PC. A skip can be the first one.
- Neither is an XCT, a UUO, an I/O instruction or a change of the mode.

All rows have 6 stages and the functions of candidate h. "2 ports" is a
cache that does two references in each clock. The first two rows have no
pairs. The second one is the base of the comparison for 2 ports: a write
does not stop a read. The speed is the inverse of the CPI, without the time
of the I/O cycles.

| Candidate | CPI, boot | CPI, MIDAS | Second place used, boot | MIDAS | Speed against the base |
|---|---|---|---|---|---|
| h | 2.16 | 2.13 | — | — | — |
| h, a write does not stop a read | 2.05 | 2.04 | — | — | 1 |
| Pairs, 1 port, at even addresses only | 2.03 | 2.03 | 12 % | 9 % | 1.01, 1.00 |
| Pairs, 1 port | 1.94 | 1.99 | 21 % | 14 % | 1.06, 1.03 |
| Pairs, 2 ports | 1.79 | 1.83 | 26 % | 20 % | 1.15, 1.11 |
| Pairs, 2 ports, also over a skip | 1.72 | 1.78 | 33 % | 25 % | 1.20, 1.14 |

"Second place used" is the share of the instructions that are the second
one of a pair. "Over a skip" means: if the table predicts that a skip skips,
the skip and the instruction at PC+2 are a pair. The fetch then gives at
least 3 words in each clock.

Why the second place is empty, with 2 ports, in % of the instructions:

| Reason | Boot | MIDAS | Boot, over a skip | MIDAS, over a skip |
|---|---|---|---|---|
| The first instruction changes the PC | 25.6 | 26.9 | 9.1 | 12.1 |
| The first instruction has more work, or is serial | 7.0 | 10.2 | 7.1 | 10.3 |
| The second one waits for an AC of its execution | 8.6 | 12.9 | 8.1 | 13.6 |
| The second one waits for an AC of its address | 1.9 | 5.0 | 2.2 | 5.1 |
| Another reason | 5.0 | 5.0 | 7.2 | 8.0 |

- The changes of the PC are the largest limit, more than the dependencies.
  The pair over a skip removes more than half of it.
- A pair needs the table of targets, two references in each clock and a
  fetch of more than two words. With one port and a fetch of even pairs,
  the gain is at most about 1 %.
- At 1.78 clocks for each instruction, 1.03 clocks are not the start of
  instructions: the work, the wrong fetches, the misses and the refills.
  Pairs do not change them. Their reduction also helps a core without
  pairs. So it comes first.

## Limits

- Three programs, on one machine configuration. None of them is a numeric
  program that a compiler made.
- `ks10-core-soft` has one tick of the 1 ms clock in 1000 instructions. A
  core of 40 MIPS has one in 40 000. So the counts have too many clock
  interrupts.
- The writes of the devices to the memory remove lines of the cache, but do
  not use its port.
- The model stops the pipeline for each miss, multiplication and division.

## Proposals for step P2

These points are not decided:

1. The first form is simple: candidate a, or b with the bypass. The
   estimate is 19 to 24 MIPS. The other functions come later, each one with
   its comparison.
2. The interface of the fetch permits a prediction from the start. This is
   the function with the largest gain.
3. A timing experiment decides the number of stages, before the other
   logic. It is done: [`core.md`](core.md), "The timing experiment",
   proposes 6 stages.
4. The refill of the page table is fast. ITS clears the table often, and
   this causes nearly all of the refills ([`core.md`](core.md), "Memory").
   A table for each mode or more ways do not help.
5. The design keeps two instructions in each clock possible:
   - The fetch gives a segment of 4 words of a line into a buffer, not one
     word.
   - The 16 ACs of the current block are in a form that can get more ports.
   - The record for the comparison can have two instructions in one clock.
   - Each instruction has a class for the rules of the pairs, from
     `spec/instructions.toml`.
