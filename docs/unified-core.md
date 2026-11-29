# One processor in software

State (2026-11-29): a proposal, under discussion. The section "Points
decided" lists the design decisions of 2026-11-29; the rest is not
decided yet. Today the project has two processors in software:
`ks10-core-soft` and the microcode-level model `ks10-core-uop`
([`emulator.md`](emulator.md), "Processor model";
[`microcode-model.md`](microcode-model.md)).

This document proposes one processor: the microcode-level model, with a
fast path that runs simple instructions without the microcode. The parts
that need the microcode (paging, page fails, interrupts, I/O, EXTEND)
run the microcode, as today.

## The problem

- Each function of the machine is made twice: in `ks10-core-soft` and in
  the model. Examples: the ECC of the memory, the checkpoints, the masks
  of [`impldef.md`](impldef.md), the replay from one processor on the
  other.
- `ks10-core-soft` has no microcycles, so it cannot count the time of
  [`time.md`](time.md). Its time base and that of the model would then
  differ.
- `ks10-core-soft` differs from the microcode by design (decision 23 of
  [`emulator.md`](emulator.md#design-decisions), 2026-11-28). Each
  difference is a case of [`impldef.md`](impldef.md). The core in the PL
  follows the microcode, so `ks10-core-soft` is not a reference for it.
- The model alone is exact but slow: 20 to 22 s for the boot of ITS to
  the listing of `SYS;`, with the idle passes at once **[measured]**
  ([`microcode-model.md`](microcode-model.md), "Tests of the model",
  `its_boot.rs`).
- Software emulators of the PDP-10 exist (SIMH, KLH10). The project needs
  an exact one, which the PL can replay on.

## Proposal

### Two modes of one processor

| Mode | What runs | Use |
|---|---|---|
| Reference | The microcode, each microcycle (the model of today) | The co-simulation with the PL, the replay of a run of the PL, the diagnostics |
| Fast | The fast path for an instruction that it covers; the microcode for the others | Daily use in software, long tests |

A run can change mode at an instruction boundary. A replay of a run of
the PL runs in the reference mode, or in the fast mode where the fast
path is exact (below).

### What "exact" means for the fast path

At the end of the `SPEC/NICOND` word of an instruction, the fast path
must leave each part of the state that the microcode can read later
with the value that the microcode leaves:

- The ACs and the other words of the RAM file that the microcode keeps
  across instructions (the workspace).
- The 2901 registers that keep a value across instructions. In the ITS
  microcode, the table "2901 REGISTER USAGE" of `ks10` names constants
  (MAG, ONE, MASK), state (PC, HR, EBR, UBR, FLG, PI) and temporaries (AR,
  ARX, BR, BRX, T0, T1) **[microcode]**. The table is a comment; the
  analysis below gives the real list.
- The program flags, VMA and its flags, the cycle type, MB, SC, FE, the
  APR, PI, the cache directory, the cache data in the RAM file (1000 to
  1777) and the page table.
- Main memory, and the counts: instructions, microcycles, ticks.

A part that each instruction writes before it reads it (for example a
2901 register that the microcode uses as a temporary) is "dead" at the
boundary, and the fast path can leave it as it is. A program over the
assembly of the microcode finds the live parts: a data-flow analysis
from the dispatch of `NICOND` over all paths **[estimate]** (basis: the
control RAM is in `ucode.rs` and in the memory files of `make gen`).
The list depends on the microcode version: the ITS and the DEC
microcode differ.

### The time of a fast instruction

The time of [`time.md`](time.md) needs the microcycles and the ticks of
the path of the microcode. For a simple instruction, the path depends
only on a few conditions: the opcode, the AC reference of E, the
indirect and index bits, a cache hit, and the result of a test (for
example a skip). The fast path keeps a table:

- The key: the microcode version, the opcode and these conditions.
- The value: the microcycles, the ticks and the memory cycles of that
  path, as the microcode ran it once.

If the table has no entry for the key, the instruction runs in the
microcode, and the run fills the entry. So the fast path does not guess
a time.

### The cache and the page table

The fast path changes the cache directory, the cache data and the page
table as the microcode and the hardware do. It calls the functions of
the model (`write_cache_dir`, the translation through the page table)
in place of a second copy. If the page table has no valid entry for E,
or the reference fails, the instruction runs in the microcode from its
start: the fast path checks all conditions before it changes the state.

### When the fast path does not run

- An interrupt request is pending, or the 1 ms clock or a device event
  comes before the end of the instruction (the time of the table).
- A trap flag or the one-proceed flag is set, or the console has a
  request.
- The instruction is not in the list of the fast path, or the microcode
  version has no checked list.

### Checks

- **Shadow mode.** A test runs each instruction in both forms from the
  same state, and compares the live state and memory at the boundary.
  A difference stops the run. The single-instruction cases, the DEC
  diagnostics and the ITS boot run in this mode.
- **Replay.** A record of the fast mode replays in the reference mode
  with the same output and the same counts.
- The instruction tests of `ks10-core-soft` against SIMH and KLH10
  (`make check`, the differential run) run against the fast mode.

### What happens to `ks10-core-soft`

- Its code for the instructions becomes the fast path, where it gives the
  results of the microcode. The cases of [`impldef.md`](impldef.md)
  where it follows the PRM in place of the microcode (for example
  `trap-flags-clear`, `dmovn-carry`, `dmul-carry`) change to follow the
  microcode. This reverses decision 24 of
  [`emulator.md`](emulator.md#design-decisions) for the fast path:
  the one processor follows the microcode.
- Its own page table, trap cycle, 1 ms clock and halt status block go
  away: the microcode does these.
- `neoks10 --cpu soft` becomes the fast mode.

## Open questions

1. The speed of the fast mode. It depends on the share of the
   instructions that the fast path covers, and on the cost of the
   checks. No instruction mix of the ITS boot is recorded yet. Part A of
   [`mem-path-experiment.md`](mem-path-experiment.md) records the memory
   accesses of each instruction, not the opcodes.
2. The first list of instructions: moves, half words, the boolean
   functions, ADD and SUB, AOS, SOS, the jumps and skips, the tests.
   PUSH, POP and PUSHJ set the overflow of the stack pointer; the byte
   instructions use the first-part-done flag; both may come later.
3. The live state at the boundary: the data-flow analysis is a new tool
   (`spec/` or `tb/`), with its own tests.
4. The idle passes of `Machine::step_idle` and the fast path: both
   change the counts by tables or by the passes; they must agree.

## Points decided

Design decisions of 2026-11-29:

1. The work waits until the core in the PL runs ITS
   ([`pl-core.md`](pl-core.md), "Plan"). The PL needs only the reference
   mode. Until then, `ks10-core-soft` gets no new functions, and it keeps
   the instruction count as its time. The record of this decision is
   decision 29 of [`emulator.md`](emulator.md), "Design decisions".
2. With the one processor, the cases of [`impldef.md`](impldef.md) in
   which `ks10-core-soft` follows the PRM change to follow the microcode.
