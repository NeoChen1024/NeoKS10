# Discrepancies

Cases in which two sources disagree (AGENTS.md, "Sources of truth"). Each
case gives both statements and the source that the project uses.

- `spec/impldef.toml` names a section by its heading text, and
  `spec/gen_impldef.py` checks that the heading exists.
- If a section links a case of [`impldef.md`](impldef.md), that case
  gives the choice of each core and the cases that each comparison masks.

| Area | Section | Sources in conflict | Source used | Case |
|---|---|---|---|---|
| Instructions | APRID of the ITS microcode | microcode; SIMH | microcode | `aprid` |
| Instructions | Program interrupt requests on levels that are off | PRM; microcode | microcode | `pi-request-off-level` |
| Instructions | Bits 0 and 2 of the RDUBR word | KSDEFS; microcode | microcode | `rdubr-bits-0-2` |
| Instructions | The AC of MOVSRJ at the end | PRM; microcode | microcode | `movsrj-ac` |
| Instructions | FAD with a large exponent difference | PRM; microcode; SIMH | microcode | `fad-large-exponent-difference` |
| Instructions | ASH and ASHC: a left shift of many places | microcode; SIMH | microcode | `ash-left-many` |
| Instructions | Shift count -256 | microcode; SIMH | microcode | `shift-count-minus-256` |
| Instructions | CIRC | microcode; SIMH | microcode | `circ` |
| Instructions | FDV: the quotient | DSKCB; microcode; SIMH | DSKCB for P7700, microcode for the rest | `fdv-quotient` |
| Instructions | FAD, FSB, FMP: a negative result without rounding | microcode; PRM | PRM | `float-negative-unrounded` |
| Instructions | IMUL: a negative product that does not fit | microcode; SIMH | microcode | `imul-negative-overflow` |
| Instructions | IDIV of -2^35 by 1 or -1 | microcode and PRM; SIMH | microcode and PRM | `idiv-min-by-unit` |
| Instructions | DIV of -2^70 by 0 | microcode; SIMH | microcode | `div-min-by-zero` |
| Instructions | HLLE in KLH10 | microcode; KLH10 | microcode | `hlle-klh10` |
| Instructions | DIV in KLH10: a high word equal to the divisor | microcode and PRM; KLH10 | microcode and PRM | `div-high-equals-divisor` |
| Instructions | Trap 1 and Trap 2: each flag word loads them | microcode and DPE9; PRM; SIMH, KLH10, KS10FPGA | microcode and data path | `trap-flags-clear`, `ash-trap-last-step`, `dmul-trap-old-overflow` |
| Instructions | DMOVN: the carry flags of the complement | microcode and the 2901; KS10FPGA, SIMH, KLH10 | microcode and data path | `dmovn-carry` |
| Instructions | DMUL: the carry flags of QMULT | microcode and DPE9; SIMH, KLH10 | microcode | `dmul-carry` |
| Instructions | XPCW: the address of the new flags | PRM; microcode | microcode | — |
| Data path | SCAD: seven or eight functions | technical manual; microcode | microcode | — |
| Data path | Dispatch: the address bits of each group | microcode text; CRA1 | CRA1 | — |
| Data path | The subroutine stack of the CRA: 15 or 16 places | technical manual; CRA3 | CRA3 | — |
| Data path | The word in AC block 7 after bad data | microcode comment; microcode words and DPM1, DPM2 | microcode on the data path | — |
| Data path | DSKDA: the NXM test below 256 Ki words | DSKDA; microcode V117 and ITS, PRM, EK-OKS10-TM-002, DPMB, DPEB | open | — |
| Memory | Memory status register: the write of POWER FAIL | KSDEFS and reference card; technical manual and MMC5 | KSDEFS | `memstat-power-fail-write` |
| Memory | The correction code of data bit 29 | Table 5-5; Figure 5-29 | Figure 5-29 | — |
| Devices | TM03: a space that stops at a tape mark | KLH10; SIMH and the 8080 source | 8080 source | `tm03-space-tape-mark` |
| Devices | TM03: a read of a tape mark | KLH10; SIMH | KLH10 | `tm03-read-tape-mark` |
| Console board | Register 210 bit 7 (MEM) and the NXM check | Table 5-9; KNS10.PNT and CSL3 | CSL3 and KNS10.PNT | — |
| Console board | The clear of NEXM | KNS10.PNT; CSL3 | CSL3 | — |
| Console board | The bits of register 210 for a memory write | Table 5-10; KNS10.PNT and `cmds.m80` | 8080 program | — |
| External files | The RAM file of the DEC microcode V130 in KS10FPGA | V130 listing; V130 RAM file | listing | — |

## APRID of the ITS microcode

- **[microcode]** `src/kshack/inout.50`, label `APRID`, with the values of
  `its.15` (`UCV=262.`, `HWOPT=0`, `HWSER=1729.`) and `ks10.47` (`OPT=020`,
  field "MICROCODE OPTIONS"): left half 020406 (options 020, version 262
  decimal = 406 octal), right half 003301 (hardware options 0, serial number
  1729 decimal = 3301 octal).
- **[emulator]** sims `pdp10-ks` (commit 9556eca0, `set cpu its`): the title
  of the diagnostic `DSKCA` gave `CPU#=4097, MCV=416, MCO=570` on 2026-11-26
  (docs/verification.md, section "Diagnostics").

The project uses the microcode: `APRID` gives 020406,,003301 (case
[`aprid`](impldef.md#aprid)).

## Program interrupt requests on levels that are off

- **[manual]** PRM 1982, 4.1, WRPI bit 24: request interrupts on the
  selected levels "and force the processor to recognize them even on
  levels that are off". Bit 26: turned-off levels do not recognize
  requests "unless made by a WRPI with a 1 in bit 24".
- **[microcode]** `src/kshack/inout.50`, LOADPI: the program requests go
  to the PI hardware only on levels that are on ("ONLY REQUEST CHANS THAT
  ARE ON").

The project uses the microcode: a program request counts on an active
level only (case [`pi-request-off-level`](impldef.md#pi-request-off-level)).

## Bits 0 and 2 of the RDUBR word

- **[its]** `src/system/ksdefs.194`, RDUBR: "RDUBR always returns a word
  with 4.9 and 4.7 set".
- **[microcode]** `src/kshack/inout.50`, WRUBR and RDUBR of the ITS
  version: WRUBR puts bit 0 into UBR with the AC blocks and bit 2 with the
  base address. RDUBR returns UBR AND 507703,,777777. So the bits are 0
  until a WRUBR sets them. ITS always sets both bits, so both sources
  agree for ITS.

The project uses the microcode (case [`rdubr-bits-0-2`](impldef.md#rdubr-bits-0-2)).

## The AC of MOVSRJ at the end

- **[manual]** PRM 1982, 2.12, MOVSRJ: "AC bits 9-35 contain the number of
  source bytes skipped over (if any)".
- **[microcode]** `src/kshack/extend.4`, MVSKP and MOVST3: after the
  extra source bytes are skipped, AC+3 is 0, and the end stores AC+3 (0)
  with the flags into AC.

The project uses the microcode: AC bits 9-35 are 0 at the end (case
[`movsrj-ac`](impldef.md#movsrj-ac)).

## FAD with a large exponent difference

- **[manual]** PRM 1982, 2.3, footnote to FAD: if the difference of the
  exponents is more than 72 (64 in the KI10), the hardware uses 0 for the
  smaller operand; from 54 to 72, a negative operand becomes all ones.
- **[microcode]** `src/kshack/flt.5`, FAD to FAS4: the smaller operand is
  shifted right in BR!Q (ASHC) by the full difference, with no limit. A
  negative operand always becomes all ones.
- **[emulator]** sims `pdp10-ks` 9556eca0 (`kx10_cpu.c`, FAD, for KL and
  KS): 0 for a difference of 65 or more.

The project uses the microcode (case
[`fad-large-exponent-difference`](impldef.md#fad-large-exponent-difference)).

## ASH and ASHC: a left shift of many places

- **[microcode]** `src/kshack/simple.42`, ASHL and ASHC: the shift goes
  one place for each step of SC, for the full count (up to 255 places).
  Overflow is set if a bit that leaves bit 1 differs from the sign.
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, ASH (240): the result is
  `AR << SC` in a 64-bit integer. For ASH, if 36 + SC > 64, the overflow
  test loses bits; if SC ≥ 64, the C shift is undefined. ASHC (244) does
  the same with 35 + SC > 64. **[measured]** 2026-11-27, `oracle.rs`:
  ASH 13,160614 (140 places) of 717711,,575334 gives 515753,,340000 in
  SIMH. That word is the shift by 140 mod 64 = 12 places.

The project uses the microcode (case [`ash-left-many`](impldef.md#ash-left-many)).

## Shift count -256

- **[microcode]** `src/kshack/ks10.47`, SCADB SHIFT: the count is bits 18
  and 28 to 35 of E. So E with bit 18 set and bits 28 to 35 clear is -256
  places.
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, ASH, LSH, ASHC and LSHC:
  `SC = ((0377 ^ AB) + 1) & 0377` is 0 for this E, so nothing shifts. ROT
  and ROTC use 0400 for this case.

The project uses the microcode (case
[`shift-count-minus-256`](impldef.md#shift-count-minus-256)).

## CIRC

- **[microcode]** `src/kshack/its.15` sets `CIRC=1`, and
  `src/kshack/simple.42`, CIRC, assembles the instruction (opcode 247).
- **[emulator]** sims 9556eca0, `kx10_cpu.c`: the CIRC code of case 0247
  is in a part of the file that the KS10 build does not compile. In
  `pdp10-ks`, opcode 247 changes nothing. **[measured]** 2026-11-27: CIRC
  3,3 with AC 3 = 1 left AC 3 and AC 4 unchanged.
- **[emulator]** KLH10 6d733f2a has CIRC (`KLH10_I_CIRC` in the
  configuration of the ITS tree). **[measured]** 2026-11-27: 318 CIRC
  cases of the differential run agree with KLH10.

The project uses the microcode (case [`circ`](impldef.md#circ)).

## FDV: the quotient

- **[manual]** DSKCB (DECSYSTEM 2020 advanced instruction diagnostic 2),
  `DSKCB.SEQ` page 32, test P7700: FDV of 377400,,777777 by
  577400,,777777 must give 777375,,773771. The divisor is not normalized
  (its magnitude is 200377,,000001; bit 9 is 0).
- **[measured]** 2026-11-27: sims 9556eca0 `pdp10-ks` gives
  777375,,773772 for this test and prints "C(AC) FAILED" at 032610. It
  passes the other FDV tests of DSKCB. `emu/ks10-core-soft` passes DSKCB (`make
  diag`).
- **[measured]** 2026-11-27, `oracle.rs` without `skip`: with normalized
  operands, 744 of 2075 FDV cases (all forms) differ in bit 35 of the
  quotient. No DEC vector with normalized operands separates the two
  emulators.
- **[measured]** 2026-11-28, `emu/ks10-core-uop/tests/instructions.rs`,
  `fdv_quotients_of_the_microcode`: the microcode-level model runs
  `flt.5` (FDV to SNORM). In four of these cases (FDV, FDVR twice, FDVRI;
  seeds 79, 653, 674 and 1192) it gives the quotient of
  `emu/ks10-core-soft` and KLH10, not the one of SIMH.
- **[measured]** 2026-11-27: KLH10 6d733f2a agrees with `emu/ks10-core-soft` in
  all 2123 FDV cases of 100000 (both emulators are rank 4; this does not
  decide the case).
- **[microcode]** `src/kshack/flt.5`, DCODE of FDVB and FDVRB (FL-BOTH):
  the quotient goes to AC and to E. **[measured]** 2026-11-27: FDVRB with
  a dividend of 0 stores 0 in the AC, but SIMH leaves E unchanged.

The project uses the diagnostic for P7700, and the microcode for the
quotient of normalized operands and for the store (case
[`fdv-quotient`](impldef.md#fdv-quotient)).

## FAD, FSB, FMP: a negative result without rounding

A negative result is the ones complement of the positive word if bits were
dropped, and the twos complement if the result is exact. The two sources
differ in the test for the dropped bits:

- **[microcode]** `src/kshack/flt.5`, SNORM to SNNOT: the test is `READ Q,
  SKIP AD.EQ.0`. It looks at the 40 bits of Q, not at the dropped bits:
  - `[AR]_[AR]*.5` shifts the sum of FAD to the right without Q. Bit 37 of AR
    is lost, and the test does not see it. If it was the only dropped bit,
    the result is the twos complement.
  - `[AR]_[AR]*2 LONG` shifts the product of FMP to the left. The bits that
    leave Q 02 stay in the 4 bits to its left for up to 4 steps. The test sees
    them, so an exact product can give the ones complement.
- `ks10-core-soft` uses the ones complement if and only if bits were dropped.

The results differ by 1 in bit 35. **[measured]** 2026-12-25, against
`ks10-core-uop`: 18 of 24000 random FAD and FSB with normalized operands, and
none of FADR, FSBR, FMPR, FDV, FDVR and the double precision (12000 of each).
Of the 258624 different operations of MacLisp and the numeric programs of
`make perf`, 8 differ. All 8 are FMP with an exact product, for example
577265,,215455 by 165400,,000000.

The project uses the exact test (design decision 2026-12-25, case
[`float-negative-unrounded`](impldef.md#float-negative-unrounded)), although
the microcode has the higher rank. The quirk is an accident of the registers:
it changes only the last bit of a truncated result, and a copy of it needs the
old contents of Q in each core.

## IMUL: a negative product that does not fit

- **[microcode]** `src/kshack/simple.42`, IMUL to IMUL3: if the high word
  of the product is neither 0 nor all sign bits, Overflow is set.
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, IMUL (220): Overflow is set
  if the high part of the magnitude is more than 1 for a negative
  product. So a negative product of magnitude 2^35 + 1 to 2^36 - 1 does
  not set Overflow. **[measured]** 2026-11-27: IMULB 5,2 of 17 by
  750330,,434634 (product -47466848220) sets no flag in SIMH.

The project uses the microcode (case
[`imul-negative-overflow`](impldef.md#imul-negative-overflow)).

## IDIV of -2^35 by 1 or -1

- **[microcode]** `src/kshack/simple.42`, IDIV and DIV1: the only test
  before DIVSUB is the test for a divisor of 0.
- **[manual]** PRM 1982, page 2-14: on the KS10, -2^35 divided by -1
  gives -2^35 without an error.
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, IDIV (230): a dividend of
  -2^35 and a divisor of magnitude 1 set No Divide.

The project uses the microcode and the PRM (case
[`idiv-min-by-unit`](impldef.md#idiv-min-by-unit)).

## DIV of -2^70 by 0

- **[microcode]** `src/kshack/simple.42`, DIV1: a divisor of 0 sets No
  Divide ("DIVIDE BY ZERO"), and nothing is stored.
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, DIV (234): the magnitude of
  -2^70 (AC 400000,,0, bits 1 to 35 of AC + 1 clear) is again 400000,,0,
  so the test for no divide passes for a divisor of 0. For a divisor that
  is not 0, the test gives No Divide. **[measured]** 2026-11-27: DIVB
  14,2044 with AC 14 = 400000,,0, AC 15 = 0 and a divisor of 0 sets no
  flag and stores 400000,,1.

The project uses the microcode (case [`div-min-by-zero`](impldef.md#div-min-by-zero)).

## HLLE in KLH10

- **[microcode]** `src/kshack/simple.42`, HLLE: `READ [AR], SKIP DP0`,
  then `RIGHT_0` or `RIGHT_-1`. The left half does not change.
- **[emulator]** KLH10 6d733f2a, `inhalf.c` (HLLE) and `kn10ops.h`
  (`op10m_trz`): for a positive source, `XWDVAL(w) &= ~(H10ONES)`.
  **[measured]** 2026-11-27: HLLES 11,777773 of 040267,,515675 gives
  000267,,000000; HLLE of 100000,,123456 gives 0, and of 300000,,123456
  gives 0. So bits 1 to 3 are cleared. **[estimate]** The cause: the mask
  `H10ONES` has the type `uint19`, so its complement has 32 bits and
  clears bits 32 to 35 of the 64-bit integer word.

The project uses the microcode (case [`hlle-klh10`](impldef.md#hlle-klh10)).

## DIV in KLH10: a high word equal to the divisor

- **[microcode]** `src/kshack/simple.42`, DIVB, DIVC and NODIV: the
  magnitude of the high word minus the magnitude of the divisor; if the
  result is not negative, No Divide. So equal magnitudes give No Divide.
- **[manual]** PRM 1982, page 2-14, DIV: if the high word of the
  magnitude of the dividend is greater than or equal to the magnitude of
  the divisor, No Divide.
- **[emulator]** KLH10 6d733f2a, `kn10ops.c`, `ddivstep`: for equal
  magnitudes and a negative quotient, the result is 400000,,0 without an
  error, as the comment says a KL10 does. **[measured]** 2026-11-27: DIV
  7,2036 with AC 7,10 = 777777,,777750 0 and a divisor of 30 gives
  400000,,0 and no flag. DIVM 3,2041 with AC 3,4 = 1 400000,,0 (2^35)
  and a divisor of -1 stores 400000,,0 and sets no flag.

The project uses the microcode and the PRM (case
[`div-high-equals-divisor`](impldef.md#div-high-equals-divisor)).

## Trap 1 and Trap 2: each flag word loads them

The bullets follow the order of the sources: the microcode and the data
path, the model that runs the microcode, the DEC diagnostics, the PRM,
and the other implementations.

- **[microcode]** The words with `SPEC/FLAGS` come from the macros of
  ks10, "MACROS -- PC FLAGS". The listing of the ITS build has 50 of them
  and 6 words with `SPEC/ASHOV` or `SPEC/EXPTST`. They are in these
  instructions (simple, flt, extend):
  - `AD FLAGS`: MOVN, MOVM of a negative number, ADD, SUB, AOJ, AOS, SOJ,
    SOS, DADD, DSUB, DMOVN, DMOVNM, DMUL.
  - `JFCL FLAGS`: each JFCL.
  - `CLR FPD` and `SET FPD`: PUSHJ, JSR, JSP, the byte instructions,
    DMUL.
  - `SET AROV`, `SET PDL OV` and `NO DIVIDE`: only on the path of an
    overflow.
  - `LOAD FLAGS`: JRSTF, XJRSTF, the interrupt and the trap.
  - `ASH AROV` and `EXP TEST` load Trap 1 only: ASH, ASHC and the
    floating point instructions.
- **[manual]** Trap 1 and Trap 2 have no hold term (M8620-0-DPE9 rev
  B). E60 loads Trap 2 from DBM 07 OR (DBM 15 AND DP 09), at each word
  with `SPEC/FLAGS`. E85 and E78 load Trap 1 from the ASH overflow, the
  overflow of `AD FLAGS`, SCAD 01 at `SPEC/EXPTST`, DP 10 at `LOAD FLAGS`
  and DBM 08. E78 loads at each word with `SPEC/FLAGS`, `SPEC/ASHOV` or
  `SPEC/EXPTST` (E47). Rev A1 gives the same terms with other chip
  numbers (E209; the table "Program flags" in
  [`data-path.md`](data-path.md)).
- Thus such a word clears each trap flag that it does not set. ADD without
  overflow clears Trap 1 and Trap 2. `SET PDL OV` sets Trap 2 and clears
  Trap 1. A step of ASH without overflow clears Trap 1, so Trap 1 is the
  overflow of the last step of the shift (simple, `ASH36 LEFT`, `ASHL`,
  `ASHCL`). DMUL ends with `CLR FPD`, then sets Trap 1 if Overflow is set,
  also from an earlier instruction (simple, `DMTRAP`).
- With traps on, the microcode takes the trap at the next instruction.
  So the clear of a trap flag by a later word shows only with traps off.
  The boot loader of ITS runs with traps off. An ADD of the loader clears
  a Trap 1 of an earlier instruction **[measured]** (2026-11-27, a boot
  of ITS on the model in step with `emu/ks10-core-soft`).
- **[measured]** 2026-11-27, the microcode-level model
  (`emu/ks10-core-uop/tests/instructions.rs`, the list `flag_cases` of
  `emu/ks10-core-uop/src/cases.rs`). 36 cases
  start with the two trap flags set, and again with all flags of
  executive mode except FPD. The model agrees with the rule above,
  from both fills. ASH 1,2 with AC 1 = 200000,,000001 gives AC 1 = 4,
  OV 1 and TRAP 1 0: the first step overflows, the second does not.
  Random left shifts with ASH and ASHC agree with the rule. The byte
  instructions, DMUL, and FAD, FMP and DFAD (`EXP TEST`) also agree with
  flags set. `the_flag_rules_of_the_microcode` (in the same file) checks
  the rule on the model alone.
- **[measured]** 2026-11-28, the microcode-level model with traps on
  (`WREBR` 020000, an `AOS` as the trap instruction in EPT + 421), a
  temporary test. ASH 1,2 of 200000,,000001 takes no trap and leaves
  Overflow set. ASH 1,1 of the same word takes the trap. DMUL of 0,,2 by
  0,,3 after `JRST 2,` with Overflow set takes the trap. So the last two
  rules show with traps on too: the microcode does not take a trap that
  the PRM gives, and it takes a trap that the PRM does not give.
- No DEC KS10 diagnostic tests the case **[manual]** (a reading of the
  KLAD sources, 2026-11-27). DSKAJ tests AROV with ASH and ASHC by 1 place, and DSKEA
  the trap with ASH by 1 place: there, the only step is the last step.
  DSKDA compares random instructions with a simulator, but the case does
  not show there. It clears TRAP 1 and TRAP 2 in the simulated flags
  before the comparison (DSKDAM, `SENTRY`, `CHECK`). It enables the traps
  with `WREBR` 020000 (`LTRPEN`), so a trap clears the flags of the
  machine, and the arithmetic trap instruction in 421 is a JFCL
  **[measured]** (2026-11-27, a run of DSKDA on `emu/ks10-core-soft`). DSKCF clears the flags with
  `JFCL 17` before each of its two DMUL instructions (DSKCFM, `MSUBR`;
  DSKCFT, "DMUL - TEST E"), so it does not test an Overflow from before.
- **[manual]** The PRM sets Overflow and Trap 1 if a left shift loses a
  bit of significance (PRM 1982, p. 2-41, ASH). The overflow condition
  sets Trap 1, not the state of the Overflow flag (p. 2-78).
- **[emulator]** sims 9556eca0, `kx10_cpu.c`, ASH (240), and KLH10
  6d733f2, `kn10ops.c`, `x_ashflg`, follow the PRM.
- **[measured]** 2026-11-28, the differential runs of
  `emu/ks10-core-soft` with no mask of Trap 1 for the ASH case: SIMH
  differs in 3 cases and KLH10 in 6, all ASH and ASHC.
- **[emulator]** KS10FPGA 5090e7a1, `pcflags.v`: at each PC flags word,
  Trap 1 is 0 unless the word sets it. At ASH TEST, both OV and TRAP 1
  take the overflow of the step, with no hold. Its OV does not agree with
  DPE9: E68 holds OV, so OV after ASH 1,2 of 200000,,000001 is 1, but
  KS10FPGA gives 0. The model and `emu/ks10-core-soft` keep OV.

The project uses the microcode and the data path (rank 1). The three
rules are the cases [`trap-flags-clear`](impldef.md#trap-flags-clear)
(level B), [`ash-trap-last-step`](impldef.md#ash-trap-last-step) and
[`dmul-trap-old-overflow`](impldef.md#dmul-trap-old-overflow).

## DMOVN: the carry flags of the complement

- **[microcode]** DMOVN and DMOVNM negate the low word without its sign
  (simple, `DBLNGA`). If the result is not 0, the microcode complements
  the high word with `[AR]_.NOT.[AR], AD FLAGS`.
- **[manual]** A 2901 logic function also gives the 2902 a generate G
  and a propagate P (The Am2900 Family Data Book, 1978, Am2901A, Figure
  8). `.NOT.A` is R XNOR S with R = 0, so a slice gives G = NOT(S3 S2 S1
  S0) and P = 1. AR holds the word in bits 0 to 35, and 0 in bits 36 and
  37 (the D input, DPE1 to DPE4). So the slice of bits 34 to 37 has G = 1,
  and the carry goes through all slices: CARRY OUT is 1. The result has
  no overflow, so Carry 1 = overflow XOR carry 0 = 1 (EK-OKS10-TM-002,
  5.5.5).
- **[measured]** 2026-11-27, the microcode-level model
  (`emu/ks10-core-uop/tests/instructions.rs`, the list `flag_cases` of
  `emu/ks10-core-uop/src/cases.rs`). DMOVN of
  0,,5, of 5,,5, of 777777,,777777 and 5, of 400000,,0 and 5, and DMOVNM
  set Carry 0 and Carry 1.
- **[emulator]** KS10FPGA 5090e7a1, `alu.v`: only the arithmetic
  functions give the carry out, so the complement sets no carry flag.
  sims 9556eca0 (`kx10_cpu.c`, DMOVN) and KLH10 6d733f2 (`inmove.c`,
  `i_dmovn`) set no flag here **[measured]** 2026-11-27: with
  `emu/ks10-core-soft` on the microcode rule, the differential run gave
  11 differences with each emulator, all DMOVN and DMOVNM.
- No DEC KS10 diagnostic tests the case **[manual]** (a reading of the
  KLAD sources, 2026-11-27). DSKCC tests the flags of DMOVN and DMOVNM
  with the low words 0 and 400000,,0 (`DMVNF`, `DMVNMF`): the magnitude
  is 0, so the high word is negated.

The project uses the microcode and the data path (rank 1). The case
[`dmovn-carry`](impldef.md#dmovn-carry) is level B, so each core can choose
([`emulator.md`](emulator.md), decision 24).

## DMUL: the carry flags of QMULT

- **[microcode]** DMUL calls the subroutine QMULT four times (simple,
  `DMUL`, `DMUL2`, `QMULT`). The products are C(E+1) * C(AC+1); C(E) *
  C(AC+1) plus the high part of the first; C(AC) * C(E+1) plus the low
  35 bits of the second; C(AC) * C(E) plus the high parts of the second
  and the third. QMULT ends with `[ARX]+[ARX], AD FLAGS`, with the high
  part of its product in ARX.
- **[manual]** `AD FLAGS` sets Carry 0 and Carry 1 from the carries of
  the 2901, and keeps a flag that is set (M8620-0-DPE9 rev A1, E305;
  [`data-path.md`](data-path.md), "Program flags"). For
  ARX + ARX, Carry 0 is the sign of the high part, and Carry 1 is its
  bit 35 in two's complement. Overflow needs a high part outside
  -2^35 to 2^35 - 1. Only the last part of (-2^70)^2 is outside.
- **[measured]** 2026-11-27, the microcode-level model: a run that read
  ARX at the `AD FLAGS` word of QMULT (its address + 4), for 204 operand
  pairs from a fixed seed. ARX at each of the four words is twice the
  high part, as a 40-bit number, and the flags after DMUL follow from
  these values in each pair. Thus DMUL sets Carry 0 and Carry 1 if a
  high part is negative, and (-2^70)^2 sets Overflow, Carry 1 and Trap 1.
  `emu/ks10-core-uop/src/cases.rs` (`random_dmuls`) keeps 42
  of these cases.
- **[emulator]** sims 9556eca0 (`kx10_cpu.c`, DMUL: Overflow and Trap 1
  if `flag3` is 3, that is both operands -2^70) and KLH10 6d733f2
  (`kn10ops.c`, `op10dmul`) set Overflow and Trap 1 for (-2^70)^2, and
  no carry flag. **[measured]** 2026-11-27: with `emu/ks10-core-soft` on
  the microcode rule, the differential run gave 3 differences with each
  emulator, all DMUL.
- DSKCF checks only Overflow after DMUL **[manual]**. `MULTF` tests the
  PC word with `TLZE SCR2,AROV` (DSKCFT, "DMUL - TEST C"), and
  "DMUL - TEST E" expects Overflow for (-2^70)^2 (a reading of the KLAD sources,
  2026-11-28). No DEC diagnostic tests the carry flags of DMUL.

The project uses the microcode (rank 1). The case [`dmul-carry`](impldef.md#dmul-carry)
is level B, so each core can choose ([`emulator.md`](emulator.md),
decision 24).

## XPCW: the address of the new flags

- **[manual]** PRM 1982, p. 2-70, JRST 07: XPCW saves the flags and PC
  in E and E+1, then restores the flags and PC from E+2 and E+3.
- **[microcode]** `src/kshack/simple.42`, `XPCW` and `PIXPCW`: the word
  `VMA_[AR]+1` (`ks10.47`:1904, B/@1 and DEST/AD) stores the PC at E+1
  and leaves E+1 in AR. The next word, `[AR]_[AR]+1, START READ`, has no
  `LOAD VMA` (`ks10.47`:1872, `START READ`), so the read goes to E+1.
  `XJRSTF` takes the flags from that read and the PC from AR + 1 = E+3.
  The DEC microcodes V117, V123 and V130 have the same words.

The project uses the microcode: the new flags come from E+1, the PC word
that XPCW stored, and the new PC from E+3. `ks10-core-soft` does the
same (`ops.rs`, `xpcw`). No file
of the ITS system sources uses XPCW **[its]** (a search of `src/system`,
2026-11-30).

## SCAD: seven or eight functions

- **[manual]** EK-OKS10-TM-002, 5.5.4: the SCAD ALUs "are limited to the
  seven functions listed in the table at the upper left [of DPM3] because
  selection is made by only three bits".
- **[microcode]** `src/kshack/ks10.47`, field `SCAD`: eight codes, 0 to 7
  (`A*2`, `A.OR.B`, `A-B-1`, `A-B`, `A+B`, `A.AND.B`, `A-1`, `A`).

The project uses the microcode: eight codes. Whether two codes give
the same function is open ([`unknowns.md`](unknowns.md), "Data path
connections").

## Dispatch: the address bits of each group

- **[microcode]** `src/kshack/ks10.47`, "MICROCODE FIELDS -- DISPATCH":
  DISP EN 40 and DISP EN 10 control the low 4 bits of the jump address,
  DISP EN 20 controls "THE HI 7 BITS", and all 11 bits need two groups.
- **[manual]** EK-OKS10-TM-002, 5.4.1, bits 57–62: the dispatch is ORed
  with `J` bits 0–7 or 8–11 or both.
- **[manual]** M8622-0-CRA1 rev A1: group 20 drives address bits 00–07
  (E516, E517, E520, E521). For codes 2 and 3, bits 00 and 01 are 0.

The project uses the schematic: group 20 drives bits 00–07. The
microcode text counts 7 bits because bit 00 is outside the 4000 words of
the control RAM.

## The subroutine stack of the CRA: 15 or 16 places

- **[manual]** EK-OKS10-TM-002, 5.4.5: the stack holds 15 levels.
- **[manual]** M8622-0-CRA3 rev B (MP00540, PDF page 174), "CRAM
  ADDRESS SUBROUTINE STACK": three 74S189 RAMs of 16 x 4 bits (E78,
  E56, E149) hold the 12 address bits. A 74LS169 4-bit counter (E32)
  addresses them through E16 and E17. So the stack has 16 places, and
  the counter wraps from 15 to 0.

Both are sources of rank 3. The drawing gives the chips of the data path
(AGENTS.md, "Sources of truth"), so the project uses 16 places. The
microcode-level model (`emu/ks10-core-uop/src/machine.rs`, the field
`stack`) and the first core (`archive/ucode-core/rtl/ks10/ks10_cra.sv`) have 16 places and
a 4-bit counter that wraps. The two statements differ only if the
microcode nests more than 15 calls. In the co-simulation of step R1 the
stack holds at most 5 places
([`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md), "Step R1").

## The word in AC block 7 after bad data

- **[microcode]** `src/kshack/ks10.47`, edit 67: "ON A BAD DATA ERROR,
  STORE THE BAD WORD IN AC BLOCK 7 WORD 0". Edit 74: edit 67 "GENERATES
  A DATA PATH PARITY ERROR BECAUSE OF THE BAD DATA".
- **[microcode]** `src/kshack/itspag.98`, `PFD` code 3: `[BRX]_IO DATA,
  AD PARITY OK/0, J/BADDATA`, then `WORK[BADW0]_[BRX]`. The macro
  `[]_IO DATA` is `AD/D,DBUS/DBM,RAMADR/VMA,DEST/AD,B/@1` (ks10.47): it
  does not select DBM/MEM. The assembled word (control RAM 2443) has DBM
  7 and the number field 0. The assembly equals the listing of the ITS
  build (`make microcode`).
- **[manual]** MP00540 DPM1 and DPM2 rev B: each bit of the DBM mixer is a
  74LS151; DBM 7 selects the number field for all 36 bits. Only the
  microword register drives the selects (CRM2 rev B), apart from the
  byte insertion. The memory buffer reaches the DBus only through DBM 6.

The project uses the microcode on the data path (rank 1): AC block 7
word 0 takes 0. `ks10-core-soft` stores 0 too
(`emu/ks10-core-soft/src/machine.rs`, `read_word`). ITS reads the word in its
scan of memory (`its.1652`, `PARSCN`, `UMOVE C,0` with `AC7CTX`).

## DSKDA: the NXM test below 256 Ki words

- **[manual]** DSKDA.SEQ of the KLAD sources (DSKDA version 0.2,
  12-JUL-79), test NXMTST in DSKDAM.MAC (SEQ 0149 and 0150). The
  expectation of a DEC diagnostic is rank 2 of the sources
  ([`AGENTS.md`](../AGENTS.md), "Sources of truth"):
  - Listing lines 3975 to 3977 (`MOVE MEMSIZ+1`, `CAIL 0,777777`, `JRST
    NXM256`): the test runs only with less than 256 Ki words of memory.
  - Line 3984 (`CONO APR,LAPRAL+LACLK`, 121640) clears the error flags
    and enables the error flags and the interval timer flag. Lines 3985
    and 3986 (`CONSO APR,LACLK`, `JRST .-1`) wait until the interval timer
    flag is set.
  - Line 3989 (`CONO APR,LCNXER(4)`) clears only the NXM flag and sets
    the PI level from AC 4. Line 3990 (`CONO PI,2377`) turns on the
    channels. Line 3993 (`CAM (1)`) then reads a nonexistent address.
  - Lines 4006 to 4009 (NXMTRP, the trap of the error channel): if the
    NXM flag is 0 (`CONSO APR,LNXMER`), the test prints "GOT NON-EX-MEM
    INTERRUPT WITHOUT NXM FLOP SET".
  - The symbols are in PARAM.KSM (SEQ 0065): `LAPRAL==121600` "CLR ALL
    ERROR FLAGS & ENABLE", `LACLK==40` "INTERVAL TIMER", `LCNXER==020400`
    "CLR NON-EXISTENT MEMORY", `LNXMER==400`.

  So DSKDA expects that the first interrupt on the error channel after
  line 3990 comes from the NXM flag.
- **[measured]** 2026-12-02: the model `ks10-core-uop` at dfa77fc with
  the DEC microcode V117, the right half of the switches 010000, 64 Ki
  and 128 Ki words, and the start of `tb_ks10 --diag` (no EXECUTE).
  DSKDA prints "ERROR IN NON-EX-MEM TEST - GOT NON-EX-MEM INTERRUPT
  WITHOUT NXM FLOP SET" with PC 034215. At the first entry into NXMTRP,
  the saved PC is 034203: the interrupt comes before the reference at
  034204. The APR flags are 003 (flags 30 and 31), the interval timer
  flag is enabled, the PI level is 5, and NXM ERR is 0.
- The model requests the APR interrupt if an APR flag and its enable are
  both set (`apr_int_req` in `emu/ks10-core-uop/src/machine.rs`, with
  the source M8621-0-DPMB rev B, E131, E140, E135, E97 **[manual]**).
  The interval timer flag of line 3985 is still set and enabled after
  line 3989, so the model interrupts at line 3990.

With the switches INHBLT and INHNXM (right half 014000; DSKDAT.MAC, SEQ
0050, `INHNXM==4000`), DSKDA passes at 64 Ki words on the model. At 512 Ki
words it skips NXMTST, so the runs before step R2e never reached it
([`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md), "Step R2e", M18).

A DEC microcode that fails on the model can point to an error of the
data path ([`AGENTS.md`](../AGENTS.md), "Sources of truth", rank 1).
Step R2e1 analysed the case (2026-12-02). The sources of rank 1 and 3
give the behaviour of the model:

- **[microcode]** V117 listing `KS10.MCR` of the diagnostic tape
  (`INOUT.MIC`, `TOCK2` and `TOCK3`, source lines 7019 to 7030; `TOCK`
  is at line 7008): at each 1 ms tick the microcode counts down the time
  to go. When it reaches 0 or less, it reads the APR flags, ORs in 40
  (flag 30) and loads them with `SPEC/APR FLAGS`. The cross-reference of
  the listing names three words with `SPEC/APR FLAGS`: source lines 6852
  and 6856 (`WRAPR2`) and 7029 (the timer code after `TOCK2`). So only WRAPR and the tick load the flags. The ITS microcode
  has the same words (`inout.50`, `TOCK`, "SET TIMER INTERRUPT FLAG").
- **[microcode]** V117 `WRAPR` (source lines 6826 to 6857): the flags
  that bits 24 to 31 select change only with CLR (bit 22) or SET (bit
  23). The enables change only with EN (bit 20) or DIS (bit 21). `CONO
  APR,LCNXER(4)` (020400 plus the level) thus keeps flag 30 and its
  enable, and sets the PI level.
- **[manual]** 1982 Processor Reference Manual, 4.8 "System
  Conditions", RDAPR (page 4-41): bit 32 means that "some flag in bits
  24-31 is set and has been enabled to interrupt". The microcode sets
  bit 30 at the end of an interval (4.6, "System Timing").
- **[manual]** EK-OKS10-TM-002, 5.6.5 "Error Logic" and 5.6.6 "Priority
  Interrupt" (page 5-56): "The setting of any APR flag can request an APR
  interrupt if the program has set the corresponding enable". The PI
  request lines go through flip-flops that the cycle clock loads, and
  then through the flip-flop of the interrupt request of the microcode.
  So the request reaches the microcode after a few clocks.
- The model has the same rule (`apr_int_req`, with its citation of
  M8621-0-DPMB rev B).
- **[emulator]** KS10FPGA (commit 5090e7a, `fpga/ks10/cpu/apr.v`,
  `aprINTREQ`) has the same rule.

So after line 3990 (`CONO PI,2377`), flag 30 and its enable request an
interrupt on the error channel before the reference of line 3993.
Even one instruction more before the interrupt does not change this: the
reference is two instructions later. DSKDA itself clears the flag in
the same sequence in its other interrupt tests: `CONO
APR,LAPRAL+LACLK(4)` after the wait for the clock (listing lines 3838
and 4077, INTXX and BLTTST). NXMTST uses `LCNXER(4)` there, which does
not clear it. The sources read in this step (the V117 and ITS listings,
the PRM and EK-OKS10-TM-002) show no other read-back of the flags, no
other gate of APR INT REQ and no later recognition of the interrupt.

Step R2e2 read the sheets of the APR interrupt request (2026-12-02):

- **[manual]** M8621-0-DPMB rev B, "Data path memory APR device"
  (MP00540, PDF page 151):
  - E131 and E140 are 74LS54 gates. Each ANDs four APR flags with their
    enables and gives the NOR of the four terms: E131 for flags 24 to
    27, E140 for flags 28 to 31.
  - E97 (74LS04) inverts E123 R2, which is DP 32 at the clock DPM5 CLK
    APR EN.
  - E135 (74LS10) is the NAND of E131, E140 and E97. Its output is DPMB
    APR INT REQ H.
  - So APR INT REQ is 1 if a flag of 24 to 31 and its enable are both 1,
    or if DP 32 of the last `SPEC/APR EN` was 1. The path has no clock
    and no other gate.
  - Flag 30 is E147 (74LS74): D is DP 30, the clock is DPM5 CLK APR
    FLAGS, the preset is DPMC +3V B, and the clear is DPMA RESET B L.
    So only `SPEC/APR FLAGS` and the reset change it. Flag 27 has the
    preset DPMC NXM ERR L (E139).
- **[manual]** M8621-0-DPMB rev A1, the sheet of the other print set
  (MP00540, PDF page 165), has the same gates with other chip numbers:
  E817 and E917 (74LS54), E309 (74LS04) after E916 R5 (DP 32 at DPM5
  CLK APR EN), and E121 (74LS10) for APR INT REQ. Flag 30 is E915, with
  the preset DPMC +3V A.
- **[manual]** M8620-0-DPEB rev B, "DP exec (etch) priority interrupt"
  (MP00540, PDF page 122): DPMB APR INT REQ H goes through E119
  (74LS04) to the enables of the decoder E166 (74LS156). E173 gives its
  select inputs, DP 33 to 35 at DPE5 SPEC/APR EN. E166 drives BUS PI REQ
  1 to 7. E167 (74LS377) loads BUS PI REQ 1 to 7 at each clock (DPE5
  CLK F, with its enable at ground).

These sheets agree with the model (`apr_int_req` and
`bus_request_lines`). The path from E167 to the microcode is in
[`data-path.md`](data-path.md), "Interrupt request" and "INT OR ERR"
(DPEB, DPM6) **[manual]**: the interrupt makes a page fail at the next
memory cycle. Each link from flag 30 to the interrupt before line 3993
thus has a source of rank 1 or rank 3: the V117 words of `WRAPR` and
`TOCK`, DPMB, DPEB and DPM6.

No source read shows that the data path of the model is wrong, so the
model and the core do not change. The case stays open:

- If the sources above are complete, NXMTST fails on a KS10 with less
  than 256 Ki words **[estimate]** (basis: the sources above). DSKDA
  expects the opposite. The expectation of a DEC diagnostic has rank 2,
  above the manuals, but it applies only to the class of the test.
- No record of a run of NXMTST on a KS10 with less than 256 Ki words
  was found. So it is not known if the expectation of DSKDA for that
  memory size is recorded data of the machine. Such a record can decide
  the case. KS10FPGA runs DSKDA in its testbench (`test_dskda.vh`), but
  the memory size of that run is not known.

Until then, the narrowed check applies. DSKDA runs with INHNXM (014000)
below 256 Ki words: on the board, and on the model at 64 Ki words. `make
cosim-long` runs it at 512 Ki words, where it skips NXMTST
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 55).

## Memory status register: the write of POWER FAIL

- **[its]** `src/system/ksdefs.194`, `%KEPWR`: "Memory backup power is
  low [R/C]". A write of 1 clears the bit, as for `%KEHLD`.
- **[manual]** KS10 reference card, memory status register, bit 12:
  "CLEARED WHEN WRITTEN WITH A 1".
- **[manual]** EK-OKS10-TM-002, figure 5-30, the write format: "POWER
  FAIL (0 BIT CLEARS FLAG)". M8618-0-MMC5 rev B, E61, E51 and E58 agree:
  STATUS LOAD EN with bit 12 at 0 clears POWER FAILED.

The project uses KSDEFS (rank 1): a write of 1 clears the bit (case
[`memstat-power-fail-write`](impldef.md#memstat-power-fail-write); `emu/ks10-machine/src/memory.rs`,
`MemStatus`). ITS writes the
register only after a memory error: `%KEHLD` and `%KEREF`, with bit 12
at 0 (`its.1652`, after `PARSCN`).

## The correction code of data bit 29

- **[manual]** EK-OKS10-TM-002, Table 5-5 (page 5-67): check bit value
  056 for data bit 29.
- **[manual]** EK-OKS10-TM-002, Figure 5-29 (page 5-66): bit 29 has CP,
  C40, C10, C4 and C2, thus 156. The rule of the figure gives the same:
  each data bit has an odd number of check bits, and the text of page
  5-67 says that a single error gives odd parity. 056 has 4 bits.
- **[its]** `src/system/ksdefs.194`, after `%KEECC`: the codes 61 to 66
  locate bits 1.6 to 1.1 (DEC bits 30 to 35), and the codes 51 to 56 bits
  2.3 to 1.7 (DEC bits 24 to 29). It decodes the low 6 bits only, so it
  agrees with both.

The project uses Figure 5-29: 156 (`spec/ecc.toml`).

## TM03: a space that stops at a tape mark

- **[emulator]** KLH10 6d733f2, `dvtm03.c`, `tm_cmddon`: after Space
  Forward or Space Reverse, FC has the count; there is no error bit.
- **[emulator]** sims 9556eca0, `kx10_tu.c`, `FNC_SPACEF`: if the space
  stops at a tape mark before FC counts to 0, the formatter sets the frame
  count error (FCE).
- **[its]** `src/kshack/cmds.m80`, `MBINT`: "we expect there to be a frame
  count error from the space forward". `src/system/nmtape.30`, `MGSPCF`,
  accepts FCE after a space.

The project uses the 8080 source: a space that stops at a tape mark
before the count ends sets FCE (case [`tm03-space-tape-mark`](impldef.md#tm03-space-tape-mark)).

## TM03: a read of a tape mark

- **[emulator]** KLH10 6d733f2, `dvtm03.c`, `tm_flsbuf`: the read ends
  with FC 0 and TM; no error bit.
- **[emulator]** sims 9556eca0, `kx10_tu.c`, `FNC_READ`: the read sets
  FCE and the controller transfer error.
- **[its]** `src/system/nmtape.30`, `MGRD1A`: "the TM03, which doesn't
  give a FC error on READ". ITS checks TM on the normal path and on the
  error path (`MGRERR`, `MGRER2`).

The ITS source does not decide the case. The project uses KLH10, which
agrees with the ITS comment: a read of a tape mark gives TM without an
error (case [`tm03-read-tape-mark`](impldef.md#tm03-read-tape-mark)).

## Register 210 bit 7 (MEM) and the NXM check

- **[manual]** EK-OKS10-TM-002 Table 5-9, CSL3 MEM (register 210):
  "Enable reception of DATA CYCLE on KS10 bus. When 0, allows check of
  nonexistent memory (NXM) circuit."
- **[manual]** KNS10.PNT (version 5.2), `EMCONT` and `DMGO`: the value 343
  and 362 set bit 7, with the comment "CHECK NXM".
- **[manual]** MP00540 CSL3 rev D: E135 takes CSL3 MEM H at CSL4 GRANT (1),
  and its output starts the counter E134. After four R clocks, NON XMEM
  sets NEXM (E145), unless CSL8 MEM BUSY L clears E135 first.

The project uses the drawing and the program: bit 7 = 1 enables the NXM
check (`emu/ks10-csl/src/ks10.rs`).

## The clear of NEXM

- **[manual]** KNS10.PNT, `NIXOM`: `OUT BUSCTL` with 0, "CLR NXM BIT AFTR
  REPORT".
- **[manual]** MP00540 CSL3 rev D, E145: only CSL3 CSL REG WRT 114 L
  clears NEXM. A write to 210 changes E135, the start of the NXM counter.

The project uses the drawing: a write to 114 or 115 clears NEXM.

## The bits of register 210 for a memory write

- **[manual]** EK-OKS10-TM-002 Table 5-10: a memory write sets BUS REQ,
  XMIT ADR and XMIT DATA.
- **[manual]** KNS10.PNT, `DMGO`: 362 also sets MEM and LATCH DATA, with
  the comment "LATCH DATA SENT PREVENTS FALSE PAR ERR".
- **[its]** `src/kshack/cmds.m80`, `DMGO`: the same value 362, with the
  same comment.

The model of the board (`emu/ks10-csl/src/ks10.rs`) follows the program
for a memory write: it accepts 362 and the same bits without MEM. The
8080 source of the ITS tree is rank 1, and Table 5-10 is rank 3, so the
program decides. An I/O write is 160, as in Table 5-10 (`DI`,
`DIFLAG`).

## The RAM file of the DEC microcode V130 in KS10FPGA

- **[manual]** The DEC listing V130 (`microcode/V130/ks10.mcr` of
  KS10FPGA, commit 5090e7a1, header `KS10 MICROCODE V130, 7-JAN-86`): the
  U lines give 2024 (decimal) control RAM words.
- **[emulator]** The RAM file next to it (`microcode/V130/ks10.ram`, the
  same commit): bit 35 of each 36-bit word is 0. The file keeps a word in
  five bytes of seven bits, and the eighth bit of the fifth byte holds
  bit 35 (`ks10_machine::sav::words`). No fifth byte of the file has that
  bit set. `t10ki.ram` is the same.

**[measured]** 2026-11-29: the RAM file entries made from the listing
with the layout of `.RAMFILE` agree with the file in all bits but entry
bits 71 and 107, the last bits of `NUM_HIGH` and `DISP_HIGH`. They differ
in 1887 (decimal) entries, and those entries have a wrong parity bit. The
RAM file `KS10.RAM` of the DEC microcode V117 on the diagnostic tape has
the bit, and it agrees with its own listing in all bits. With the V130
file in the control RAM, the model stops at the second instruction, at a
dispatch that it does not have.

The project uses the listing: the tests load V130 from `ks10.mcr`
(`ks10_core_uop::cram::cram_from_listing`).
