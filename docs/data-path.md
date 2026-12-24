# The KS10 data path

This document is the reference of the KS10 data path: the field
definitions of the ITS microcode and the drawings of MP00540. The
microcode-level model ([`microcode-model.md`](microcode-model.md)) and
the archived microcode core ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md)), the "core" of this
document, follow it.

It gives what each microword field does. The field values and
their names are in the field definitions of `ks10` **[microcode]**; the
generated `emu/ks10-core-uop/src/fields.rs` has their positions. The exact
logic of each mixer and condition is in the code of `ks10-core-uop`, with its
source. Bit numbers of a 36-bit word are those of DEC (bit 0 at the left).

## Drawings and revisions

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

## Cycle

One microinstruction takes one processor cycle of 2 to 5 clock ticks
(`T` field: ticks minus 2) **[manual]** (EK-OKS10-TM-002, 5.4.1, bits
70–71). The model counts cycles and ticks; it does not model the ticks
inside a cycle. The first core counts only the cycles
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 38).

- If `MULTI SHIFT` is 1, the microinstruction repeats until FE bit 0 is
  0. If FE bit 0 is already 0, the microinstruction is a no-op
  **[manual]** (5.4.1, bit 79). The CRA clock stops while `MULTI SHIFT`
  and FE SIGN are both 1 (M8616-0-CSL5 rev D, E52, E33). Thus the word
  repeats with the same address and stack. If FE SIGN is 0, the DPE/M
  clock is off (E52, E45, E54); the model and the core then hold what a
  page fail holds ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 32). If FE SIGN
  is 1, the DPE/M clock also needs FS (1) (E53), which is not traced
  ([`unknowns.md`](unknowns.md)). The model stops on some of these
  words ([`microcode-model.md`](microcode-model.md), "Stops").
- A memory function needs two microinstructions: the first sets up and
  starts it, the second waits and takes or gives the word **[manual]**
  (5.6).

## Microsequencer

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
- **Byte dispatch** (M8620-0-DPE3 rev B, E77, E47, E18, E10, E9)
  **[manual]**. If S is 7 and P is 1, 8, 15, 22 or 29, BYTE DISP 09–11
  are NOT DP 01, NOT DP 02 and NOT DP 04; else 0. The codes agree with
  the dispatch table of the microcode **[microcode]** (simple, `LDB1`).
- **Subroutine stack.** `CALL` saves the address of the current
  microinstruction; `DISP/RETURN` gives it back through `SBR RET` and pops
  it. The stack has 16 places and a 4-bit counter that wraps **[manual]**
  (M8622-0-CRA3 rev B, E32, E78, E56, E149); the technical manual gives
  15 levels ([`discrepancies.md`](discrepancies.md), "The subroutine
  stack of the CRA"). The stack moves on CALL, on RETURN (group 20
  enabled with code 1), and on a page fail (CRA2 E723).
- **Page fail.** A page fail sets all 12 address bits (CRA1). The model
  part gives the word ([`microcode-model.md`](microcode-model.md), "The
  APR, interrupts and page fails").

### NICOND

A priority encoder (CRA2 E216) gives NICOND 09–11, the number of its
first active input: 0 EA1, 1 TRAP 3, 2 TRAP 2, 3 TRAP 1, 4 EF1, 5 not
RUN, 6 EK1, 7 always. Bit 08 is MEMORY CYCLE (DPM6) **[manual]** (CRA2
E216; CRA1 E120). TRAP CYCLE is NOT NICOND 09. `SPEC/NICOND` latches it
(CRA2 E108, E159). The model and the core latch the NICOND value from
before the clock, the value of the dispatch of the word
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 32).

TRAP 1, 2 and 3 come from a decoder of the trap flags **[manual]**. It
is enabled only if CSL4 TRAP EN AND DPEB TRAP EN (M8620-0-DPE9 rev B,
E125). DPEB TRAP EN is DP 22 at `SPEC/APR EN` (M8620-0-DPEB rev B,
E173).

The model takes the inputs EA1, EF1 and EK1 as inactive. The schematics
do not trace them ([`unknowns.md`](unknowns.md)). The ITS microcode
depends on them being inactive: the assembler put other words at the
NICOND addresses for codes 0, 4 and 6. KS10FPGA has no such inputs in
its NICOND dispatch **[emulator]** (KS10FPGA 5090e7a1, `disp_ni.v`).

## Arithmetic unit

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
- The model computes F, CARRY OUT and CARRY 02 for the whole word
  (`alu.rs`, `Alu::function`), not slice by slice
  ([`microcode-model.md`](microcode-model.md), decision 3). An
  arithmetic function is a sum in two halves, with the carry between
  them. A logic function takes G and P of each slice from the terms
  above.
- The carry chain of a logic function is one addition (`carry_chain` in
  `alu.rs`; [`microcode-model.md`](microcode-model.md), decision 7). The sum of G + P and G gives the carry G +
  P·(carry in) at each bit. The 3 bits between two slices pass the
  carry, and INHCRY18 clears them above the slice of bits 18–21. A unit
  test compares it with the chain slice by slice.
- The 2901 shift pins: RAM0 and Q0 are outputs in RAMQD and RAMD, RAM3
  and Q3 in RAMQU, RAM3 in RAMU, and all four are inputs in the other
  destinations **[manual]** (Am2901A, Figure 4). Thus the line QR 37 is
  driven in a right shift of F (field `DEST` 6 and 7), and FL 02 in a
  left shift of F (4 and 5).
- Overflow comes from DP SIGN (the 40-bit sign) against DP bit 0. Carry 1
  is overflow XOR carry 0 **[manual]** (5.5.5).
- `DEST` selects the 2901 output Y: the A register for `DEST/A`,
  otherwise the function result F **[microcode]** (ks10, `DEST` values).

## Shifts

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

### DIVIDE and MULTI PREC

The register E603 (DPE5) stores, at the end of every cycle, the function
bit 01, CARRY 02, CARRY OUT, F 02 (the bit shifted out to the left) and
Q 37. The next cycle uses them **[manual]** (M8620-0-DPE5 rev A1, E603,
E503, E602):

- function bit 01 = `AD` bit 01 OR (`MULTI PREC` AND flag function 01) OR
  (`DIVIDE` AND flag CARRY OUT);
- carry in = `CRY38` OR (`MULTI PREC` AND flag CARRY 02) OR (`DIVIDE` AND
  flag CARRY OUT);
- DIVIDE SHIFT = `DIVIDE` AND flag CARRY OUT;
- MULTI SHIFT = `MULTI PREC` AND flag F 02.

The 2901 drives FL 02 only in a shift. MULTI SHIFT reaches only F 37 of
a left shift of F with the shift style 0. In another word with `MULTI
PREC`, such as `[AR]_-[AR]-.25, MULTI PREC/1` of DFSB (flt), the value of
FL 02 has no effect, and the model does not need it. The model and the
core give a line that the word does not drive a value: FL 02 is F 02 in
a word that shifts left, and QR 37 is Q 37 in the other words
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 30).

The flag Q 37 is the input of the MUL dispatch (CRA1 E121).

## DBus and DBM

The DBus mixer (`DBUS`) selects the PC flags with the PI level and the
right 10 VMA bits (0), DP (1), the RAM file (2), or DBM (3). If `DBUS`
selects DBM with MB, and the reference is an AC or a cache hit, the RAM
file is selected instead **[manual]** (5.5.2) **[microcode]** (ks10,
`DBUS`). The model and the core have no cache, so only an AC reference
does this ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 29).

The DBM mixer (`DBM`) selects: APR flags and the page fail dispatch (0),
five copies of SCAD bits 1–7 (1), the exponent and the 1 ms counter (2),
DP (3), DP with halves swapped (4), VMA with its flags (5), MB (6), or the
number field in both halves (7) **[manual]** (5.5.2) **[microcode]**
(ks10, `DBM`). With `DBM/DP`, the `BYTE` field (`BYTE1` to `BYTE5`)
inserts SCAD bits 1–7 into byte 1 to 5 of DP (the table in ks10,
"MICROCODE FIELDS -- SPEC").

The inputs in detail **[manual]** (MP00540):

- **DBus input 0** (M8620-0-DPE3 and DPE4 rev B): the program flags in
  bits 00–06 and 09–12, PI NEW in 19–21, 1 in 22–25 (+3V), VMA 26–35
  (DPE5 E156, E176, which load with VMA), and 0 in the other bits.
- **DBM input 0**: bits 00–16 as input 1, bit 17 SCAD 00, the page fail
  dispatch in 18–21, TRAP EN, PAGE EN, the APR flags in 24–31, APR INT
  REQ in 32. The inputs of bits 33–35 have no connection
  ([`unknowns.md`](unknowns.md)).
- **DBM input 1** (`BYTES`, M8621-0-DPM1 and DPM2 rev B): SCAD 01–07 in
  turn, from bit 00; bit 35 is DP 35 (DPM2 E188: input 1 is on the line
  of input 3). So a 7-bit byte in byte 5 keeps bit 35 of the word.
- **DBM input 2** (`EXP`): bit 00 is 0, bits 01–08 are SCAD 02–09, bits
  09–17 are DP 09–17, bits 18–23 are 0, bits 24–33 are DPMC MSEC COUNT
  24–33, and bits 34–35 are 0 (DPM2 E165, E188). The MSEC counter (DPMC
  E181, E189, E180) counts 4.1 MHz in 12 bits and wraps about each
  millisecond, as the 2^12 units of `TOCK`. Its two low bits do not reach
  DBM, so RDTIME reads them as 0. The model and the core count it as
  the MSEC counter of the time base, and its carry is the 1 ms tick
  ([`time.md`](time.md); [`microcode-model.md`](microcode-model.md),
  "Device time"). In the core, DBM reads a copy of bits 24–33 that
  loads at the end of each microcycle ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
  decision 36).
- **DBM input 5** (VMA; M8621-0-DPM1 and DPM2 rev B). The left half has
  00 VMA USER, 02 FETCH, 03 MEM READ, 04 MEM WR-TEST, 05 MEM WRITE, 07
  CACHE INH, 08 PHYSICAL, 09 PREVIOUS, 10 VMA I/O, 11 WRU, 12 VECTOR, 13
  I/O BYTE, and 14–17 VMA 14–17. Bits 01 and 06 are 0. The right half is
  VMA 18–35. Input 6 is MB.
- **Byte insertion.** DPM1 E94 decodes `SPEC` 1 to 5 while DBM SEL 4 is 0
  and DBM SEL 1 is 1, and clears SEL 2 of that byte (E72, E86). With
  `DBM/DP`, byte n (bits 00–06, 07–13, 14–20, 21–27, 28–35) then takes
  input 1.
- **Byte loop.** If DP depends on D, DP and the DBus form a loop with
  byte insertion: only the inserted byte is defined (`[]_FE`: simple,
  JFFO; extend, `EDNOP1`). In both uses the next word masks the other
  bits. The model and the core take Y with D = 0 for DP before the clock
  in each word, so these bits are 0 in `[]_FE` ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
  decision 30).

## RAM file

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

`RAMADR/#` takes the address through DBM. Of the 173 words that use the
RAM file with `RAMADR/#`, all have `DBM/#` **[measured]** 2026-11-27 (a
scan of the ITS listing 262). The model and the core take the number
field bits 08–17 for each value of DBM ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
decision 31). For `RAMADR` 1, they take AC + ACN, the function `ACALU`
62 of each such word of the supported microcodes (decision 40).

## 10-bit logic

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

## Program flags

`SPEC/FLAGS` with the number field sets and clears the flags (`SETOV`,
`SETFOV`, `SETNDV`, `CLRFPD`, `SETFPD`, `HOLD USER`, `TRAP2`, `TRAP1`,
`LD PCU`, `JFCLFLG`, `LD FLAGS`, `ADFLGS`). `SPEC/ASHOV` and
`SPEC/EXPTST` test ASH and exponent overflow **[manual]** (5.5.5)
**[microcode]** (ks10, "# REDEFINED WHEN USED AS PC FLAG CONTROL").

The flags read the left half of the DBM mixer, not the microword.
`CHANGE FLAGS` is `SPEC/FLAGS` only, and `DBM` defaults to `#`, so DBM
bit n is bit n of the number field **[microcode]** (ks10, `DBM` "D,7" and
the macro `CHANGE FLAGS`). The model and the core take the number field
for each value of DBM ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 31). With
LOAD = DBM 15, CARRY = DBM 17, JFCL EN = DBM 14, each with `SPEC/FLAGS`, the registers load at the clock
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
- In executive mode, a load of the flags takes PCU from DP 06 (DPE9
  E46). GOEXEC loads the new flags word with `LOAD FLAGS` and `LOAD
  PCU`, so it takes PCU from bit 6 of that word **[microcode]** (simple,
  `GOEXEC`). KS10FPGA `pcflags.v` agrees **[emulator]** (5090e7a1).
- TRAP 1 has no "keep" input: a flag change without a set clears it.
  KS10FPGA `pcflags.v` agrees **[emulator]** (5090e7a1).

## Memory functions

`MEM` 1 starts or completes a memory or I/O function. The number field
gives its type (`READ CYCLE`, `WRITE TEST`, `WRITE CYCLE`, `FETCH`,
`PHYSICAL`, `FORCE USER`, `FORCE EXEC`, `PXCT`), and whether to load VMA
(`LDVMA`) and to start or wait (`WAIT`). `AREAD` and `BWRITE` take the
type from the dispatch ROM. `DP FUNC` takes it from DP bits 0–13 instead
of the number field **[manual]** (5.6, 5.6.1) **[microcode]** (ks10,
"# REDEFINED WHEN USED AS MEMORY CYCLE CONTROL").

`IW` (SETZM and others) is `I/1,TEST/1` in the dispatch ROM. So AREAD
starts a write test of E, and a page fail on E is a page fail of a
write **[microcode]** (ks10, `IW`).

## Memory functions in the schematics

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
  DBus take the RAM file in place of DBM MEM (E14). The model and the
  core have no cache: CACHE HIT is 0 ("The cache").

The microcode uses two microinstructions for each cycle: `START READ`
or `START WRITE` set up the cycle, and `MEM WAIT` (`MEM/1, WAIT/1`)
completes it. A read gives the word through `DBM/MEM`. A write puts the
word on DP in the `MEM WAIT` word (`MEM_[]` is `AD/B, DBUS/DP,
RAMADR/VMA`) **[microcode]** (ks10, the macros after `MEM CYCLE`). In
the data phase the bus mixers of DPM8 and DPM9 take DP 00–35 **[manual]**
(M8621-0-DPM8 and DPM9 rev B, MIX inputs).

### Paging

A virtual reference goes through the page table of DPM6 only if DPM8
PAGE EN is 1: PAGED REF is BUS REQUEST AND PAGE EN AND NOT VMA PHYSICAL
(M8621-0-DPM9 rev B, E38, E119) **[manual]**. In such a cycle, the bus
address is the physical page 16–26 of the entry of VMA 18–26, and VMA
27–35 in the page (DPM8, DPM9 E153 to E179). An AC reference (VMA AC
REF) does not use the page table.

PAGE EN is DP 23 at `SPEC/APR EN` (M8621-0-DPMB rev B, E123), and TRAP
EN is DP 22 there. A cache hit also needs PAGE EN (M8621-0-DPM7 rev B,
E114; "The cache"). The power-up sequence gives `SPEC/APR EN` with DP 0 (`[FLG]_0,
SET APR ENABLES`), so after power-up there is no paging, no cache and no
trap **[manual]** **[microcode]** (simple, "POWER UP SEQUENCE"). The
address then is VMA: bits 18–35, and bits 14–17 only with VMA EXTENDED
(DPM8 E111, E119, E127; DPM9 E153).

With PAGE EN 1, a page fail jumps to 3777 (`PAGE-FAIL`), and the ITS
microcode fills the entry from the page tables in memory that
`WORK[DBR1]` to `WORK[DBR4]` point to **[microcode]** (itspag,
`PAGE-FAIL`, `PFMAP`, `GOTDBR`). The page table of the model is in
[`microcode-model.md`](microcode-model.md), "The page table".

The model and the core keep the two halves of the table, and take the
simplest definition for the rest ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision
33): an entry has VALID, WRITEABLE, USER and the page (14 bits), with
no CACHEABLE bit and no parity, and each entry is invalid at power on.
A memory cycle to a word at the size of main memory or above sets NXM
ERR and page-fails in the same word. The core takes the size from
`MEM_WORDS` ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Memory").

### The cache

The KS10 has a cache of 512 words in the RAM file at 1000 to 1777, with
a directory on DPM7 **[manual]** (M8621-0-DPM7 rev B, M8621-0-DPMA rev
B). The model and the first core do not have it
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 29). The readings stay here as a
reference of the data path.

- **Cache directory** (DPM7). It has 512 entries, by VMA 27–35, in two
  halves by VMA 27, or both halves with VMA SWEEP. An entry takes VALID
  from NOT VMA PHYSICAL, USER from VMA USER, and the page from VMA
  18–26.
- **Cache write** (DPMA E22, E110, E134). The directory writes at the
  end of a memory cycle that is not an AC reference and that main memory
  does not stop, and at each word while VMA SWEEP is set.
- **Cache hit** (DPM7 E114, E41, E163, E177, E185). A read without CACHE
  INH of a valid, cacheable page that does not page-fail hits if CSL3
  CACHE EN is 1 and the tag holds VALID, VMA USER and VMA 18–26, with
  equal parity (E155, E163 A4). A hit stops main memory and sets FORCE
  RAMFILE (DPM5 E14): the DBus takes the word from the RAM file at
  1000 + VMA 27–35. VMA JUST LOADED (DPMC E10) is also in CACHE HIT
  (DPM7 E41).
- **Writes of the devices and of the 8080** are not memory cycles of the
  processor. They change main memory only, so the cache directory and
  the cached words do not see them. A read that hits then gives the old
  word until a sweep. A hit also gives no memory error, because main
  memory does not take part. ITS clears the cache with `CLRCSH` before
  and after each disk read, and before each tape read **[its]**
  (disk.1228, `QDE1`, `QINTA1`; nmtape.30, `MGRD1`). The microcode
  sweeps the cache at `WRUBR`, `WREBR` and `LDBR1` to `LDBR4`, and at
  the instruction `CLRCSH` **[microcode]** (inout, `SWEEP`, `CLRCSH`).

### The cycle in the registers

The cycle type (DPM5 E33), MEMORY CYCLE (DPM6 E16 R0), VMA and the VMA
flags load at the clock. The word that completes a cycle sees what the
starting word loaded **[manual]**:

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
  (2) in both halves (M8620-0-DPE3 rev B, E70). The model and the core
  have only the term AC REF.
- RAMFILE WRITE is MEMORY CYCLE AND MEM WAIT AND (AC REF AND NOT MEM READ,
  or NOT AC REF AND NOT STOP MAIN MEMORY) (M8621-0-DPMA rev B, E22, E54).
  The second term writes the cache data: the RAM file gets the DBus at
  each memory cycle. The address comes from `RAMADR` of the word. The
  model and the core have only the first term (decision 29 of
  [`pl-core.md`](../archive/ucode-core/docs/pl-core.md)).
- INT OR ERR is (MEMORY CYCLE AND NOT VMA PHYSICAL AND NOT MEM WRITE AND
  (INT OR 1MS)) OR NXM ERR OR BAD DATA EN (DPM6 E15, E9). E16 latches INT
  (DPEB INTERRUPT REQ) and 1MS (DPMC 1 MSEC) at MEM WAIT. INT OR ERR
  makes a page fail: the microcode takes interrupts and the 1 ms tick
  through `PAGE-FAIL`.
- DPM5 E21 gives PAGE FAIL DELAY in the word that completes the cycle:
  MEMORY DELAY AND PAGE FAIL EN AND NOT VMA JUST LOADED (M8621-0-DPM5
  rev B). The model and the core take VMA JUST LOADED as 0 there, so it
  does not delay a page fail ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 33;
  [`unknowns.md`](unknowns.md)).

### I/O LATCH

From M8622-0-CRA2 rev B, EK-0KS10-TM-001 and M8620-0-DPEB rev B
**[manual]**:

- I/O BUSY and I/O DATA CYCLE of the bus set I/O LATCH (E148, E183,
  E184), and `CLR IO LATCH` clears it.
- The skip input NOT I/O LATCH of group 10 comes from E98, which loads
  at SYNC (E31). So `SKIP/-IO BUSY` reads the latch from the end of the
  previous microcycle.
- `CLR IO BUSY` sends CLR BUSY on the bus, and the controller ends I/O
  BUSY (EK-0KS10-TM-001, Figure 5-28).
- A WRU cycle sends PI CURRENT, the highest level in progress, on bus
  data 15–17 (M8620-0-DPEB rev B, E134, E96).

The microcode waits for the latch in IOWAIT. If the latch stays 0, IOW5
gives the page fail with `%PFNXI` **[microcode]** (`inout`, IOWAIT,
IOW5). The model and the core have no bus time
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 34):

- An answered cycle sets I/O LATCH at the clock of the word that sends
  its command or its data. An answer sets it if the KS10 answers with
  I/O DATA CYCLE, and a write sets it if a controller takes the word. A
  WRU cycle does not set it. A cycle with no answer leaves it at 0.
- At each clock, E98 takes the latch, then `CLR IO LATCH` clears it. A
  page fail word loads E98 and does not clear the latch
  (`Machine::page_fail`, `ks10_bus.sv`).
- There is no I/O BUSY time and no data cycle, and `CLR IO BUSY` has no
  effect.

### PXCT

From M8621-0-DPMA rev B **[manual]**. `SPEC/PXCT EN` (group 10,
code 6) loads E71: PXCT ON gets NOT `SPEC/PXCT OFF` (group 20, code 6),
and B09–B12 get DP 09–12. `SPEC/PXCT OFF` is code 36: both groups. PREVIOUS
EN is the input of E63 that the `PXCT` field selects: 0 is 0, 1 is B09,
2 and 3 are B10, 4 and 5 are B11, 6 and 7 are B12. E63 is enabled if
PXCT ON AND (`PXCT` bit 11 OR B09) (E62). XR PREV loads from PREVIOUS EN
at `SPEC/LOADXR` (DPEA E311).

### Console

From M8616-0-CSL4 rev C **[manual]**. The 8080 sets CONTINUE
(bit 0), EXECUTE (bit 1) and RUN (bit 2) with a write to register 212
(E171, E149, E135). `SPEC/#` (group 10, code 0) with the number field
clears them: bit 12 CONTINUE, bit 13 EXECUTE, bit 14 RUN. Bit 15 sets
HALT LOOP and bit 16 clears it (E161). The skip inputs of group 10 are
EXECUTE (4), NOT I/O LATCH (5), NOT CONTINUE (6) and NOT 1 MSEC (7),
through the latch CRA2 E98 (M8622-0-CRA2 rev B).

### Interrupt request

From M8620-0-DPEB rev B **[manual]**:

- **Load.** `SPEC/LDPI` loads the complement of DP: program requests
  from DP 11–17, levels in progress from DP 21–27, PI ON from DP 28, and
  active levels from DP 29–35 (E126, E140, E175).
- **Two latches.** E167 loads the BUS PI REQ lines and INTERRUPT EN at
  each clock. A level requests with a program request, or with a latched
  bus request if the level is active (E168, E154, E161). Two priority
  encoders and a comparator give INTERRUPT EN if PI ON and the highest
  request is above the highest level in progress (E147, E134, E148).
  E167 R7 is INTERRUPT REQ. A bus request thus reaches INTERRUPT REQ two
  clocks after the line.
- KS10FPGA has one latch: it takes the bus requests into the priority
  logic without a register **[emulator]** (KS10FPGA 5090e7a1, `pi.v`,
  `piREQEST`). The model follows the drawing.
- **PI NEW** (E147) is the highest level that requests, else 7. The
  drawing names the inputs of the 74148 from D0 (the highest priority)
  to D7. DBus input 0 gives it in bits 19–21, for the dispatch of the
  microcode (inout, `PI`).
- **APR request.** An APR request (DPMB APR INT REQ) drives a bus
  request at the level of DP 33–35 (E173, E166).

### 1 ms timer

From M8621-0-DPMC rev D **[manual]**. At each 1 ms step of the counter,
E1 takes CSL4 1 MSEC EN. `SPEC/CLRCLK` clears E1 after the clock,
through E3 R2. E3 R3 copies E1 at each clock and gives DPMC 1 MSEC.

The model and the core take the carry out of the 12 bits of the MSEC
counter as the 1 ms step. E1 takes 1 MSEC EN at the end of the
microcycle of the carry, after the copy E3 ← E1 and after `CLR 1 MSEC`
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 36). The timer clocks E1, not the
DPE/M clock, so the step also sets E1 in a page fail and in a `MULTI
SHIFT` word with FE SIGN 0, in which E3 holds (decision 32).
