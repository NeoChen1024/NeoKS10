# Conformance

This document gives what a processor of this project must do to be a
correct KS10 for ITS. It has three levels. The microcode-level model runs
the ITS microcode on the KS10 data path, so it follows the microcode in
all three levels. The pipelined core has its own design and follows levels
A and B only.

## The behaviour of the KS10

No two sources agree fully about the KS10. The microcode with the
schematics, the PRM, SIMH, KLH10 and KS10FPGA each differ in some cases
([`discrepancies.md`](discrepancies.md)). Real machines can also differ:
the modules have revisions, and the microcode has versions. Thus the
behaviour of the KS10 is not one fixed thing.

DEC defined two parts of the behaviour: what the PRM states, and what the
DEC diagnostics check. Outside these two parts, the behaviour is
implementation-defined. For the microcode-level model, this project uses
one configuration of the machine ([`architecture.md`](architecture.md),
"Target").

## Level A: exact at each instruction boundary

A processor must agree exactly at each instruction boundary in these
cases:

- Results and flags that the PRM defines.
- Each behaviour that ITS relies on: ITS paging and the page fail word,
  traps, interrupts, the I/O instructions, one-proceed (its.15,
  `.SET/1PROC=1`) **[microcode]**, and `XCTR` (ksdefs, opcode 103)
  **[its]**.
- The values that the DEC diagnostics check
  ([`verification.md`](verification.md), "Diagnostics", lists the
  diagnostics that apply).
- Self-modifying code, and instructions that run in the ACs.
- The order of a page failure and a change of the flags that a program can
  see. At AREAD, before the instruction runs, the microcode checks the
  reference to E as the DROM fields READ, TEST and WRITE give
  **[microcode]** (ks10.47, the fields `READ`, `TEST` and `WRITE`, the
  macro `AREAD`). So a page failure comes before a change of the flags
  ([`emulator.md`](emulator.md), "Processor model").
- Indirect chains and `XCT` chains that an interrupt stops. An interrupt
  request makes the next virtual read of the chain page-fail, and the page
  fail routine takes the interrupt **[manual]** (M8621-0-DPM6 rev C, E9)
  **[microcode]** (itspag, `PAGE-FAIL`, `PF-INT`). The instruction starts
  again after the interrupt.

FDV with normalized operands is level A. It stays an open case until a
source decides it ([`impldef.md`](impldef.md), `fdv-quotient`).

## Level B: implementation-defined

The cases of level B are in [`impldef.md`](impldef.md) (the data in
`spec/impldef.toml`). Each core selects one behaviour for each case, and
the table records the selection. The table also has the cases in which a
reference emulator differs from level A, because the masks of the
differential runs come from it. Those cases have level A in the table.

## Open cases

A case with the level open is not classified yet (`spec/impldef.toml`).
The table records the choice of each core in it. The microcode-level model
follows the microcode, as in each level. When a source classifies the case, it
gets level A, or level B with the evidence that "Rules for the levels"
gives.

## Level C: not kept

A processor does not have to keep these:

- The internal state of the microcode: the temporaries in the halt status
  block (`inout.50`, DUMP: AR, ARX, BR, BRX, FLG, T0, VMA) **[microcode]**.
  Their values come from the microcode steps before the halt. The 8080 reads only
  words 0 and 1 after a halt (`cmds.m80`, `HLTCM`, `SMVER`) **[its]**.
  `emu/ks10-core-soft` writes 0 into them.
- The instruction times.
- The microcode step at which a long instruction takes an interrupt. For
  example, BLT stops in `CLEANUP AND TRAP` **[microcode]** (itspag,
  `PF-INT`).
- The work that an instruction keeps after a page failure inside it, if
  the instruction starts again with a correct result. For example,
  `emu/ks10-core-soft` sets the ACs of EXTEND back to their start values;
  the microcode keeps the work **[microcode]** (`extend.4`, "PAGE FAIL
  CLEANUP").

The state that an interrupted instruction leaves must be a correct state
for its restart.

## Rules for the levels

- A move of a behaviour from level A to level B or C needs evidence: the
  PRM does not define the behaviour, and no DEC diagnostic checks it. A
  case of level B gives this evidence in `level_b`.
- The flag cases of the design decision of 2026-11-28 against this rule:
  - `trap-flags-clear` and `dmul-carry` meet it, and have level B.
  - `ash-trap-last-step` and `dmul-trap-old-overflow` do not: the PRM
    defines them (PRM 1982, p. 2-41 and p. 2-78). They have level A. By
    the order of the sources, `ks10-core-soft` follows the microcode in
    them (design decision 2026-11-28).
  - `dmovn-carry` is not checked against the rule yet.
- **No copy of an accident** (design decision 2026-12-25). Some results of
  the KS10 come only from the contents of its registers, for example the last
  bit of a truncated product. If no DEC diagnostic and no known program
  depends on such a result, the project uses the rule of the PRM or of the
  arithmetic. The case has level B, and the table records the difference:
  `float-negative-unrounded` and `float-unnormalized`.
- If the PRM and a KS10 source differ in a case of level A, the order of
  the sources decides the behaviour of the KS10
  ([`AGENTS.md`](../AGENTS.md), "Sources of truth"). Each core follows
  it. A reference emulator that follows the PRM gets a mask in its run.
- `ks10-core-uop` separates a question of the contract from an error of
  the pipelined core: it runs the same instructions on the microcode.
- A memory error comes only from an injection, from the force check
  bits of the guest, or from a fault of the hardware
  ([`memory-word.md`](memory-word.md)). Each core gives the effects of
  the KS10 for an injected error, at level A. An event that no injection
  made is a fault, not a behaviour.

## Comparisons

- `ks10-core-soft` is the reference of the pipelined core. The two are
  compared at each instruction, by this contract. The core gives the
  instruction at which it takes each interrupt and device event, and
  `ks10-core-soft` takes the event at the same instruction.
- `ks10-core-uop` and `ks10-core-soft` are compared at each instruction.
  Each difference between them is a case of level B in
  [`impldef.md`](impldef.md), an item of level C, or an error of one of
  the two.
- The masks of each comparison come from `spec/impldef.toml` through a
  generator (`pdp10::impldef`). A mask written by hand is not permitted
  ([`verification.md`](verification.md), "Masks of the differential
  runs").

## A test on a real KS10

This is a plan; the program does not exist yet.

- One guest program runs the program of each processor case of
  [`impldef.md`](impldef.md). It prints the name of the case and the
  words that differ (ACs, the flags from `JSP`, memory) on the CTY, in
  octal.
- It needs no device other than the CTY. The cases that need paging set
  up the ITS page tables themselves.
- A report records the microcode version (APRID) and the revision of each
  module of the machine. Two machines with different results are both
  valid data. Each result goes into the table: a case gets the state
  `confirmed`, with the machine and the revisions.
