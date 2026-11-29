# Microcode-level model

`emu/ks10-core-uop` is a model of the KS10 at the level of the microcode. A
model of the data path runs the microcode that the ITS build assembles.
If the sources disagree about an instruction, this model decides
(AGENTS.md, "Sources of truth"). It is also the model that the logic in
`rtl/` is compared with ([`architecture.md`](architecture.md)).

The work has three stages:

1. The data path and the microsequencer on a flat memory, without paging
   and I/O. Random instructions compare it with `emu/ks10-core-soft`.
2. ITS paging, the I/O cycles to the devices of `emu/ks10-machine`, interrupts,
   page fail. Then the diagnostics and an ITS boot.
3. For tests only: a model of the 8080 runs the real console program,
   and records the effects that the high-level console must give
   ([`console-interface.md`](console-interface.md)).

## The microcode of the ITS build

The ITS build assembles the microcode with MICRO: `KSHACK; MCR 262` from
`its`, `ks10`, `simple`, `flt`, `extend`, `inout`, `itspag` and `pagef`
**[its]** (`build/ks10/processor.tcl` of the ITS tree). MICRO writes two
files:

- The listing `KSHACK; MCR 262`. A line `U aaaa, ...` gives a control RAM
  word: the address and 108 bits in nine groups of four octal digits. A
  line `D aaaa, ...` gives a dispatch ROM word, 36 bits **[microcode]**.
- The RAM file `KSHACK; MCR RAM`. The build copies it to `.; RAM RAM`, and
  `KSFEDR` puts it into the file system of the 8080 on the disk.

### The assembler

`spec/micro.py` assembles the eight files as MICRO does **[microcode]**
(`micro.117` of the ITS tree). It follows the rules of MICRO for the
constructs that these files use:

- The tokens and the state table: `TOKEN`, `ITEM`, `STDISP`.
- The macros with their arguments: `BEGMAC`, `GETCHM`.
- The fields, the symbols and their order: `SRCFLD`, `SRCSY1`. A name
  has at most 19 characters (`TOK3`). The list order is a signed compare
  of the packed 7-bit text, so names that start with a letter come before
  `#`.
- The defaults `D`, `F` and `+` of a field, in the order of the field
  list: `DEFALT`.
- A field can overlap fields that are set if the common bits agree:
  `BITS1`. `SHSTYLE` in `SPEC` needs this.
- The addresses: three rounds over the location table for the absolute
  addresses, the blocks `=pattern` and the other words: `ASGPCS`,
  `FREWRD`.
- The conditionals and the switches: `.IF`, `.IFNOT`, `.ENDIF`,
  `.DEFAULT`, `.SET`.

A construct that the files do not use is an error. The generator
`spec/gen_microcode.py` writes the words and the symbols of the fields
into `emu/ks10-core-uop/src/ucode.rs`.

**Check of the assembler [measured]** 2026-11-28:

- With the listing of the ITS build of 2026-11-26 (`make microcode`),
  everything agrees. These are the 1980 (decimal) U words and the 512 D
  words, with their addresses and lines. They are also the fields and the
  symbols of the cross reference, in their order and with the line of
  each definition.
- With the listing of 1987 in KS10FPGA (`microcode/ITS/mcr.262`, commit
  5090e7a1), the words and the cross reference agree. The line numbers
  differ: `simple` now has two more comment lines before `BLTX`.
  `spec/test_micro.py` makes this comparison.
- The RAM file made from `ucode.rs` with the layout of `.RAMFILE` has the
  SHA-256 of the RAM file on the disk
  (`emu/ks10-core-uop/tests/ram_file.rs`).

Before the `BITS1` rule was correct, three words differed from the
listing. A changed word in the listing gives one difference.

### The control RAM

The control RAM has 4000 words of 96 bits **[manual]** (EK-OKS10-TM-002,
section 5.4.3, page 5-40: bits 0 to 35 on the CRA board, 36 to 95 on the
CRM board). These are the bit numbers of the hardware, not of MICRO.
The 8080 loads it from the RAM file before it starts the microcode
**[its]** (`cmds.m80`: MICROP, DMEM2CRAM, NEXTCR):

1. The home block, then the page of file pointers. Pointer word 2 gives
   the first page of the RAM file.
2. Each control RAM word takes three memory words. The loader stops at
   address 4000. The RAM file thus has 3 × 4000 = 14000 words (octal):
   12 (decimal) pages of 1000 words.
3. The pages after the first come from the next sectors: the transfer
   list `QXFR` (`dr.m80`) sets no disk address.

`ks10_machine::boot::read_microcode` does these steps on the emulated RH11 and
RP06.

Design decision 2026-11-28: the model decodes each word when it enters
the control RAM (`Decoded` in `machine.rs`, at the start and at each
`cram_write`). A microcycle reads the decoded values, such as `SPEC`
with its groups and the bits of `NUM`, in place of the fields. The
decoded values are the same information as the fields. **[measured]**
2026-11-28, the test `its_boot` of `ks10-core-uop` alone, release: 108.9 s
before, 96.5 s after, with the same counts of instructions,
microcycles and cache hits.

`.RAMFILE` in `ks10` gives the layout of an entry **[microcode]**: 108
bits, the listed fields from left to right, two parity bits and two pads
(MICRO, `$RAMFL` and `RAMFL4`). The generator `spec/gen_microcode.py`
takes this layout and the field definitions from the assembly of
`spec/micro.py` and writes them into `emu/ks10-core-uop/src/fields.rs`.

**Parity.** The parity bit of `ODD PARITY<ranges>` is the XOR of the given
bits of the RAM file entry **[microcode]** (MICRO, `PNTB91`). With the
parity bit, each range set has an even number of ones. This agrees with
the comment of `.RAMFILE` ("Parity is even parity"). `EVEN PARITY` gives
the complement. The ranges are bits of the RAM file entry, not of the
microword.

**Check of the RAM file [measured]** 2026-11-28 (`make microcode`, test
`emu/ks10-core-uop/tests/ram_file.rs`). The RAM file was read from `rp0.dsk` of
the ITS build of 2026-11-26 as the 8080 reads it:

- All 4000 entries have the right parity bits and zero pads.
- The 1980 (decimal) U words of `ucode.rs` agree with the decoded
  entries in all fields of the RAM file. The other 68 (decimal) entries
  are 0.
- No bit of a U word is outside the fields of the RAM file.
- The SHA-256 of the RAM file is in the test.

If a field position or the parity rule is wrong, the test fails: a test
with the parity rule reversed, and a test with `AD` moved by one bit,
both failed.

### The dispatch ROM

The dispatch ROM has 512 words, one for each opcode. It is three
512 × 8-bit ROM chips on the DPEA board **[manual]** (EK-OKS10-TM-002,
section 5.4.4.1, page 5-41). The console loads only the control RAM: an
address and eight 12-bit segments for each word **[manual]** (section
5.4.6) **[its]** (`cmds.m80`, DMEM2CR). The contents of the dispatch ROM
are the D words of the assembly (`ucode.rs`).

**Check of the dispatch ROM [measured]** 2026-11-28 (the same test file,
without the disk). The fields `A`, `B`, `ACDISP`, `I`, `READ`, `TEST`,
`COND FUNC`, `VMA` and `WRITE` of all 512 D words of `ucode.rs` agree
with `spec/instructions.toml`. That table comes from the source text of
the microcode, not from the assembly. A test with `B` moved by one bit
failed (2026-11-27).

The 512 D words of the ITS listing 262 are the same as those of the DEC
microcode 130 **[measured]** (2026-11-27, a comparison of the D lines with
`microcode/V130/ks10.mcr` of KS10FPGA, commit 5090e7a1). This agrees with
a ROM that ITS did not change.

### Agreement with the historical listing

The listing and the RAM file of the ITS build of 2026-11-26 agree with the
copies in KS10FPGA (`microcode/ITS/mcr.262` and `ram.262`, commit
5090e7a1) **[measured]** (2026-11-27): the same U and D words, and the same
bytes of the RAM file. KS10FPGA is a reference of rank 4, so this is
support, not proof.

## The data path

This section gives what each microword field does. The field values and
their names are in the field definitions of `ks10` **[microcode]**; the
generated `emu/ks10-core-uop/src/fields.rs` has their positions. The exact
logic of each mixer and condition is in the code of `ks10-core-uop`, with its
source. Bit numbers of a 36-bit word are those of DEC (bit 0 at the left).

Schematic citations give the drawing, its revision and the chips.
MP00540 has two print sets of each board. Its index (drawing
D-TC-KS10-0-1, PDF pages 2 and 3) gives the revision of each sheet in
each set **[manual]**. For the DPE and CRA boards, one set is rev A1,
and the other set is the later etch rev B (CRAB is rev A). For the other
boards, the revision changes from sheet to sheet. For example, DPM6 is
rev C and rev B1, and MMC5 is rev B and rev A2. The readings of the
DPE and CRA sheets come from rev A1 (PDF pages: DPE1 125, DPE2 126,
DPE5 129, DPE9 133, DPEA 134, CRA1 184, CRA2 185). Rev B of the same
sheets (PDF pages 112, 113, 116, 120, 121, 172, 173) has the
same connections with other chip numbers; for example DPE1 E703–E707
are E20, E71, E48, E41 and E12 in rev B, and DPE5 rev B keeps the E603
flags in other bits of its register. The comparison was made for the
connections that this document uses; for DPE9 it compared the inputs of
each gate. New readings use rev B. After the first citation of a
drawing, the text gives the board sheet only, for example "DPE5 E603".

### Cycle

One microinstruction takes one processor cycle of 2 to 5 clock ticks
(`T` field: ticks minus 2) **[manual]** (EK-OKS10-TM-002, 5.4.1, bits
70–71). The model counts cycles and ticks; it does not model the ticks
inside a cycle.

- If `MULTI SHIFT` is 1, the microinstruction repeats until FE bit 0 is
  0. If FE bit 0 is already 0, the microinstruction is a no-op
  **[manual]** (5.4.1, bit 79). The CRA clock stops while `MULTI SHIFT`
  and FE SIGN are both 1 (M8616-0-CSL5 rev D, E52, E33). Thus the word
  repeats with the same address and stack. If FE SIGN is 0, the DPE/M
  clock is off (E52, E45, E54). If FE SIGN is 1, the DPE/M clock also
  needs FS (1) (E53), which is not traced
  ([`unknowns.md`](unknowns.md)). The model stops if such a word also has
  a memory function, `FMWRITE` or a special function of group 10, 20 or
  40.
- A memory function needs two microinstructions: the first sets up and
  starts it, the second waits and takes or gives the word **[manual]**
  (5.6). A flat memory completes each function at once.

### Microsequencer

The address of the next microinstruction has 12 bits, 00 to 11. Each bit
is the OR of the `J` field, the page fail signal, the dispatch mixers and,
for bit 11, the skip mixers **[manual]** (M8622-0-CRA1 rev A1, the ORs
E515 to E522 and E220 to E222, E214, E215).

**Skip.** `SKIP` has three group enables in its left three bits and a
select code in its right three bits. The enables are active low: the 4
bit enables group 40, the 2 bit group 20, the 1 bit group 10. Bit 11 of
the address is set if the selected input of an enabled group is true
**[microcode]** (ks10, "MICROCODE FIELDS -- SKIP"; every named value fits
this rule, for example `LLE=12` enables groups 40 and 20, `IOLGL=04` all
three).

| Select | Group 10 (CRA2 E114) | Group 20 (DPEA E203) | Group 40 (DPEA E202) |
|---|---|---|---|
| 0 | 0 | 0 | 0 |
| 1 | TRAP CYCLE | CARRY 02 | CARRY OUT |
| 2 | AD=0 | ADL SIGN | ADL=0 |
| 3 | SC SIGN | ADR SIGN | ADR=0 |
| 4 | EXECUTE | USER I/O | −USER |
| 5 | −I/O LATCH | JFCL SKIP | FPD |
| 6 | −CONTINUE | DP CRY1 | AC=0 |
| 7 | −1 MSEC | TXXX | INTERRUPT REQ |

**[manual]** (M8622-0-CRA2 rev A1, E114; M8620-0-DPEA rev A1, E202,
E203). The inputs 4 to 7 of group 10 go through the latch E115.

- ADL SIGN is the F SIGN pin of the leftmost 2901 (DPE1 E505). It is the
  sign of the 40-bit ALU output F, not DP bit 0, and not the output Y.
- ADL=0 and ADR=0 are the F=0 pins of the five slices of each half, so
  they test 20 bits each. AD=0 is ADL=0 AND ADR=0 (DPEA E601): all 40
  bits of F.
- TXXX is DROM TXXX EN XOR AD=0 (DPEA E319).

**Dispatch.** `DISP` has the same form: active-low enables for groups 40,
20 and 10, and a select code. Group 40 (DPEA E120 to E123) and group 10
(CRA1 E120 to E123) drive address bits 08 to 11. Group 20 (CRA1 E516,
E517, E520, E521) drives bits 00 to 07; its 74LS153 mixers get only the
low two select bits, so codes 4 to 7 act as 0 to 3.

| Select | Group 40, bits 08–11 | Group 20, bits 00–07 | Group 10, bits 08–11 |
|---|---|---|---|
| 0 | 0 | DIAG ADR | DIAG ADR |
| 1 | DP 18–21 | SBR RET | SBR RET |
| 2 | J 08–11 | 0, 0, 1, 1, DROM J 00–03 | 0, FLAG QR 37, FK2, 0 |
| 3 | AREAD 08–11 | 0, 0, A=J, A=J, AREAD 04–07 | EU1, FE2, FL2, FS2 |
| 4 | AD=0, DP 08, DP 09, DP SIGN | as 0 | MEMORY CYCLE, NICOND 09–11 |
| 5 | DP 32–35 | as 1 | 0, BYTE DISP 09–11 |
| 6 | DROM A 00–03 | as 2 | −JRST 0, INDIRECT, XR=0, 0 |
| 7 | DROM B 00–03 | as 3 | 0, 0, SCAD 00, 0 |

**[manual]** (M8622-0-CRA1 rev A1; M8620-0-DPEA rev A1). EU1, FE2, FK2,
FL2 and FS2 are backplane pins; [`unknowns.md`](unknowns.md) lists them.

- **Dispatch ROM.** The 9-bit opcode in IR selects a word of three ROMs
  (DPEA E113, E114, E115). The ROM `J` field has 8 bits; group 20 code 2
  adds 1400. `DISP/DROM` (12) thus jumps to 1400 plus the ROM `J`.
- **AREAD.** `DISP/AREAD` (13) uses code 3 in groups 40 and 20. If the
  DROM `I` bit (A=J) is 0, the address is 40 plus the DROM `A` field. If
  it is 1, the address is the same as for `DISP/DROM` (DPEA E119; CRA2
  E420; CRA1 E517).
- **AC dispatch.** If the DROM `ACDISP` bit is 1, AC 09–12 replace the
  low four bits of the ROM `J` (DPEA E118) **[manual]**. The microcode
  expects this: `JRST` "DISPATCHES TO 1 OF 16 PLACES ON AC BITS", block
  `=0000` at 1520 **[microcode]** (simple, label `JRST`).
- **Combinations.** The enables combine freely. `DISP/1` at 2724 enables
  all three groups with code 1: the return address ORed with DP 18–21
  **[microcode]** (simple, label `FIX1++`: "RETURN TO 1 OF 4 PLACES").
- **NICOND.** A priority encoder (CRA2 E216) gives NICOND 09–11, the
  number of its first active input: 0 EA1, 1 TRAP 3, 2 TRAP 2, 3 TRAP 1,
  4 EF1, 5 not RUN, 6 EK1, 7 always. Bit 08 is MEMORY CYCLE (DPM6)
  **[manual]** (CRA2 E216; CRA1 E120). TRAP CYCLE is NOT NICOND 09,
  latched at `SPEC/NICOND` (CRA2 E108).
- **Subroutine stack.** `CALL` saves the address of the current
  microinstruction; `DISP/RETURN` gives it back through `SBR RET` and pops
  it. The stack has 16 places and a 4-bit counter that wraps **[manual]**
  (M8622-0-CRA3 rev B, E32, E78, E56, E149); the technical manual gives
  15 levels ([`discrepancies.md`](discrepancies.md), "The subroutine
  stack of the CRA"). The stack moves on CALL, on RETURN (group 20 enabled with code 1), and on a page fail
  (CRA2 E723).
- **Page fail.** A page fail sets all 12 address bits (CRA1).

### Arithmetic unit

Ten Am2901 4-bit slices make a 40-bit unit with 16 registers and the Q
register **[manual]** (5.5.1). The 2901 instruction comes from the
microword:

| 2901 inputs | Field | Note |
|---|---|---|
| I5–I3, function | `AD` bits 12–14 | `DIVIDE` and `MULTI PREC` can change bit 1 of the function (add or subtract) |
| I2–I0, source, left half | `AD` bits 15–17 | |
| I2–I0, source, right half | `RSRC` | Defaults to the left source (`LSRC`) |
| I8–I6, destination | `DEST` | The 2 bit is inverted: `DEST` 0 is 2901 code 2 (RAMA) |
| A address, B address | `A`, `B` | Only B can be loaded |
| D input | DBus | 36 bits, with two copies of bit 0 at the left and two 0s at the right |

**[microcode]** (ks10, "MICROCODE FIELDS -- DATAPATH CHIP") **[manual]**
(5.4.1, bits 12–35; 5.5.1).

- A 36-bit word is in the middle of the 40 bits: two copies of the sign
  at the left, two 0 bits at the right **[manual]** (5.5.1). Thus the
  rightmost bit is a quarter of the word LSB, and "−.25" in an `AD` name
  is the −1 of a 2901 subtract without carry in **[estimate]** (the names
  in ks10 and the 2901 functions).
- The unit has two halves of 20 bits. `CLKL` and `CLKR` clock them; an
  unclocked half does not change at all. The carry into the left half can
  be inhibited (`SPEC/INHCRY18`). `CRY38` puts a carry into the right end
  **[manual]** (5.4.1, bits 45–50 and 72; 5.5.1).
- The left half is the five slices of DPE1 (DP SIGN to DP 17), the right
  half the five slices of DPE2 (DP 18 to DP 37). `RSRC` drives the source
  pins of the right half only **[manual]** (M8620-0-DPE1 rev A1,
  M8620-0-DPE2 rev A1, the 2901 pins I0–I2).
- The carry runs through 2902 lookahead chips over all 40 bits (DPE2
  E709, E710, E711, E719). The carry in at bit 37 is DPE5 CARRY IN. The
  carry from bit 18 into bit 17 goes through the P2 input of E711, which
  `SPEC/INHCRY18` turns off. CARRY OUT is the carry out of bit −2 (E709).
  CARRY 02 is the carry out of bit 02 into bit 01 (E710) **[manual]**
  (DPE2).
- Each slice gives the 2902 chips a generate G and a propagate P. For an
  arithmetic function they are the usual lookahead terms. For a logic
  function the data sheet gives other terms: for R∨S, P = 1 and G =
  NOT(P3P2P1P0); for R∧S, P = 1 and G = G3+G2+G1+G0; for R⊽S, P =
  NOT(G3+G2+G1+G0) and G = NOT(G3+P3G2+P3P2G1+P3P2P1P0) **[manual]**
  (The Am2900 Family Data Book, 1978, Am2901A, Figure 8). So a logic
  function also has a defined CARRY OUT and CARRY 02.
- Design decision 2026-11-28: the model computes F, CARRY OUT and CARRY
  02 for the whole word (`alu.rs`, `Alu::function`), not slice by
  slice. The model is for the microcode, and the result is the same.
  An arithmetic function is a sum in two halves, with the carry between
  them; a logic function takes G and P of each slice from the terms
  above. Before the change, a comparison with the loop over the slices
  on 20 million random cases found no difference. **[measured]**
  2026-11-28, the test `its_boot` of `ks10-core-uop` alone, release: 224.6 s
  with the loop over the slices, 113.8 s with the whole word, and
  108.9 s when the clock also takes F of D = 0 from the work before the
  clock. The three runs had the same counts of instructions,
  microcycles and cache hits.
- Design decision 2026-11-29: the carry chain of a logic function is one
  addition (`carry_chain` in `alu.rs`). The sum of G + P and G gives the
  carry G + P·(carry in) at each bit. The 3 bits between two slices
  pass the carry, and INHCRY18 clears them above the slice of bits
  18–21. A test compares it with the chain slice by slice.
- The 2901 shift pins: RAM0 and Q0 are outputs in RAMQD and RAMD, RAM3
  and Q3 in RAMQU, RAM3 in RAMU, and all four are inputs in the other
  destinations **[manual]** (Am2901A, Figure 4). Thus the line QR 37 is
  driven in a right shift of F (field `DEST` 6 and 7), and FL 02 in a
  left shift of F (4 and 5).
- Overflow comes from DP SIGN (the 40-bit sign) against DP bit 0. Carry 1
  is overflow XOR carry 0 **[manual]** (5.5.5).
- `DEST` selects the 2901 output Y: the A register for `DEST/A`,
  otherwise the function result F **[microcode]** (ks10, `DEST` values).

### Shifts

The right three bits of `SPEC` always go to the shift connections and to
the byte select of DBM. The left three bits enable groups of special
functions. Thus one microinstruction can combine a special function with
a shift style or a byte select **[manual]** (5.4.1, bits 51–56).

If `DEST` shifts (Q_Q*2, AD*2, Q_Q*.5, AD*.5), `SHSTYLE` (the right three
bits of `SPEC`) selects the connections at the ends of the register and
of Q: NORM, ZERO, ONES, ROT, ASHC, LSHC, DIV, ROTC **[manual]** (5.5.1,
Figure 5-22) **[microcode]** (ks10, `SHSTYLE`).

The 2901 has 40 bits in ten slices. The leftmost slice holds DP SIGN, DP
SIGN SMEAR, DP 00 and DP 01 (DPE1 E505). The shift lines between DP 01
and DP 02, and at the right end (bit 37), go through mixers selected by
`SHSTYLE` (DPE1 E702 to E707). `DEST` bit 2 selects the direction: 0
shifts left, 1 shifts right (DPE5 E403, E384). F names the main register
shift lines and Q those of the Q register.

| `SHSTYLE` | Right: into F 02 | Right: into Q 02 | Left: into F 01 | Left: into F 37 | Left: into Q 37 |
|---|---|---|---|---|---|
| 0 NORM | F 01 | Q 01 | F 02 | MULTI SHIFT | 0 |
| 1 ZERO | 0 | 0 | DP SIGN | 0 | 0 |
| 2 ONES | 1 | 1 | DP SIGN | 1 | 1 |
| 3 ROT | F 37 | Q 37 | DP SIGN | F 02 | Q 02 |
| 4 ASHC | F 01 | F 37 | DP SIGN | Q 02 | 0 |
| 5 LSHC | 0 | F 37 | F 02 | Q 02 | 0 |
| 6 DIV | 1 | F 37 | F 02 | Q 02 | DIVIDE SHIFT |
| 7 ROTC | Q 37 | F 37 | DP SIGN | Q 02 | F 02 |

**[manual]** (M8620-0-DPE1 rev A1, E703, E707, E706, E705, E704). In
each direction the rest is fixed (DPE1 E702):

- On a right shift, F SIGN gets ADL SIGN (the sign stays), Q SIGN gets 0,
  and Q 01 shifts into Q 02 only through the table.
- On a left shift, Q 02 shifts into Q 01.

The table agrees with Figure 5-22 **[manual]** (5.5.1) and with KS10FPGA
`alu.v` **[emulator]** (5090e7a1).

**DIVIDE and MULTI PREC.** The register E603 (DPE5) stores, at the end of
every cycle, the function bit 01, CARRY 02, CARRY OUT, F 02 (the bit
shifted out to the left) and Q 37. The next cycle uses them **[manual]**
(M8620-0-DPE5 rev A1, E603, E503, E602):

- function bit 01 = `AD` bit 01 OR (`MULTI PREC` AND flag function 01) OR
  (`DIVIDE` AND flag CARRY OUT);
- carry in = `CRY38` OR (`MULTI PREC` AND flag CARRY 02) OR (`DIVIDE` AND
  flag CARRY OUT);
- DIVIDE SHIFT = `DIVIDE` AND flag CARRY OUT;
- MULTI SHIFT = `MULTI PREC` AND flag F 02.

The 2901 drives FL 02 only in a shift. MULTI SHIFT reaches only F 37 of
a left shift of F with the shift style 0. In another word with `MULTI
PREC`, such as `[AR]_-[AR]-.25, MULTI PREC/1` of DFSB (flt), the value of
FL 02 has no effect, and the model does not need it.

The flag Q 37 is the input of the MUL dispatch (CRA1 E121).

### DBus and DBM

The DBus mixer (`DBUS`) selects the PC flags with the PI level and the
right 10 VMA bits (0), DP (1), the RAM file (2), or DBM (3). If `DBUS`
selects DBM with MB, and the reference is an AC or a cache hit, the RAM
file is selected instead **[manual]** (5.5.2) **[microcode]** (ks10,
`DBUS`).

The DBM mixer (`DBM`) selects: APR flags and the page fail dispatch (0),
five copies of SCAD bits 1–7 (1), the exponent and the 1 ms counter (2),
DP (3), DP with halves swapped (4), VMA with its flags (5), MB (6), or the
number field in both halves (7) **[manual]** (5.5.2) **[microcode]**
(ks10, `DBM`). With `DBM/DP`, the `BYTE` field (`BYTE1` to `BYTE5`)
inserts SCAD bits 1–7 into byte 1 to 5 of DP (the table in ks10,
"MICROCODE FIELDS -- SPEC").

### RAM file

The RAM file has 1024 words with parity. `RAMADR` selects the address:
AC (0), a function of AC and the number field (1), the index
register (2), VMA (4), the right 10 VMA bits (6), or the number field
(7) **[manual]** (5.5.3) **[microcode]** (ks10, `RAMADR`). For code 1, a
74LS181 on DPE6 combines AC with the low four bits of the number field;
`ACALU` gives its function, for example `AC+N` **[microcode]** (ks10,
"# REDEFINED WHEN USED AS AC CONTROL"). The ACs are
in blocks; the current and previous block numbers are in flip-flops on
DPE5. A VMA reference is an AC reference if the in-section address is
0–17 and the reference is virtual **[manual]** (5.6.1, p5-53). `FMWRITE` writes
the DBus into the addressed word.

### 10-bit logic

SCAD is a 10-bit adder with eight function codes (`SCAD`), an A input
(`SCADA`: SC, the number field, 44, or a byte of DP) and a B input
(`SCADB`: FE, the exponent of DP, the shift count, the byte size).
`LOADSC` and `LOADFE` load SC and FE from SCAD **[manual]** (5.5.4)
**[microcode]** (ks10, `SCAD`, `SCADA`, `SCADB`). The manual says "seven
functions" ([`discrepancies.md`](discrepancies.md)).

The mixers of the two inputs are on M8621-0-DPM3 rev B **[manual]**. SCAD
bit 00 is the left bit; bit 09 is the right bit. `SCADA` is # 03–05, and
`SCADB` is # 06–07; the select inputs are the inverted number field
bits with inverting inputs.

| `SCADA` | Bits 01–07 (E75, E51, E91, E67, E83, E99, E107) |
|---|---|
| 0 `SC` | SC 01–07 |
| 1 `S#` | # 09–15 |
| 2 `PTR44` | 1, 0, 0, 1, 0, 0, DP 06 |
| 3–7 `BYTE1`–`BYTE5` | DP 00–06, 07–13, 14–20, 21–27, 28–34 |

For `SCADA` 2–7, bits 00, 08 and 09 come from E28: SC 00, 08 and 09 if #
05 is 0, else # 08, 16 and 17. For `SCADA` 0 and 1, E28 gives the same
bits as the 8-input mixers. The 2-input mixer only reads # 05, so `S#`
gives # 08–17, and `SC` gives SC.

| `SCADB` | Bits 00–01 | Bits 02–09 (E36, E60, E76, E84, E92) |
|---|---|---|
| 0 `FE` | FE 00–01 | FE 02–09 |
| 1 `EXP` | 0, 0 | DP 01–08 XOR DP 00 (E68, E100, E41) |
| 2 `SHIFT` | DP 18, DP 18 | DP 28–35 |
| 3 `SIZE` | 0, DP 06 | DP 07–11, then 0, 0, 0 |

SIZE puts the byte size in SCAD bits 01–06, which is the size times 8.
The microcode agrees: `FE_S+2` uses `S#/20` **[microcode]** (ks10,
`FE_S+2`).

### Program flags

`SPEC/FLAGS` with the number field sets and clears the flags (`SETOV`,
`SETFOV`, `SETNDV`, `CLRFPD`, `SETFPD`, `HOLD USER`, `TRAP2`, `TRAP1`,
`LD PCU`, `JFCLFLG`, `LD FLAGS`, `ADFLGS`). `SPEC/ASHOV` and
`SPEC/EXPTST` test ASH and exponent overflow **[manual]** (5.5.5)
**[microcode]** (ks10, "# REDEFINED WHEN USED AS PC FLAG CONTROL").

The flags read the left half of the DBM mixer, not the microword.
`CHANGE FLAGS` is `SPEC/FLAGS` only, and `DBM` defaults to `#`, so DBM
bit n is bit n of the number field **[microcode]** (ks10, `DBM` "D,7" and
the macro `CHANGE FLAGS`). With LOAD = DBM 15, CARRY = DBM 17, JFCL EN =
DBM 14, each with `SPEC/FLAGS`, the registers load at the clock
**[manual]** (M8620-0-DPE9 rev A1, PDF page 133):

| Flag | New value | Register enabled by |
|---|---|---|
| CRY0 | (LOAD ? DP 01 : CRY0) AND NOT JFCL 10, OR (CARRY AND CARRY OUT) | FLAGS (E305) |
| CRY1 | (LOAD ? DP 02 : CRY1) AND NOT JFCL 11, OR (CARRY AND DP CRY1) | FLAGS (E305) |
| FPD | ((LOAD ? DP 04 : FPD) OR DBM 04) AND NOT DBM 03 | FLAGS (E305) |
| USER | (USER AND DBM 05) OR (LOAD AND DP 05) | FLAGS (E210) |
| PCU | (LOAD AND DP 06 AND NOT USER) OR (NOT LOAD AND PCU) OR (USER AND DBM 09) OR (DBM 05 AND PCU AND DP 06 AND LOAD) | FLAGS (E210) |
| TRAP 2 | (DP 09 AND DBM 15) OR DBM 07 | FLAGS (E210) |
| NO DIV | DBM 02 OR (LOAD ? DP 12 : NO DIV) | FLAGS (E210) |
| OV | P OR X OR ((LOAD ? DP 00 : OV) AND NOT JFCL 09) OR DBM 00 | FLAGS, ASH TEST, EXP TEST (E209) |
| TRAP 1 | P OR X OR (LOAD AND DP 10) OR DBM 08 | as OV |
| FOV | X OR ((LOAD ? DP 03 : FOV) AND NOT JFCL 12) OR DBM 01 | as OV |
| FXU | (LOAD ? DP 11 : FXU) OR (EXP TEST AND SCAD 00) | as OV |

- P = (ASH TEST AND DP 01 XOR DP 02) OR (CARRY AND DP OVERFLOW); X = EXP
  TEST AND SCAD 01 (E205, E501).
- The FXU term is E206, pins 12, 13 and 1. E206 drives D3 of E209
  without an inversion, and the FXU flag is the Q-bar output, pin 14
  **[manual]** (M8620-0-DPE9 rev A1, PDF page 133). Rev B has the same
  gates, with E84 for E206 **[manual]** (rev B, PDF page 120).
- `EXP TEST` is in the word `[]_EXP`, which puts the exponent through
  SCAD as 0 + FE **[microcode]** (ks10, `[]_EXP`). DBM input 2 takes the
  exponent from SCAD 02–09. So SCAD 01 is 1 if the exponent is above 377
  or below 0, and SCAD 00 is 1 only if it is below 0.
- DP OVERFLOW = DP SIGN XOR DP 00; DP CRY1 = DP OVERFLOW XOR CARRY OUT
  (E504). Both use DP, so they are right only if DP is the ALU output.
- JFCL 09–12 = the flag (OV, CRY0, CRY1, FOV) AND the AC bit AND JFCL EN
  (E107, E109). JFCL SKIP is their OR (E108).
- One flip-flop is PCU and USER IOT (E210 R1).
- TRAP 1 has no "keep" input: a flag change without a set clears it.
  KS10FPGA `pcflags.v` agrees **[emulator]** (5090e7a1).

### Memory functions

`MEM` 1 starts or completes a memory or I/O function. The number field
gives its type (`READ CYCLE`, `WRITE TEST`, `WRITE CYCLE`, `FETCH`,
`PHYSICAL`, `FORCE USER`, `FORCE EXEC`, `PXCT`), and whether to load VMA
(`LDVMA`) and to start or wait (`WAIT`). `AREAD` and `BWRITE` take the
type from the dispatch ROM. `DP FUNC` takes it from DP bits 0–13 instead
of the number field **[manual]** (5.6, 5.6.1) **[microcode]** (ks10,
"# REDEFINED WHEN USED AS MEMORY CYCLE CONTROL").

### Memory functions in the schematics

From M8621-0-DPM4 rev B and M8621-0-DPM5 rev B (MP00540 PDF pages 144
and 145) **[manual]**:

- **VMA load.** VMA 14–35 load from DP 14–35, and VMA EXTENDED from
  `EXT ADR` (number field bit 15A), when DPE5 VMA EN is true: `MEM` with
  `LDVMA`, or `MEM` with `AREAD` and the DROM `VMA` bit, or SET SWEEP
  (DPE5 E205, E601). VMA 14–17 load at each VMA EN (DPM4 E183); VMA
  EXTENDED only selects them for the bus address.
- **VMA flags** (DPM4 E55, E54, E74, E82, E90). If `DP FUNC` is 1, USER,
  PREVIOUS, PHYSICAL and FETCH load from DP 00, 09, 08 and 02, and the
  I/O flags (VMA I/O, WRU, VECTOR, I/O BYTE) from DP 10, 11, 12 and 13
  (E72, E115).
  Otherwise PHYSICAL and FETCH come from the number field, the I/O flags
  are 0, PREVIOUS is DPMA PREVIOUS EN OR `SPEC/PREV`, and USER is
  (NOT `FORCE EXEC` AND NOT console EXECUTE AND USER) OR (`FETCH` AND
  USER) OR `FORCE USER` OR (PREVIOUS AND PCU).
- **AC reference.** VMA AC REF is NOT VMA PHYSICAL AND VMA 18–31 all 0
  (DPM4 E160, E191, E168).
- **Cycle type** (DPM5 E48, E66, E33). READ, WRITE, WRITE TEST and CACHE
  INHIBIT come from the number field (`READ CYCLE`, `WRITE CYCLE`, `WRITE
  TEST`, `DONT CACHE`), from DP 03, 05, 04 and 07 if `DP FUNC` is 1, or
  from the DROM if `AREAD` is 1. They load only on MEM EN: `MEM` with
  `WAIT`, or `MEM` with `BWRITE` and the DROM `COND FUNC` bit (E118).
- **Stop.** STOP MAIN MEMORY is AC REF OR PAGE FAIL OR CACHE HIT (E47):
  then no bus cycle takes place. For a read, FORCE RAMFILE makes the
  DBus take the RAM file in place of DBM MEM (E14).

The microcode uses two microinstructions for each cycle: `START READ`
or `START WRITE` set up the cycle, and `MEM WAIT` (`MEM/1, WAIT/1`)
completes it. A read gives the word through `DBM/MEM`. A write puts the
word on DP in the `MEM WAIT` word (`MEM_[]` is `AD/B, DBUS/DP,
RAMADR/VMA`) **[microcode]** (ks10, the macros after `MEM CYCLE`). In
the data phase the bus mixers of DPM8 and DPM9 take DP 00–35 **[manual]**
(M8621-0-DPM8 and DPM9 rev B, MIX inputs).

**Paging.** A virtual reference goes through the page table of DPM6
only if DPM8 PAGE EN is 1: PAGED REF is BUS REQUEST AND PAGE EN AND NOT
VMA PHYSICAL (M8621-0-DPM9 rev B, E38, E119). PAGE EN is DP 23 at
`SPEC/APR EN` (M8621-0-DPMB rev B, E123), and TRAP EN is DP 22 there. A
cache hit also needs PAGE EN (M8621-0-DPM7 rev B, E114). The power-up
sequence gives `SPEC/APR EN` with DP 0 (`[FLG]_0, SET APR ENABLES`), so
after power-up there is no paging, no cache and no trap **[manual]**
**[microcode]** (simple, "POWER UP SEQUENCE"). The address then is VMA:
bits 18–35, and bits 14–17 only with VMA EXTENDED (DPM8 E111, E119,
E127; DPM9 E153).

With PAGE EN 1, a page fail jumps to 3777 (`PAGE-FAIL`), and the ITS
microcode fills the entry from the page tables in memory that
`WORK[DBR1]` to `WORK[DBR4]` point to **[microcode]** (itspag,
`PAGE-FAIL`, `PFMAP`, `GOTDBR`). The page table (M8621-0-DPM6 rev C) has
512 entries by VMA 18–26: VALID, WRITEABLE, CACHEABLE and USER, and the
physical page 16–26 from DP 18, 21, 22, VMA USER and DP 25–35.

**The cycle in the registers.** The cycle type (DPM5 E33), MEMORY CYCLE
(DPM6 E16 R0), VMA and the VMA flags load at the clock. The word that
completes a cycle sees what the starting word loaded **[manual]**:

- MEM EN is `MEM` AND (`WAIT` OR (`BWRITE` AND DROM `COND FUNC`)) (DPM5
  E118). MEM WAIT is MEM EN OR `SPEC/MEM WAIT` OR `SPEC/MEMCLR` OR DP
  RESET (DPM5 E8).
- START CYCLE is MEM EN AND (READ EN OR WRITE EN) AND NOT RPW CYCLE AND
  SYNC (DPM5 E5). READ EN and WRITE EN are the new cycle type. RPW CYCLE
  is MEM READ AND MEM WRITE AND NOT STOP MAIN MEMORY, with the old
  values (DPM5 E32). E16 loads START CYCLE at MEM WAIT.
- MEMORY DELAY is (MEM EN OR `SPEC/MEM WAIT`) AND MEMORY CYCLE (DPM5
  E30): this word completes the cycle.
- A bus request needs START CYCLE, or a request that has no grant yet
  (DPM5 E46, E70); single-step mode adds terms (E39, E62). DP RESET is in
  STOP MAIN MEMORY and clears the held request.
- DPMA WRITE CYCLE, which puts DP on the bus, is SYNC AND NOT STOP MAIN
  MEMORY AND NOT MEM READ AND MEMORY CYCLE AND MEMORY DELAY outside
  single-step mode (DPMA E14, E21, E17). A cycle with READ and WRITE thus
  reads and sends no data. With RPW CYCLE, a MEM EN word starts no cycle
  and sends nothing.
- FORCE RAMFILE is (CACHE HIT EN OR AC REF) AND MEMORY DELAY AND MEM
  READ (DPM5 E14). It changes the DBus select DBM (3) into the RAM file
  (2) in both halves (M8620-0-DPE3 rev B, E70).
- RAMFILE WRITE is MEMORY CYCLE AND MEM WAIT AND (AC REF AND NOT MEM READ,
  or NOT AC REF AND NOT STOP MAIN MEMORY) (M8621-0-DPMA rev B, E22, E54).
  The second term writes the cache data: the RAM file gets the DBus at
  each memory cycle. The address comes from `RAMADR` of the word.
- INT OR ERR is (MEMORY CYCLE AND NOT VMA PHYSICAL AND NOT MEM WRITE AND
  (INT OR 1MS)) OR NXM ERR OR BAD DATA EN (DPM6 E15, E9). E16 latches INT
  (DPEB INTERRUPT REQ) and 1MS (DPMC 1 MSEC) at MEM WAIT. INT OR ERR
  makes a page fail: the microcode takes interrupts and the 1 ms tick
  through `PAGE-FAIL`.

**RAM file address** (M8620-0-DPE6 rev B) **[manual]**. Bits 00–02 are 0
unless `RAMADR` bit 4 is 1 (E7, E16, E8). Bits 03–05 come from E14, E15
and E13 through E3. Bits 06–09 come from E22, E23, E24 and E21.

| `RAMADR` | Address |
|---|---|
| 0 `AC#` | current block, AC |
| 1 `AC*#` | current block, the 74LS181 output (E79) |
| 2 `XR#` | previous block if XR PREV, else current block; XR |
| 4 `VMA` | if AC REF: previous block if VMA PREVIOUS, else current block; VMA 32–35. Else 1000 plus VMA 27–35 (the cache) |
| 6 `RAM` | VMA 26–35 |
| 7 `#` | DBM 26–28 and DBM 11–17: the number field bits 08–17 with `DBM/#` |

**DBM** (M8621-0-DPM1 and DPM2 rev B) **[manual]**. Input 5 (VMA) has
in the left half: 00 VMA USER, 02 FETCH, 03 MEM READ, 04 MEM WR-TEST, 05
MEM WRITE, 07 CACHE INH, 08 PHYSICAL, 09 PREVIOUS, 10 VMA I/O, 11 WRU,
12 VECTOR, 13 I/O BYTE, and 14–17 VMA 14–17. Bits 01 and 06 are 0. The
right half is VMA 18–35. Input 6 is MB.

**PXCT** (M8621-0-DPMA rev B) **[manual]**. `SPEC/PXCT EN` (group 10,
code 6) loads E71: PXCT ON gets NOT `SPEC/PXCT OFF` (group 20, code 6),
and B09–B12 get DP 09–12. `SPEC/PXCT OFF` is code 36: both groups. PREVIOUS
EN is the input of E63 that the `PXCT` field selects: 0 is 0, 1 is B09,
2 and 3 are B10, 4 and 5 are B11, 6 and 7 are B12. E63 is enabled if
PXCT ON AND (`PXCT` bit 11 OR B09) (E62). XR PREV loads from PREVIOUS EN
at `SPEC/LOADXR` (DPEA E311).

**Console** (M8616-0-CSL4 rev C) **[manual]**. The 8080 sets CONTINUE
(bit 0), EXECUTE (bit 1) and RUN (bit 2) with a write to register 212
(E171, E149, E135). `SPEC/#` (group 10, code 0) with the number field
clears them: bit 12 CONTINUE, bit 13 EXECUTE, bit 14 RUN. Bit 15 sets
HALT LOOP and bit 16 clears it (E161). The skip inputs of group 10 are
EXECUTE (4), NOT I/O LATCH (5), NOT CONTINUE (6) and NOT 1 MSEC (7),
through the latch CRA2 E98 (M8622-0-CRA2 rev B).

**NICOND and traps** **[manual]**. TRAP 1, 2 and 3 come from a decoder
of the trap flags. It is enabled only if CSL4 TRAP EN AND DPEB TRAP EN (M8620-0-DPE9
rev B, E125). DPEB TRAP EN is DP 22 at `SPEC/APR EN` (M8620-0-DPEB rev B,
E173). `SPEC/NICOND` loads TRAP CYCLE (CRA2 E159).

**Interrupt request** (M8620-0-DPEB rev B) **[manual]**. `SPEC/LDPI`
loads the complement of DP: program requests from DP 11–17, levels in
progress from DP 21–27, PI ON from DP 28, and active levels from DP
29–35 (E126, E140, E175). A level requests if it has a program request,
or a bus request and is active (E168, E154, E161). Two priority encoders
and a comparator give INTERRUPT EN if PI ON and the highest request is
above the highest level in progress (E147, E134, E148). E167 latches it
as INTERRUPT REQ at each clock. An APR request (DPMB APR INT REQ) drives
a bus request at the level of DP 33–35 (E173, E166).

**1 ms timer** (M8621-0-DPMC rev D) **[manual]**. At each 1 ms step of
the counter, E1 takes CSL4 1 MSEC EN. `SPEC/CLRCLK` clears E1 after the
clock, through E3 R2. E3 R3 copies E1 at each clock and gives DPMC 1 MSEC.

## Stage 1

Stage 1 runs single instructions in the state after power-up: PAGE EN,
TRAP EN and the APR enables are 0, so there is no paging, no cache and
no trap. The model is `emu/ks10-core-uop/src/alu.rs` and `machine.rs`.
Stage 2 adds the I/O cycles and the console ("Stage 2: I/O and the
console"). Stage 3 adds the page table and the cache directory ("Stage
3: the page table and the cache directory"). Stage 4 adds the APR, the
interrupts and the byte functions ("Stage 4: the APR, interrupts and
bytes"). Stage 5 adds the translation and the cache hit ("Stage 5:
paging").

A function is either modelled or a stop with "unmodelled". The model
does not guess a value. A shift line that nothing drives is undefined; a
step that reads one stops.

**Initial state.** `Machine::new` takes a fill value. The 2901
registers, the RAM file and main memory get it. The other registers and
flags without a reset get 0 if the fill is 0, and all ones if not. Each
test runs with both fills: a correct run does not depend on them, except
where the hardware also depends on its state at power on.

**Modelled** (2026-11-27):

- the microsequencer: skip, dispatch, the dispatch ROM, AREAD, the AC
  dispatch, the stack, NICOND;
- the arithmetic unit with the shifts, DIVIDE, MULTI PREC and E603. If
  DP depends on the DBus and the DBus selects DP, the model computes DP
  with D = 0 and with D = all ones. If the two agree, the 2901 function
  does not depend on D, and the model uses the value;
- the DBus with FORCE RAMFILE; all DBM inputs;
- the RAM file with `RAMADR` 0, 1 (`ACALU` `B` and `AC+N`), 2, 4, 6 and 7,
  and RAMFILE WRITE;
- memory cycles on 512 Ki words of main memory: VMA and the VMA flags,
  the cycle type, MEMORY CYCLE, AC references, MB; NXM ERR for a cycle
  above 512 Ki words ("The page fail from INT OR ERR");
- SCAD with `SCADA` SC or `S#`, `SCADB` FE; SC and FE;
- IR, AC, XR with XR PREV; the program flags with `SPEC/FLAGS`,
  `SPEC/ASHOV` and `SPEC/EXPTST`; `SPEC/LDACBLK`, `SPEC/LDPI`, `SPEC/APR
  EN`, `SPEC/PREV`, `SPEC/PXCT EN`, `SPEC/PXCT OFF`, `SPEC/MEMCLR`,
  `SPEC/MEM WAIT`, `SPEC/NICOND`, `SPEC/CLRCLK`, `SPEC/#`;
- the console inputs RUN, CONTINUE, EXECUTE, TRAP EN and 1 MSEC EN, and
  HALT LOOP; INTERRUPT REQ from program requests; the 1 ms flag;
- I/O cycles, the I/O LATCH, `SPEC/CLR IO LATCH` and `SPEC/CLR IO BUSY`,
  and the console instruction register (stage 2).

Timing within a cycle is not modelled: SYNC is 1 at the clock, and the
skip latch CRA2 E98 has the values of the cycle, except NOT I/O LATCH
(stage 2).

The rest stops (the `unmodelled` branches of `machine.rs`):

- a virtual I/O cycle with PAGE EN; a page table entry or a cache tag
  that nothing wrote, where the model needs it;
- a page fail in a word with `SPEC/NICOND`;
- an I/O read of controller 0 other than the console instruction
  register and the memory status register, and an I/O read that no
  controller answers;
- DP on the DBus where DP depends on D, except the byte loop of DBM
  ("DBus and DBM inputs"); SCAD on DBM where SCAD depends on DP; a byte
  loop whose undefined bits reach a result;
- `RAMADR` 3 and 5, and `ACALU` other than `B` and `AC+N`;
- `SPEC` group 40 code 2; group 20 code 2 (it has no name in ks10);
- the dispatch PAGE FAIL, and `DISP/MUL` with `J`
  bit 10 clear;
- `MULTI SHIFT` with a memory function, `FMWRITE` or a special function
  of group 10, 20 or 40, and `CALL` with a return in one word;
- a read of a shift line that nothing drove in the previous cycle.

**NICOND inputs EA1, EF1 and EK1.** The model takes them as inactive.
The schematics do not trace them ([`unknowns.md`](unknowns.md)). The ITS
microcode depends on them being inactive: the assembler put other words
at the NICOND addresses for codes 0, 4 and 6. KS10FPGA has no such
inputs in its NICOND dispatch **[emulator]** (KS10FPGA 5090e7a1,
`disp_ni.v`).

**Power-up [measured]** 2026-11-27 (`emu/ks10-core-uop/tests/power_up.rs`, the
ITS listing 262). The power-up sequence runs from 0 to `PWRON` in 637
cycles, from both fills. The table of the powers of ten in the
workspace equals 10^n for n from 0 to 21, as the test computes them, and
the microcode check of 10^21 passes. MASK, XWD1, ONE, PC, USER and the
trap flags have the values that the comments of the sequence give. In
642 cycles the machine is in `HALTLP` with HALT LOOP set. Location 1 has
PC 0. With the zero fill, location 0 has the halt code 0 (`HALT/POWER`).

With the fill of all ones, location 0 keeps its content. The cycle type
in DPM5 E33 has no clear input and loads only at MEM EN. The loop for
the powers of ten leaves VMA at an address that is not an AC. If E33
holds READ and WRITE at power on, RPW CYCLE is 1 at `PWRON`: that word
starts no cycle, and its `MEM WRITE` sends no data (see "The cycle in
the registers"). E33 then holds the write type, and the write of PC to
location 1 takes place. The hardware has the same dependence on its
state at power on.

### Single instructions

Design decision 2026-11-27: the test puts the ACs into block 0 of the
RAM file and PC into the 2901 register. The console starts a program
with EXECUTE of a JRST (`cmds.m80`, `STCMD`, `EXINT`; inout, `CONT`),
which has its own test (stage 2). The test then does what the console command `SI` does: it sets CONTINUE
without RUN ("I/O WRT 212/1") **[its]** (`cmds.m80`, `SICMD`; `condef.m80`,
`CPUCTL`). One 1 ms step with 1 MSEC EN 0 clears the 1 ms flag first. The microcode then does one
instruction, finds RUN 0 at NICOND (code 5), and halts with the halt code
2 (`HALT/CSL`) in location 0 and PC in location 1 (inout, `HALTLP`,
`CONT`, `HALTED`, `PWRON`, `STOPC`). It also writes the halt status block
at 500 (`WRTHSB`, `DUMP`). The test checks PC, ONE, MASK, XWD1 and the
halt code there.

**Known differences.** Design decision 2026-11-28: the two processors
can differ by a decision ("Time and the boot of ITS"). Each such case is
a case of [`impldef.md`](impldef.md): level B, or level A with the state
open ([`conformance.md`](conformance.md)).
For a case of the table with the value `mask` in this run, the test
leaves out the flags of the case; the other parts must agree
(`pdp10::impldef`, generated from `spec/impldef.toml`). **[measured]**
2026-11-28: 512 of the 714 runs agree, and 202 differ only in the masked
flags. The masks apply to 140 runs for `trap-flags-clear`, 24 for
`dmovn-carry` and 70 for `dmul-carry`. Without the mask of `dmul-carry`,
62 runs differ. `ks10-core-soft` follows the microcode in the cases
`ash-trap-last-step` and `dmul-trap-old-overflow`, so they need no mask.
The case "DMUL, with Overflow only" starts with Overflow set and the trap
flags clear, so that `trap-flags-clear` does not hide the second one:
without DMTRAP in `ks10-core-soft`, its two runs differ.
The test `the_flag_rules_of_the_microcode` checks these flag rules on
the model alone, with values from the reading of DPE9 and the microcode.
A mutant of the model that holds Trap 1 fails it.

**Result [measured]** 2026-11-27 (`emu/ks10-core-uop/tests/instructions.rs`,
the ITS listing 262). The test compares the ACs, PC, the program flags
and the words at 2000 and 2001 with `emu/ks10-core-soft`. All 42 cases agree,
from both fills: moves to and from memory and ACs, ADD and SUB with
overflow and carries, ADDB, AND, IOR, SETZM, AOS (memory, AC
destination, AC operand), HRRZ, HLL, CAIE, SKIPL, an indexed and an
indirect MOVE, IMUL, MUL, IDIV, DIV, and the shifts: ASH left and right,
by 0 and with overflow in the first or the last step; ASHC both ways; LSH
both ways and by 40 places; ROT both ways. 48 random left shifts with ASH
and ASHC from a fixed seed also agree. TRAP 1 after ASH is the overflow
of the last step ([`discrepancies.md`](discrepancies.md), "Trap 1 and
Trap 2: each flag word loads them").

52 more cases run twice with flags set: once with the two trap flags,
once with all flags of executive mode except FPD. They test the words with
`SPEC/FLAGS`, which load both trap flags (`AD FLAGS`, `JFCL FLAGS`, `SET
AROV`, `SET PDL OV`, `NO DIVIDE`, `CLR FPD`), and the carry flags of DMOVN
([`discrepancies.md`](discrepancies.md), "Trap 1 and Trap 2: each flag
word loads them" and "DMOVN: the carry flags of the complement"). They
also run PUSHJ, JSR, JSP (DBus input 0), DMUL, the byte instructions,
JFFO (the byte loop), and FAD, FMP and DFAD (`SPEC/EXPTST`). A DPB of a 7-bit byte 5 into a word with bit 35
set keeps bit 35; with bit 35 of DBM input 1 as 0, its four runs differ.

120 random floating point cases from a fixed seed run FAD, FADR, FSB,
FSBR, FMP, FMPR, FDV, FDVR, FIX, FIXR, FSC, DFAD, DFSB, DFMP and DFDV. A
third of the exponents are near 0 or 377, so that results overflow and
underflow (`SPEC/EXPTST`). 42 DMUL cases have random double words, and
the two cases of [`discrepancies.md`](discrepancies.md), "DMUL: the
carry flags of QMULT". Mutants (2026-11-28, before the masks):
without the FXU term, 32 runs differ; without X in Floating Overflow,
62; without X in Trap 1, 66.
If each `MULTI PREC` word needs FL 02, 26 runs of DFSB stop.

The run executes these codes (both fills, with the halt path):

| Field | Codes (octal) |
|---|---|
| `AD` | 0 1 2 5 11 21 22 23 24 25 30 31 32 33 34 35 36 37 40 41 42 44 45 46 47 50 51 55 57 65 70 72 73 74 |
| `DEST` | 0–7 |
| `SHSTYLE` | NORM, ROT, ASHC and LSHC left and right; ONES and DIV left |
| `SKIP` | 31 32 33 35 36 42 51 52 53 55 56 62 63 64 66 70 |
| `DISP` | 1 12 13 34 37 41 62 64 65 66 67 70 |
| `DBUS`, `DBM` | 0 1 2 3; 2 3 4 5 6 7 |
| `RAMADR` | 0 1 2 4 6 7 |
| `SCAD`/`SCADA`/`SCADB` | 1/1/0 2/0/0 2/0/1 3/0/1 3/1/0 3/1/3 3/3/3 4/0/1 4/1/0 4/1/1 4/1/2 5/1/0 6/0/0 7/1/0 7/3/0 7/7/0 |
| `SPEC` | 0 1 2 3 4 5 6 10 15 17 21 25 27 36 40 43 44 45 46 47 61 |

Modelled, but no case exercises it: PXCT ON and PREVIOUS EN 1, so XR
PREV 1 and the previous block of `RAMADR` 4; `SPEC/PREV`, `SPEC/LDPXCT`,
`SPEC/MEM WAIT` and `SPEC/CLRCLK`; the VMA flags from `DP FUNC`; the USER
terms in user mode; INTERRUPT REQ 1 and `SKIP/INT`; the NICOND trap
codes; `SCADA` 2–7, and `SCADB` 1 and 3. Some of these rest on readings at overview scale (DPEB E126,
E140, E175; DPE9 E125; CRA2 E147; DPMC E1). They need a closer reading
before a case reaches them.

`RAMADR/#` takes the address through DBM. Of the 173 words that use the
RAM file with `RAMADR/#`, all have `DBM/#` **[measured]** 2026-11-27 (a
scan of the ITS listing 262).

Unit tests in `machine.rs` run single memory cycles with hand-written
words: a write, a cycle with READ and WRITE, and RPW CYCLE. Each fails
without its rule.

Mutants of the memory model: a write of MB in place of DP stops each
case; no FORCE RAMFILE gives four differences. An AC write at the end of
a read survives: FORCE RAMFILE gives the DBus the same RAM file word,
so the write does not change it. The MUL dispatch on QR 37 of the same
cycle now gives differences in IMUL and MUL. The right shift with 0 into
the sign gives differences in IMUL, MUL, ASH and ASHC.

Mutants of the shifts: `SCADB` `SHIFT` with 0 in bits 00 and 01 gives
differences in ASH right, ASHC and LSH. A last `MULTI SHIFT` word that
changes the data path gives differences in ASH right, LSH and ROT.

## Stage 2: I/O and the console

Stage 2 connects the model to the devices of `emu/ks10-machine`: the
Unibus adapters, the devices behind them, and main memory. The uop
`Machine` implements `ks10_machine::boot::Processor`, so the boot
commands of `ks10-machine` run on it.

### I/O cycles

An I/O cycle is a memory function with VMA I/O, WRU or VECTOR. All I/O
is physical **[manual]** (EK-OKS10-TM-002 5.6.3). The model counts bus
time in microcycles.

- **Command/address.** The word that starts a read cycle sends the
  command/address. The controller reads its register at this point. The
  word reaches MB with the data cycle. The word that completes the cycle
  reads MB. If the data cycle has not come yet, the processor clock waits
  for it **[manual]** (5.6.1), so the model gives the data cycle in that
  microcycle.
- **Write.** The word that completes a write cycle sends the data. The
  controller then asserts I/O BUSY **[manual]** (5.3.6).
- **I/O LATCH** (CRA2 E148, E183, E184). At each clock, I/O LATCH takes
  (I/O LATCH AND NOT `CLR IO LATCH`) OR BUS I/O BUSY OR BUS I/O DATA
  CYCLE. The skip input NOT I/O LATCH comes from E98, which loads at
  SYNC (E31). So `SKIP/-IO BUSY` sees the latch of the previous
  microcycle. `CLR IO BUSY` sends CLR BUSY on the bus, and the
  controller ends I/O BUSY **[manual]** (EK-0KS10-TM-001, Figure 5-28).
- **Device time.** Each `SPEC/NICOND` word counts one instruction. At
  that word the 1 ms clock, the CTY service of the 8080 and the devices
  first run to the count, and then the count increases. This is the
  order of `emu/ks10-core-soft`, so a device event comes before the same
  instruction in both. One millisecond is `Machine::per_ms`
  instructions, by default `INSTRUCTIONS_PER_MS` (`emu/ks10-machine`). An instruction that an interrupt
  stops and that starts again later (BLT: `CLEANUP AND TRAP`, itspag
  `PF-INT`) passes `SPEC/NICOND` again and counts twice. The 1 ms page
  fail does not: `PF-INT` updates the time and continues the instruction
  (`PAGE-CONTINUE`) **[microcode]**. The instruction count is the time
  base of the devices by design ("Stage 4", "Time and the boot of
  ITS").
- **The CRAM load of the console.** The CRA has a diagnostic address
  register and the 12-bit latch of its 8646 transceivers (EK-OKS10-TM-002
  5.3.8, 5.4.6). `cram_address_load` loads the register.
  `cram_reset` clears the microinstruction register (`mir_clear`). The
  next cycle runs the zero word, whose dispatch selects the diagnostic
  address (5.4.6). `run_ticks` runs the processor for a number of ticks;
  the model of the board uses it while CLK RUN is set.
  `cram_write` writes 12 bits of the control RAM word at the diagnostic
  address, with the diagnostic function 0 to 7. The bits of each
  function come from the 8080 program and `.RAMFILE`
  (`cram::write_segment`). The model has no CRAM parity, so it drops the
  parity bits.
- **Time with the clock stopped.** The device time (`Machine::now`) is
  the instruction count plus `idle`. `Machine::idle` adds time while the
  processor clock is stopped: at each unit, the 1 ms clock and the
  devices run as at an instruction boundary, and no instruction counts.
  The model of the CSL board (`emu/ks10-csl`) calls it, because the 8080
  starts the disk transfers of the boot before the KS10 clock runs
  ([`console-interface.md`](console-interface.md)). With `csl_model`, the
  8080 program serves the CTY, and the CTY service of the model does not
  run.

The controllers:

| Cycle | Answer | Source |
|---|---|---|
| Read, controller 0, address bit 19 | The console instruction register, after 2 microcycles, with I/O DATA CYCLE if the 8080 set it in register 114 | CSL4 E90, E106; 5.3.6 **[manual]**; `cmds.m80` EXINT **[its]** |
| Read, controller 0, address 100000 | The memory status register (`ks10-machine`, `MemStatus`), after 2 microcycles, with I/O DATA CYCLE and no I/O BUSY | 5.7.8 **[manual]**; time **[estimate]** |
| Read, controller 1 or 3 | I/O BUSY for 4 microcycles, then I/O DATA CYCLE | 5.3.6, 5.9.5 **[manual]**; time **[estimate]** |
| Write, controller 0, 1 or 3 | I/O BUSY for 4 microcycles after the data | 5.3.6 **[manual]**; time **[estimate]** |
| WRU | Bit 18 + n for each adapter n that requests on the level; no data cycle and no I/O BUSY | 5.3.7, 5.6.2 **[manual]** |
| Vector, controller n | I/O BUSY for 4 microcycles, then the vector with I/O DATA CYCLE | 5.9.6 **[manual]**; time **[estimate]** |

The WRU cycle sends PI CURRENT, the highest level in progress, on bus
data 15–17 (DPEB E134, E96). A register with no device gives no answer
([`unknowns.md`](unknowns.md)). The model stops on a read of another
register of controller 0, and on a read that no controller answers.

### The console

The console board (`Csl` in `machine.rs`) has RUN, CONTINUE, EXECUTE,
TRAP EN, 1 MSEC EN, CACHE EN, HALT LOOP, the console instruction
register (8080 registers 102 to 112) and the data cycle bit of register
114 **[its]** (`cmds.m80`, `hcore.m80`, `condef.m80`).

- **Master reset** (`master_reset`) does what the 8080 does at the start
  of a boot command: MRINT clears RUN, EXECUTE and CONTINUE, and gives
  CRAM RESET, DP RESET and the bus RESET. SM1 deposits all ones in
  location 0, sets the CRAM address to 0, and waits for HALT LOOP.
  BT.GO then sets 1 MSEC EN, CACHE EN and TRAP EN **[its]** (`hcore.m80`
  MRCMD, MRINT; `cmds.m80` SM1, BT.GO; `condef.m80` DEFLTE, TRPDEF).
  While SM1 runs, 1 MSEC EN is 0, and the wait of the 8080 is longer
  than 1 ms **[estimate]** (the comment of `console_reset`). The model
  therefore clears the 1 ms flag with one tick.
- **Start** (`start_at`) is the command ST: the console instruction
  register gets JRST to the address, register 114 selects I/O DATA
  CYCLE, and the 8080 sets EXECUTE and CONTINUE. The microcode reads the
  register (inout, `CONT`) and clears CONTINUE. RUN is 0, so the
  microcode halts at the end of the JRST: halt code 2 in location 0, PC
  in location 1, and the halt status block (inout, `HALTED`). After
  LONG.DELAY the 8080 sets CONTINUE and RUN **[its]** (`cmds.m80` STINT,
  EXINT, DNF, COCMD). The microcode then starts at PC without a
  `SPEC/NICOND` (inout, `CONT`: `J/XCTGO`).

### Results

**[measured]** 2026-11-27, the ITS listing 262:

- `emu/ks10-core-uop/tests/console.rs`: after the master reset, ST 1000
  runs MOVEI and HALT; the halt code is 1 and the PC is the address of
  the HALT. A program of IOWRI, IORDI, IOWRQ, IORDQ, IOWRBQ and IORDBQ
  on the status register of adapter 3 and the WC register of the disk
  RH11 gives the ACs that the register formats give
  (`spec/devices.toml`). Both fills.
- `emu/ks10-core-uop/tests/its_boot.rs`: BT loads the boot loader from
  the disk image of the ITS build and starts it at 1000. The test gives
  "its" and ESC G at the DSKDMP prompt (`tests/its-boot/boot.script`).
  It logs in and passes when the listing of `:listf sys;` shows the
  free blocks ("Stage 5").

Mutants of the I/O model: no I/O BUSY on a read or a write, and an I/O
LATCH without the BUSY term, each give differences in the ACs; a byte
write as a word write gives a difference; a console decode with the
wrong polarity stops both tests. Two mutants survive, and the
instructions cannot show them. A skip from I/O LATCH without E98 only
changes the number of loops in IOWAIT. A byte read as a word read reads
the same register, because the RH11 of `emu/ks10-machine` ignores the
low bit of the register address.

## Stage 3: the page table and the cache directory

Stage 3 writes the page table and the cache directory. "Stage 5" gives
the translation of an address and the cache hits.

### The tables

From M8621-0-DPM6 rev C, M8621-0-DPM7 rev B, M8621-0-DPMA rev B and
M8621-0-DPMC rev D **[manual]**:

- **Page table** (DPM6). It has 512 entries, by VMA 18–26. Each RAM pair
  has the address VMA 19–26. NOT VMA 18 enables the left half, and VMA
  18 OR VMA SWEEP the right half. An entry takes VALID from DP 18,
  WRITEABLE from DP 21, CACHEABLE from DP 22, USER from VMA USER, and
  the physical page 16–26 from DP 25–35.
- **Page write.** `SPEC/PAGE WRITE` (group 10 code 4) sets PAGE WRITE
  EN (DPMC E3). The write takes place in the next word, with the DP of
  that word and the VMA before it loads (DPMA E119, E134). The microcode
  agrees **[microcode]** (itspag: "Load page table on next
  instruction").
- **Cache directory** (DPM7). It has 512 entries, by VMA 27–35, in two
  halves by VMA 27, or both halves with VMA SWEEP. An entry takes VALID
  from NOT VMA PHYSICAL, USER from VMA USER, and the page from VMA
  18–26. The cached words are in the RAM file at 1000–1777.
- **Cache write** (DPMA E22, E110, E134). The directory writes at the
  end of a memory cycle that is not an AC reference and that main memory
  does not stop, and at each word while VMA SWEEP is set.
- **Sweep.** `SPEC/SWEEP` (34) is SET SWEEP (group 20 code 4) and PAGE
  WRITE. SET SWEEP also loads VMA (DPE5 E205, E601), and sets VMA SWEEP
  with it (DPM4 E189). `SPEC/CLRCSH` (24) is SET SWEEP only, and
  `SPEC/LDPAGE` (14) is PAGE WRITE only. With DP 18 = 0 and a physical
  VMA, one sweep word thus clears two entries of each table.

### Results

**[measured]** 2026-11-27, the ITS listing 262:

- `emu/ks10-core-uop/tests/console.rs`: `WRUBR` of a zero word ends with
  `SWEEP` (inout, `WRUBR`), and leaves all 512 entries of both tables
  written and not valid. Both fills. The mutants "PAGE WRITE in the same
  word", "SET SWEEP without the VMA load" and "VMA SWEEP without the
  right half" each fail the test.
- A boot of ITS in step with `emu/ks10-core-soft` (2026-11-27) found a
  difference of Trap 1 after an ADD of the boot loader. The microcode
  and DPE9 decide it ([`discrepancies.md`](discrepancies.md), "Trap 1
  and Trap 2: each flag word loads them"). The result of the boot is in
  "Stage 4", "Results".

## Stage 4: the APR, interrupts and bytes

Stage 4 adds the APR flags and enables, the bus interrupt requests, the
page fail from INT OR ERR, DBus input 0, DBM inputs 0 and 1, the byte
insertion of DBM and the byte dispatch. All come from the schematics
**[manual]** (MP00540); the drawing and the chip numbers are in the code.

### The APR

- **Flags** (M8621-0-DPMB rev B). APR flags 24–31 are 74LS74
  flip-flops. `SPEC/APR FLAGS` loads them from DP 24–31 (DPM5 CLK APR
  FLAGS). DP RESET clears them (DPMA E23, E87). Asynchronous presets set
  them: 26 BUS AC LO, 27 NXM ERR, 28 BAD DATA ERR, 29 CORRECTED DATA, 31
  CSL4 INT 10. Flag 30 has no preset: the microcode sets it (inout,
  `TOCK`).
- **The 8080.** Flag 25 presets CSL4 E161, the interrupt of the 8080
  (M8616-0-CSL4 rev C). The model rings the doorbell of the 8080 when
  flag 25 goes to 1. A write of the 8080 to 116 gives CSL4 INT 10 L, a
  pulse through E171, E170 and E163, which presets flag 31.
- **Enables.** `SPEC/APR EN` loads E123 and E132: the enables of flags
  24–31, TRAP EN (DP 22), PAGE EN (DP 23) and DP 32. DPEB E173 loads
  the level from DP 33–35 at the same word.
- **APR INT REQ** is a flag with its enable, or DP 32 (E131, E140, E135,
  E97). The decoder DPEB E166 puts it on BUS PI REQ of the level. Level
  0 selects an output with no connection, so it gives no request.

### Interrupt requests

- **Two latches.** DPEB E167 loads the BUS PI REQ lines and INTERRUPT EN
  at each clock (M8620-0-DPEB rev B). A level requests with a program
  request, or with a latched bus request if the level is active (E168,
  E154, E161). INTERRUPT EN is PI ON and the highest request above the
  highest level in progress (E147, E134, E148); E167 R7 is INTERRUPT
  REQ. A bus request thus reaches INTERRUPT REQ two clocks after the
  line. KS10FPGA has one latch: it takes the bus requests into the
  priority logic without a register **[emulator]** (KS10FPGA 5090e7a1,
  `pi.v`, `piREQEST`). The model follows the drawing.
- **PI NEW** (E147) is the highest level that requests, else 7. The
  drawing names the inputs of the 74148 from D0 (the highest priority)
  to D7. DBus input 0 gives it in bits 19–21, for the dispatch of the
  microcode (inout, `PI`).

### The page fail from INT OR ERR

- **Condition.** INT OR ERR is (MEMORY CYCLE AND NOT VMA PHYSICAL AND NOT
  MEM WRITE AND (INT OR 1MS)) OR NXM ERR OR BAD DATA EN (DPM6 E15, E9).
  DPM5 E21 gives PAGE FAIL DELAY in the word that completes the cycle:
  MEMORY DELAY AND PAGE FAIL EN AND NOT VMA JUST LOADED (M8621-0-DPM5
  rev B).
- **NXM ERR** (M8621-0-DPMC rev D, E4, E10). If MEM BUSY does not come
  within three bus cycles of a BUS MEM CYCLE (COM/ADR +2), NXM ERR sets
  (EK-OKS10-TM-002 5.6.5). An I/O cycle is no BUS MEM CYCLE (DPMC E39).
  NXM ERR holds until CLEAR MEM CYCLE, which is MEM WAIT AND SYNC (DPM5
  E54). RESET A gives MEM WAIT (DPM5 E8). NXM ERR presets APR flag 27
  (DPMB E139). The microcode reaches `HARD` with code 5 and clears NXM
  ERR with `ABORT MEM CYCLE` (itspag, `PFD`, `HARD`). The model takes
  no time for the three bus cycles ([`unknowns.md`](unknowns.md)).
- **The word.** CSL5 E32 gives PAGE FAIL, which turns off the DPE/M
  clock (E54; M8616-0-CSL5 rev D). The CRA clock runs. CRA2 E34 moves
  the stack as for a CALL, so the stack holds the address of the word,
  and all bits of the next address are 1 (M8622-0-CRA2 rev B). The
  microcode at 3777 takes the interrupt, or updates the time and
  returns to the word with `RETURN [0]` (itspag, `PAGE-FAIL`, `PF-INT`,
  `PAGE-CONTINUE`).
- **VMA JUST LOADED** (DPMC E10) loads VMA EN AND SYNC at each T CLK J
  (M8621-0-DPMC rev D). It is 1 for one tick after a word that loads
  VMA. The model takes it as 0 in the word that completes a cycle
  ([`unknowns.md`](unknowns.md)).
- **Page fail dispatch.** DBM input 0 gives the dispatch in bits 18–21
  (DPM6 E116, E115, E9, E47, E124, E41). PAGING OK enables the 74148
  E116. Its inputs are page not valid, USER of the page and of VMA
  differ, and a write test of a page that is not writeable. NXM ERR
  gives 1 in bit 19 (PF DISP 04), and BAD DATA ERR in bit 20 (PF DISP
  02; E115). The codes
  agree with the dispatch table of the microcode **[microcode]** (itspag,
  `PFD`: 12, 13, 10, and 11 for the 1 ms timer; 1, 3, 5 for an
  interrupt, parity, NXM).

### DBus and DBM inputs

- **DBus input 0** (M8620-0-DPE3 and DPE4 rev B): the program flags in
  bits 00–06 and 09–12, PI NEW in 19–21, 1 in 22–25 (+3V), VMA 26–35
  (DPE5 E156, E176, which load with VMA), and 0 in the other bits.
- **DBM input 1** (`BYTES`, M8621-0-DPM1 and DPM2 rev B): SCAD 01–07 in
  turn, from bit 00; bit 35 is DP 35 (DPM2 E188: input 1 is on the line
  of input 3). So a 7-bit byte in byte 5 keeps bit 35 of the word.
- **DBM input 0**: bits 00–16 as input 1, bit 17 SCAD 00, the page fail
  dispatch in 18–21, TRAP EN, PAGE EN, the APR flags in 24–31, APR INT
  REQ in 32. The inputs of bits 33–35 have no connection
  ([`unknowns.md`](unknowns.md)).
- **DBM input 2** (`EXP`): bit 00 is 0, bits 01–08 are SCAD 02–09, bits
  09–17 are DP 09–17, bits 18–23 are 0, bits 24–33 are DPMC MSEC COUNT
  24–33, and bits 34–35 are 0. The MSEC counter (DPMC E181, E189, E180)
  counts 4.1 MHz in 12 bits and wraps about each millisecond, as the 2^12
  units of `TOCK`. Its two low bits do not reach DBM. The model counts it
  on the time base of the devices ("Time and the boot of ITS").
- **Byte insertion.** DPM1 E94 decodes `SPEC` 1 to 5 while DBM SEL 4 is 0
  and DBM SEL 1 is 1, and clears SEL 2 of that byte (E72, E86). With
  `DBM/DP`, byte n (bits 00–06, 07–13, 14–20, 21–27, 28–35) then takes
  input 1.
- **Byte loop.** If DP depends on D, DP and the DBus form a loop with
  byte insertion: only the inserted byte is defined (`[]_FE`: simple,
  JFFO; extend, `EDNOP1`). The model computes the word twice, with the
  other bits 0 and 1. It stops unless DP passes D through, the word has
  no other use of DP, and the next word gives the same registers and
  outputs from both. In both uses the next word masks the bits.
- **Byte dispatch** (M8620-0-DPE3 rev B, E77, E47, E18, E10, E9). If S
  is 7 and P is 1, 8, 15, 22 or 29, BYTE DISP 09–11 are NOT DP 01, NOT DP
  02 and NOT DP 04; else 0. The codes agree with the dispatch table of
  the microcode **[microcode]** (simple, `LDB1`).

### Time and the boot of ITS

Design decision 2026-11-28: the model and `emu/ks10-core-soft` do not
run in step. `emu/ks10-core-soft` does not run the microcode, and the
microcode can have behaviour that is not intended. So the instruction
semantics of `emu/ks10-core-soft` do not follow each detail of the model.
Each processor boots ITS in its own test. The single-instruction test
compares them at each instruction, with the cases of
[`impldef.md`](impldef.md) ("Single instructions").

The time base ([`time.md`](time.md), "Points decided", gives the
decided change of the time base; until it is made, this is the time
base):

- The devices run on the instruction count (`Machine::per_ms`, at
  `SPEC/NICOND`). This time base is a convention of the emulators, not
  of the hardware. With `Machine::wall_clock`, the host gives the 1 ms
  ticks (`Machine::tick`, for `neoks10 run --pace normal`).
- The timing values of the I/O model are estimates
  ([`unknowns.md`](unknowns.md)).
- **Interrupt timing.** The microcode takes a request some clocks after
  it comes, at the page fail of the next instruction fetch. The
  instruction at which it takes the interrupt thus depends on the
  microcycles of the instructions. `emu/ks10-core-soft` takes a request
  at the next instruction boundary.
- More values of the microcode depend on the microcycle of a tick or a
  request: the PC sample table ("Stage 5"), and the quantum counter of
  ITS (`TOCK` adds a tick only if no PI level is in progress: inout,
  `TOCK`).

The bus semantics come from the microcode and the schematics, and the
DEC diagnostics check them. The timing in microcycles is for the
co-simulation of the model with the logic in `rtl/`.

**The idle loop.** Design decision 2026-11-29: the model has
`Machine::step_idle`, as `emu/ks10-core-soft` has (the loop `AOJA 0,17`
of the ITS null job, [emulator.md](emulator.md), "Time"). `step` stays
the model for the RTL and does no passes at once.

- At the end of an instruction, if the next one is a pass of the loop,
  `step_idle` does that pass one microcycle at a time. Then it checks
  that the pass changed only the AC (plus 1), the 2901 registers that
  take the new AC, the instruction count, the microcycles and the
  ticks, and that it wrote no memory and printed nothing.
- If so, it does the next passes at once: the same changes, as many
  times as there are passes. It stops before the AC reaches
  377777,,777777 or 777777,,777777, before the next device time at
  which the 1 ms clock, the 8080 or a device can do something, and at
  the limit of the caller.
- **[measured]** 2026-11-29, `emu/ks10-core-uop/tests/idle.rs`: the boot
  of ITS to the listing of `SYS;`, once with `step` and once with
  `step_idle`, ended at the same instruction count (137370648) with the
  same state, memory and CTY output. 117929940 instructions were passes
  at once.
- **[measured]** 2026-11-29, the test `its_boot` alone, release: 96.5 s
  with `step`, 24.7 s with `step_idle`, with the same counts of
  instructions, microcycles and cache hits.
- **[measured]** 2026-11-29, the test `its_boot` alone, release, after
  the carry chain as one addition, the PI request as one mask and no
  copy of the 2901 state for a byte loop that does not exist: 23.44 s
  and 25.38 s before, 20.06 s to 21.66 s in three runs after, with the
  same counts. Before the change, a counter in a copy of `its_boot`
  found 195 million microcycles that ran one by one. The rest of the
  903 million were idle passes at once. With callgrind, `neoks10 run
  --cpu uop` with `tests/its-boot/boot.script` took about 1520 host
  instructions for each of them.

### Results

**[measured]** 2026-11-27, the ITS listing 262:

- `emu/ks10-core-uop/tests/console.rs`: an APR interrupt on level 1 with
  a return by `JRST 12,@`. The ACs, the halt PC and the RDAPR and RDPI
  words have the values of the KSDEFS formats. The model takes the
  interrupt one instruction later than `emu/ks10-core-soft`, as the two
  latches of DPEB E167 give. Both fills. The mutants "no bus request
  latch", "APR FLAGS not loaded", "enables ignored" and "PI NEW wrong"
  each fail the test.
- Unit tests in `machine.rs`: the page fail dispatch gives the codes of
  `PFD`, and the byte dispatch the codes of `LDB1`.
- `emu/ks10-core-uop/tests/instructions.rs`: PUSHJ, JSR, JSP and DMUL
  with the flags set agree (DBus input 0).
- A boot of ITS (the 8080 BT command, then "its" and ESC G at the
  DSKDMP prompt) in step with `emu/ks10-core-soft`: the model agreed up
  to the first virtual memory cycle with PAGE EN; the boot continues in
  "Stage 5". With the mutant "page fail without the stack push", the
  first 1 ms page fail does not return, and the model stays in the halt
  loop after 1 002 instructions.

## Stage 5: paging

Stage 5 translates virtual addresses with the page table, takes page
fails from it, and reads hits from the cache. The microcode fills the
page table on a page fail (itspag, `PFMAP`) with the page write of
Stage 3. All come from the schematics **[manual]** (MP00540).

- **PAGED REF** (DPM9 E38, E119; DPM8, DPM9 E153 to E179). In a virtual
  memory cycle with PAGE EN, the bus address is the physical page 16–26
  of the entry of VMA 18–26, and VMA 27–35 in the page. An AC reference
  (VMA AC REF) does not use the page table.
- **Page fail** (DPM6 E116, E124, E41, E72). With PAGING OK, the entry
  page-fails if it is not valid, if its USER differs from VMA USER, or
  for a write test of a page that is not writeable. PAGE FAIL EN is that
  (E116 ANY) or INT OR ERR. The page fail takes place in the word that
  completes the cycle, as in Stage 4.
- **STOP MAIN MEMORY** (DPM5 E47) is AC REF OR PAGE FAIL (DPM6 E54) OR
  CACHE HIT, in every word. Then no bus cycle takes place, and the RAM
  file and the cache directory take no cache data (DPMA E22, E110). So
  `ABORT MEM CYCLE` after a page fail, which is a MEM WAIT with MEMORY
  CYCLE still 1, writes no tag.
- **Cache hit** (DPM7 E114, E41, E163, E177, E185). A read without CACHE
  INH of a valid, cacheable page that does not page-fail hits if CSL3
  CACHE EN is 1 and the tag holds VALID, VMA USER and VMA 18–26. The
  model has no parity bits, so the parity compare (E155, E163 A4) is
  equal. A hit stops main memory and sets FORCE RAMFILE (DPM5 E14): the
  DBus takes the word from the RAM file at 1000 + VMA 27–35.
- **VMA JUST LOADED** is also in CACHE HIT (DPM7 E41). The model takes it
  as 0 in the word that completes the cycle ([`unknowns.md`](unknowns.md)).

**The PC sample table.** The ITS microcode stores a PC word at each
millisecond in a table (itspag, `PF-INT`, `.IF/PCST`). It takes the
sample in the 1 ms page fail, and backs up the PC if that cycle is not
an instruction fetch. `emu/ks10-core-soft` samples at the instruction
boundary. The PC word thus depends on the microcycle of the tick
("Stage 4", "Time and the boot of ITS").

### Results

**[measured]** 2026-11-27, the ITS listing 262:

- A boot of ITS in step with `emu/ks10-core-soft`: ITS turns on paging
  after 4 731 024 instructions, and prints "DB ITS 1652 IN OPERATION" on
  the CTY after 11 012 654 instructions, about 95.9 million microcycles.
  The two processors agreed after each instruction and in main memory at
  the end. The run has 510 interrupts; the model takes each 1
  or 2 instructions after `emu/ks10-core-soft` could. The cache answers
  6 185 535 reads, and `emu/ks10-core-soft` has no cache: the cache data
  stays coherent. A longer run, in which ITS logs in its system job,
  first differs in the high address bits of a page fail word
  ([`impldef.md`](impldef.md), `pfw-address-high`). With these bits of 7
  page fail words taken from the model, it agreed to 40 000 000
  instructions, with 3 842 interrupts.
- On the way, the run in step found three errors of
  `emu/ks10-core-soft` against the schematics and the microcode: GOEXEC
  in executive mode takes PCU from bit 6 of the new flags word (DPE9
  E46; KS10FPGA 5090e7a1, `pcflags.v`, agrees **[emulator]**); `IW`
  (SETZM and others) starts a write test of E at AREAD, so a page fail
  is a write (ks10, `IW`); RDTIME has the two low bits of the counter 0
  (DPM2 E165, E188).
- Before STOP MAIN MEMORY had the page fail term, `ABORT MEM CYCLE`
  wrote a valid tag and a stale word into the cache, and the fetch after
  the page fail of 146324 read the instruction before it. The run in
  step found this at instruction 4 731 025.
- Unit test in `machine.rs`: each missing term of E114 gives no hit.

**[measured]** 2026-11-28 (`emu/ks10-core-uop/tests/its_boot.rs`, a
release build): the model alone boots ITS with the answers of
`emu/ks10-core-soft/tests/idle.rs`, logs in and lists `SYS;`. "IN
OPERATION" comes after 11 110 654 instructions, the login after
137 351 964, and "FREE BLOCKS" after 137 519 408 instructions, 904 million
microcycles. The cache answers 13 883 897 reads. The current time of
the run is in "Time and the boot of ITS".

## The instruction record

The co-simulation compares the logic in `rtl/` with the model at each
microcycle ([`AGENTS.md`](../AGENTS.md), "Rules for the logic"). The
logic also gives a record at each completed instruction, and the model
gives the same record. `emu/ks10-core-uop/src/record.rs` defines it.
`ks10_uop_step` also gives a record of each microcycle ("The C
interface"). The co-simulation of [`pl-core.md`](pl-core.md) uses it.

- The model takes the record at the end of each microword with
  `SPEC/NICOND`, after all writes of that word.
- `pc` is the 2901 register PC. `INCPC` adds 1 to it at the start of an
  instruction, so at `NICOND` it holds the address of the next
  instruction (simple.42, `INCPC`; ks10, `DONE`) **[microcode]**.
- The record also has the instruction count, the microcycle count, the
  program flags and the 16 ACs of the current block.
- `writes` and `write_hash` cover the memory writes of the processor
  since the record before. The hash is FNV-1a over the address and the
  word of each write. A BLT can write many words, so the record does not
  keep the words.
- The console `JRST` of ST and BT has a record. The halt loop has none.
  The halt after the `JRST` of ST writes 19 words, which go into the
  record of the first instruction of the program.

**[measured]** 2026-11-28 (`emu/ks10-core-uop/tests/record.rs`): ST 1000
of MOVEI, MOVEM, AOS and HALT gives 4 records, with the PC values
1000 to 1003 and one write for each of MOVEM and AOS. Both fills. A
mutant that hashes the word before the address fails the test.

### Start at an instruction boundary

`Machine::processor_state` and `Machine::set_processor_state` read and
set the processor state of a checkpoint ([`checkpoint.md`](checkpoint.md),
[`state.md`](state.md)). `spec/state.toml` gives the place of each field
in the ITS microcode: a 2901 register, a workspace word of the RAM file,
or a register of the hardware.

The boundary is the end of a `SPEC/NICOND` word, where the record is
taken. The 2901 register PC then holds the address of the next
instruction, and the fetch of that instruction has started (ks10,
`DONE`, `NEXT INST FETCH`) **[microcode]**. A load does not set up that
fetch. It starts as after a `NEXT INST` word without a fetch:

1. A new model gets a reset. The microcode then reaches the halt loop,
   and the 2901 and the RAM file hold the constants of the power-up.
2. The load sets the fields of the state. The hardware copies follow
   them: the APR enables are `WORK[APR]` (inout, `WRAPR`), the PI
   hardware is the value of `LOADPI`, and the AC blocks come from UBR.
3. The page table and the cache directory get no valid entry, as after
   `CLRPT` and the cache sweep of the microcode.
4. The microcode continues at `NICOND` with the dispatch of NICOND 09 to
   11 (simple, `NICOND`). A trap that is due thus comes before the next
   instruction. In the usual case the dispatch goes to `START`, which
   fetches the instruction at PC.

A 1 ms tick that the microcode has not taken (the 1 ms flag is set) is a
tick that is due: `processor_state` gives the `last_tick` of the tick
before. The load raises the tick again, as the `NICOND` word does.

**[measured]** 2026-11-29 (`emu/ks10-core-uop/tests/resume.rs`, `make
microcode`): machine A boots ITS, logs in and lists `SYS;`. At 11 device
times, from the boot loader to the listing, a machine B starts from the
state of A. Three of these boundaries have a 1 ms tick due. B has the
other fill of the power-up state, and random values in the 2901
registers HR, AR, ARX, BR, BRX, T0, T1 and Q, in SC, FE, MB and in the
microcode stack. A and B then run 300 000 instructions each. In each
case the PC, the flags and the ACs of each instruction, the device time
and the CTY output agree, and so do the processor state and the memory
at the end. Thus no register outside `spec/state.toml` has an effect on
the run at these points.

- The memory writes of the two machines differ after the start. B has no
  page table entries, and each refill of the ITS microcode writes the
  page table word back with its age bit cleared (itspag, `PAGE-REFILL`).
  The memory at the end is the same. A possible reason is that ITS clears
  a hardware entry when it sets the age bit of its word, so a valid entry
  always has a clear age bit **[estimate]**.
- 12 mutants of the load each fail a test of `resume.rs`: no tick at the load, no
  correction of `last_tick`, no PI hardware, no APR enables, no APR
  flags, no `TIME1`, no `TTG`, no `FLG`, no AC block, a start at `START`
  without the dispatch, and no clear of the page table or of the cache
  directory.
- The tests without the disk check that a state comes back the same, and
  that a trap that is due comes first (TRAP 1 at `NICOND`+3, TRAP 1 and 2
  at `NICOND`+1).

### The C interface

`emu/ks10-capi` is the C interface of the model, for the testbench of the
co-simulation. `spec/capi.toml` defines it; `make gen` writes the header
`tb/gen/ks10_capi.h` and the Rust types of the crate. Each function of the
crate has the function type of `spec/capi.toml`, so a function that
differs does not compile.

- `ks10_uop_new`, `ks10_uop_master_reset`, `ks10_uop_deposit` and
  `ks10_uop_start` make a model, run its power-up sequence, load a
  program and start it with ST.
- `ks10_uop_next_record` runs to the next instruction record, or stops
  after a number of microcycles (`KS10_LIMIT`, for example in the halt
  loop).
- `ks10_uop_step` runs one microcycle and writes a microcycle record
  (`ks10_ucycle`): the state after the microcycle, the writes of the
  microcycle, and the log of the bus and the devices (the answer to an
  I/O cycle, INT 10, the bus request lines, the device writes to main
  memory). `ks10_uop_take_record` gives the instruction record of the
  last step, and `ks10_uop_device_writes` the words of the device
  writes. The model keeps the log in `Machine::log` (`CycleLog`).
- A stop of the model gives `KS10_STOP`, and `ks10_uop_stop_text` gives
  its reason. A NULL pointer gives `KS10_NULL`. A panic does not cross
  the interface: it gives `KS10_PANIC`.

**[measured]** 2026-11-28: `tb/capi/smoke.cpp`, which `make check`
builds and runs, links the static library and runs the program of
`emu/ks10-core-uop/tests/record.rs` through the interface. It gets the
same records. A mutant of the library that adds 1 to the PC of the
record fails it.

## DEC diagnostics on the model

`emu/ks10-core-uop/tests/diag.rs` runs the programs of SMCPU.CMD on the
model, with the switches and pass criteria of `emu/ks10-core-soft`
([`emulator.md`](emulator.md), "Diagnostics"). The diagnostics are
recorded data of the machine (rank 2), so they check the microcode paths
and the data path without `emu/ks10-core-soft`. `make diag` runs them.
A program that reaches a function that the model does not have is
PENDING: it is neither a pass nor a failure.

**[measured]** 2026-11-27, the ITS listing 262:

- Pass: DSKAA to DSKAH (PASCNT), DSKAI to DSKAM, DSKCA to DSKCF and
  DSKBA ("END PASS n."). Under SUBSM, the instruction counts equal those
  of `emu/ks10-core-soft`.
- DSKCG runs tests 1 to 8 without an error, with the fixture of
  `emu/ks10-core-soft`, to the start of test 9 (035223). The model counts
  1 706 706 instructions and `emu/ks10-core-soft` 1 706 705. The model
  also counts the JRST with which the console starts the program.
- Not run: DSKEA and DSKEC, for the reasons of `emu/ks10-core-soft`. On
  the DEC microcode they pass ("DEC microcode").
- Not run: DSKEB. Its cache tests tell a hit from a miss by time: RDTIME
  before and after a page of JFCLs, against a threshold in ticks of the
  4 MHz clock (DSKEBM.MAC, `PHYCHK`, `CACCHK`). The time base of the
  model counts instructions, so a page takes the same time with and
  without hits. **[measured]** 2026-11-28: under SUBSM with the switches
  000100, the model fails the first cache test, "PHYSICAL EXEC CACHE
  CHECK, CACHE HITS WHEN MISSES EXPECTED".

## DEC microcode

Design decision 2026-11-29: the project does not exclude systems other
than ITS. TOPS-10 and TOPS-20 run on the DEC microcode, so the model
loads any microcode into the control RAM, as the 8080 does. The
dispatch ROM stays: it is a ROM on the DPEA board, and the console does
not load it. The 512 D words of the ITS listing 262 and of the DEC
listings V117 and V130 are the same **[measured]** (2026-11-29, a
comparison of the D lines of the three listings). V123 has no listing
here, and its load file has no D words, so no file shows its D words.

A DEC microcode is also a test of the data path. The DEC diagnostics
were written for it, so all of SMCPU.CMD applies: the paging tests
DSKEA and DSKEC, and DSKCG test 9. These programs use parts of the data
path that the ITS microcode uses in another way, for example the page
table with the KI and KL paging of the DEC microcode.

### Load

- `Machine::with_microcode` makes a model with a given control RAM.
  `Machine::load_cram` loads a control RAM into a running model, as
  MEM2CRAM does (cmds.m80): the 8080 then starts the microcode again
  (BT.GO, SM1).
- The boot commands of `ks10_machine::boot` load the control RAM of a
  processor that has one: `BT` from the file of pointer word 2 of the
  disk, `MT` from the first file of the tape (`read_microcode_tape`).
  `LB` and `MB` keep it. `neoks10` gives these commands and
  `microcode load` ([`emulator.md`](emulator.md), "The control RAM").
  `emu/ks10-core-uop/tests/boot_microcode.rs` tests them on a disk and a
  tape that the test makes, with the ITS microcode and with V117.
- The 8080 sends the eight 12-bit segments of each RAM file entry and
  does not look at the parity bits or the pads **[its]** (cmds.m80,
  MEM2CRAM, BBLOOP). `cram::cram_from_ram_file_unchecked` does the same.
  `cram::ram_file_errors` lists the entries with a bad parity bit or pad.
- `cram::cram_from_listing` takes the U lines of a MICRO listing. The
  ITS listing `MCR 262` and the DEC listings `KS10.MCR` have the same
  format. `cram::cram_from_uld` takes the U words of a MICRO load file
  (`KS10.ULD`, lines `[aaaa]=` with 36 octal digits).

### The microcodes

| Version | File | Source |
|---|---|---|
| V117, 12 January 1979 | `KS10.RAM` and `KS10.MCR` (same tape as the diagnostics) | `ks_diag_gs.tap.bz2` (`third-party.lock`), files `diagnostics..ks10.*` |
| V123 | `KS10.RAM` and `KS10.ULD` | `bb-m917a-bk_t1020_ks_mcrd_v123.tap.bz2` (`third-party.lock`); `make diag` extracts it |
| V130, 7 January 1986 | `ks10.mcr` and `ks10.uld` | KS10FPGA, `microcode/V130/`, commit 5090e7a1 |

The tape of V123 has no listing. Its load file gives the version:
`FIELD MICROCODE VERSION`, `UCV=123` **[microcode]**.

**[measured]** 2026-11-29:

- The 2010 (decimal) U words of the V117 listing agree with `KS10.RAM` in
  all bits, with the layout and the parity of `.RAMFILE` of the ITS
  microcode. The file has no entry with a bad parity bit or pad. Thus the
  RAM file layout of the DEC microcode V117 is that of the ITS microcode.
- The RAM file of V130 in KS10FPGA lost bit 35 of each word
  ([`discrepancies.md`](discrepancies.md)). The tests take V130 from its
  listing.
- Each test checks the microcode with the load file of the same
  assembly. The U words of `KS10.ULD` agree with `KS10.RAM` for V117
  (2010 words) and for V123 (2023 words), and with the listing for V130.
  The RAM file of V123 has no entry with a bad parity bit or pad. V123
  differs from V117 in 1621 (decimal) control RAM words.
- In the three load files, the 2901 register `PC` is 1, as in the ITS
  microcode (`KS10.ULD`, `FIELD A`, `PC=1`) **[microcode]**. The model
  reads the PC of a record there.

### A DEC tape: TOPS-10 7.04

The TOPS-10 7.04 KS bootable tape BB-X138C-BB (`third-party.lock`) has
the layout that `MT` expects **[measured]** (2026-11-29, a list of the
records of the SIMH image):

| File | Records | Contents |
|---|---|---|
| 0 | 12 of 512 words | The microcode: a RAM file of 6144 (decimal) words |
| 1 | 11 of 512 words | The pre-boot; its first word is `JRST 1005` |
| 2 | 32 of 512 words | A program in the `.EXE` format |
| 3, 4 | records of 544 words | BACKUP save sets: `SYSTEM.EXE`, then `KSBOOT.EXE`, `SMFILE`, `T10KL.RAM` and `T10KL.ULD` |

`emu/ks10-core-uop/tests/tops10_tape.rs` boots it with `MT` on the
model **[measured]** (2026-11-29):

- The control RAM after `MT` is the V130 listing `T10KL.MCR` of
  KS10FPGA, in all 2048 (decimal) words: the V130 microcode with KL
  paging. `T10KL.ULD` gives the same words.
- The pre-boot prints `BOOT V4(76)` and `BOOT>`. With `/TM03`, BOOT loads
  `SYSTEM.EXE` from the save set of the tape. In BOOT, a controller
  switch selects the tape (BOOT.MAC of the TOPS-10 tools of 1988,
  `CMDSWU`); `MTA0:` names a disk structure.
- The monitor prints `KS10 07-Oct-88` and `Why reload:` after 687836
  instructions in total. `neoks10` gives the same count.
- The monitor sends each character with even parity in bit 7. A test
  compares the CTY text without bit 7, as `expect` of `neoks10` does.
- In `neoks10`, the monitor went on: the date and the time, then
  `?Stopcode NODISK`, because no disk had a TOPS-10 structure. The CPU
  status block gave `APRID = 450130,,010001`.

### Loops at once

A wait of a system is a short loop that leaves the state as it is
until the clock, the CTY or a device changes something. Design decision
2026-11-29: the model runs the passes of such a loop at once, for any
microcode (`Machine::step_idle`, `loop_passes`). Reason: the systems
wait in short loops. If a pass leaves the state as it is, the passes at
once give the state of `step` in less host time.

- At each instruction boundary, the model keeps the PC and the user
  flag in a ring of 32 entries. If the last two passes of 1 to 16
  instructions had the same PCs, it tries the loop.
- A pass A finds the memory words that the loop writes. A pass B must
  then leave all the state as it was: the 2901 registers, the RAM file,
  the page table, the cache directory, those memory words, the
  microsequencer, the latches, the APR, the PI system and the bus. It
  must write no other word, do no I/O cycle and print nothing.
- Then each later pass is the same as pass B. The model adds their
  instructions, microcycles, ticks and cache hits up to the instruction
  before the first device deadline (the 1 ms clock, the CTY, a device)
  or the limit of the caller. The record is that of the end of pass B,
  with the new counts.
- Passes A and B are normal steps. If the deadline would come in them,
  the model does a normal step and no try. After a failed try, it waits
  256 instructions, twice as long after each next failure, up to 2^20.
- Not with the CSL model, the trace, or a stop of the operator.

The result is the run of `step` alone, at each instruction count
**[measured]** 2026-11-29:

- `tests/loop_idle.rs`: a wait loop, and a loop with `PUSHJ` and
  `POPJ` that writes the same word in each pass, go at once; two loops
  that count go one by one. Each run equals the run of `step` in the
  counts, the ACs, the record and the memory.
- `tests/tops10_tape.rs`: the TOPS-10 7.04 monitor to the question
  after "Why reload:", at 100 instructions for each ms, 8 million
  instructions: 4773916 at once, 3.53 s against 7.16 s. The counts,
  the registers, the record, all memory and the CTY output agree with
  the run of `step`.
- `neoks10` with the default rate: the wait of the monitor for an
  answer to "Why reload:" (61938173 instructions) took 60.95 s without
  this function and 3.39 s with it; 58731846 instructions went at once.
- `neoks10` with the ITS microcode, on two copies of the disk of
  `make its-build`: `MB` from `dskdmp.tape`, ESC G at MTBOOT, then
  DSKDMP and ITS to `IN OPERATION`. With and without the passes at once
  (`--no-idle`), both runs did 10335969 instructions, and the CTY output
  and the two disks are the same bytes. 1258826 instructions went at
  once: 8.17 s against 8.81 s.

### Functions for the ITS microcode only

Design decision 2026-11-29: some functions work only with the ITS
microcode. Reason: they depend on the places where the ITS microcode
keeps its state, and on the ITS idle loop.

`Machine::its_microcode` is true if each word of `ucode` is in the
control RAM at its address. The other addresses do not count: the
microcode does not reach them, and a RAM file can have any words there.
The model keeps a count of the words that differ, at each CRAM write. These functions need the ITS microcode:

- The processor state of a checkpoint (`processor_state`,
  `set_processor_state`). `spec/state.toml` gives the places where the
  ITS microcode keeps the state. With another microcode, both functions
  give an error.
- The passes of the ITS idle loop at once (`step_idle`): the `AOJA` of
  the ITS null job. With another microcode, only the loops of "Loops at
  once" go at once.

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

**[measured]** 2026-11-29, instructions to the pass criterion:

| Program | V117 and V123 | V130 |
|---|---|---|
| DSKAA to DSKAG (64 passes) | 34763 to 121483 | 34763 to 121483 |
| DSKAH (8 passes) | 223427 | 223907 |
| DSKAI to DSKAM, DSKCA to DSKCE (`END PASS 64.`) | 2150537 to 2382973 | 2256509 to 2489014 |
| DSKCF (`END PASS 64.`) | 5334073 | 5583948 |
| DSKCG (`END PASS 64.`) | 24842132 | 25144333 |
| DSKBA (`END PASS 1.`) | 10350184 | 10551937 |
| DSKEA (`END PASS 1.`) | 4083055 | 4304369 |
| DSKEC (`END PASS 1.`) | 1232824 | 1340909 |

All 23 programs pass on the three microcodes. V117 and V123 give the
same count for each program. The count is the number of instructions
of the program, so it changes only if the program takes another path. Tests of the test, 2026-11-29:

- Without the page fail of a write test to a page that is not writable
  (`Machine::page_fails`, DPM6 E41), DSKEC printed an error message on
  V117. With the same change, all programs of the ITS microcode passed:
  with `INHPAG`, they do not use paging.
- With the V130 RAM file of KS10FPGA (bit 35 lost), DSKAA to DSKAH stop
  at the second instruction.

DSKDA, the processor and memory reliability test, is not in SMCPU.CMD.
`tests/diag.rs` runs it on V117 under SUBSM, to `END PASS 1.`
(`DSKDA.TXT` of the KLAD sources, 3.2 and 3.3) **[measured]**
2026-11-29:

- With all switches 0, the pass ended with one error message:
  "INTERRUPT DID NOT OCCUR DURING BLT". The test waits for a tick of
  the 1 ms clock, enables its interrupt, and expects the next tick in a
  BLT of 2001 (octal) words (`DSKDAM.MAC`, `BLTTST`). The device time of
  the model counts instructions and runs the clock at instruction
  boundaries, so no tick comes in an instruction.
- With the right half switch `INHBLT` (010000, `DSKDAT.MAC`), which skips
  that test, DSKDA printed `END PASS 1.` with no error message after
  121372078 instructions. Its random instructions, arithmetic,
  interrupt, NXM and memory tests passed.

## Field tables

`spec/gen_microcode.py` takes from the assembly of `spec/micro.py`:

- the fields of the microword (`.UCODE` mode), bit 0 at the left end of
  108 bits (`.WIDTH/108`);
- the fields of the dispatch ROM word (`.DCODE` mode);
- the layout of the RAM file (`.RAMFILE`).

A field name has the first 19 characters of the source name, as in MICRO
(`TOK3`). `.RAMFILE` is on line 467 of `ks10.47`, before the field
definitions. MICRO handles it in its second pass, when all fields are
known (MICRO, `$RAMFL`). The dispatch ROM has its own `J` (bits 12 to 23); the
microword `J` is bits 0 to 11.
