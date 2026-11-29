# The memory word, ECC and watch registers

This document is a design. It gives:

- the use of the 64 bits that hold one 36-bit word in the PS memory;
- error detection and correction (ECC) of the guest memory, with the
  code and the memory status register of the KS10;
- the watch function of a core in the PL.

State (2026-11-29): the ECC is built in the processors in software,
with the store of the first row of "The PS side" (`ks10_machine::memory`)
and the command `mem inject`. The PL side is not built. The watch
function is built in the processors in software
([`emulator.md`](emulator.md), "Debug stops").

## Design decisions

Decided on 2026-11-28:

1. The spare bits of the 64-bit word hold check bits for ECC.
2. The watch function uses registers with comparators in the processor.
   It does not use a tag bit in each memory word. The reason is lower
   complexity.
3. The watch function is for the operator. The guest cannot see it.

Decided on 2026-11-29:

4. The code is the code of the KS10 memory controller ("The code").
   Thus the memory status register shows the values of a real machine.
5. Each writer of the guest memory writes the check bits: the PL, the
   devices, the console and the checkpoint load. All PS code reaches the
   guest memory through one type of `ks10-machine` ("The PS side"). A
   word without check bits does not exist, so the design has no flag
   for it and no scrub.
6. The processors in software model the ECC of the memory controller,
   with the memory status register, injection and the effects on the
   processor. The co-simulation thus compares the core with the model
   also for a memory error.

## The DDR controller of the PS has no ECC on this board

- The DDR controller of the Zynq-7000 has ECC only with 26 data lines:
  16 for data and 10 for check bits **[manual]** (UG585 v1.7, 10.8,
  page 310).
- The PYNQ-Z2 has one DDR3 device of 16 bits. `DQ16` to `DQ31` have no
  connection (`3rdparty/PYNQ-Z2/docs/ps.md`, "DDR3").

Thus the memory of Linux has no ECC. Only the guest memory gets check
bits, in the spare bits of each word.

## What the KS10 has

The memory controller is the MMC board. Its ECC **[manual]**
(EK-OKS10-TM-002 5.7.7 and 5.7.8, pages 5-64 to 5-69; EK-0KS10-TM-001
5.6, pages 5-54 to 5-61):

- A word in the MOS memory has 36 data bits and 7 check bits: CP, C40,
  C20, C10, C4, C2 and C1. They are MOS bits 36 to 42 in that order
  **[manual]** (KSREF rev 4, page 2-18).
- A write stores the check bits that the parity network gives. A read
  computes them again and compares. The result is the correction code:
  0 for a correct word.
- One wrong bit gives a code with odd parity. If the bit is a data bit,
  the controller complements it before the data goes to the processor.
  One wrong check bit needs no correction.
- Two wrong bits give a code with even parity, not 0. The controller
  sends the data with BUS BAD DATA CYCLE.
- More than two wrong bits give no defined result (Table 5-6).
- If the code is not 0, the data cycle comes one bus cycle (150 ns)
  later (Figure 5-28).
- The controller does not write a corrected word back. The word stays
  wrong until a program writes it **[estimate]**. Basis: no write-back
  in the descriptions of the read and of the read-pause-write.
- In a read-pause-write with an uncorrectable word, the controller ends
  the cycle without the write (5.7.6).

The memory status register (I/O address 100000; Figure 5-30;
[`devices.md`](devices.md), "memctl"):

- An error sets HOLD. While HOLD is 1, the register keeps the error
  address and the correction code of the first error. A write with bit
  0 set clears HOLD **[manual]** (KSREF rev 4, page 2-17).
- BAD DATA (bit 1) shows that the held error was uncorrectable.
- The correction code (bits 5 to 11) is the code of the read, not the
  stored check bits **[manual]** (EK-0KS10-TM-001 page 5-57).
- Each status write loads the force check bits (bits 28 to 34) and ECC
  OFF (bit 35) (MMC3 E144, E131; `unibus.rs`, `MemStatus`). At a memory
  write, each force bit complements its check bit **[manual]**
  (EK-0KS10-TM-001 page 5-56: the force bits are the input of the parity
  network). So the force bits apply to each write until the next status
  write.
- With ECC OFF, the controller detects errors and does not correct them
  **[manual]** (KSREF rev 4: "errors will still be detected but no
  corrections made"). The drawings give the details **[manual]**
  (MP00540 MMC5 rev A2, MMC4 rev A1, MMCA rev B1): each code that is not
  0 sets HOLD, also a code of one check bit. CORRECT EN and
  UNCORRECTABLE ERR need ECC ON. So with ECC OFF the word goes out as
  stored with BUS DATA CYCLE only, and BAD DATA of the status register
  stays 0.
- A code of one check bit, or a code with odd parity of no data bit,
  complements no data bit. It still gives CORRECTED DATA (MMC2 rev A1:
  the decoders cover the codes of the data bits only).

The processor **[manual]** (EK-OKS10-TM-002 5.6, pages 5-55 and 5-56;
KSREF rev 4; MP00540 DPMC rev D, DPMB rev B):

- MMCA CORRECTED DATA, a line of its own, presets APR flag 29 (DPMB
  E147). No gate selects the cycles of the processor, so a corrected
  read of a device sets it too **[estimate]** (basis: the drawings; the
  backplane wiring is not traced).
- BUS BAD DATA CYCLE in a memory cycle of the processor sets BAD DATA ERR
  (DPMC E4, E10). It holds until CLEAR MEM CYCLE, as NXM ERR does, gives
  a page fail in the word that completes the cycle, and presets APR flag
  28 (DPMB E139). A device read does not set it: BUS MEM CYCLE is 1 only
  for a cycle of the processor (DPMC E39, E45).
- The microcode makes the page fail word with bit 4.6 **[microcode]**
  (itspag, `PFD` code 3, `BADDATA`, `HARD`). It stores 0 in word 0 of AC
  block 7, not the bad word that a comment of the microcode names
  ([`discrepancies.md`](discrepancies.md)).
- On a device read with bad data, the Unibus adapter sets "bad mem
  data" (`%UBBAD`). With "disable transfer on uncorrectable data"
  (`%UBDXF`) it gives no SSYN, so the device times out **[estimate]**
  (basis: MP00540 UBA4 rev C, E76, E85, E88; UBA2 rev C, E55, E71).

What ITS does **[its]** (`its.1652`):

- It does not look at APR flag 29 (`CLKKS1`).
- On APR flag 28, it reads the memory status register and scans all of
  memory (`CLKB1E`, `PARSCN`). Each bad word gives a page fail in the
  scan. If the error is in the memory of the system, ITS stops with `BUG
  HALT`. Otherwise the job that ran gets a parity error interrupt
  (`%PIPAR`).
- A page fail for bad data outside the scan is `BUG AWFUL` (`PFAIL`,
  "NXM OR PARITY ERROR DIDN'T INTERRUPT"). The page fail of the
  processor comes before the APR interrupt, so a read of bad data by a
  program ends there. The comment of ITS itself asks "Bad stuff should
  interrupt us, right?".

## The code

**[manual]** EK-OKS10-TM-002 Figure 5-29 (page 5-66) gives the data bits
of each check bit. The rule of the figure:

- Data bit n (DEC number) has the numbers h = n / 6 + 1 and
  l = n mod 6 + 1, both from 1 to 6.
- C40, C20 and C10 are the bits of h. C4, C2 and C1 are the bits of l.
- CP is set if h and l together have an even number of 1 bits. Thus each
  data bit goes to an odd number of check bits.
- Each check bit has even parity over itself and its 18 data bits
  (page 5-64). A word of 0 thus has the check bits 0.

The correction code of one wrong data bit n is CP, h and l as the octal
digits 1hl or 0hl. ITS decodes the same numbers **[its]**
(`ksdefs.194`, after `%KEECC`). Table 5-5 of the manual gives 056 for bit
29; the figure gives 156 ([`discrepancies.md`](discrepancies.md)).

`spec/ecc.toml` is the one definition of the code. A generator writes
the Rust and the SystemVerilog from it. Its tests compare the table with
the decode table of `ksdefs.194` and with Table 5-5.

## The 64-bit word

| Bits | Name | Contents |
|---|---|---|
| 35:0 | DATA | The 36-bit word. Bit 35 of this table is bit 0 of the DEC numbers |
| 42:36 | CHECK | The check bits as stored: C1 in bit 36, C2 in 37, C4 in 38, C10 in 39, C20 in 40, C40 in 41, CP in 42 |
| 63:43 | | Reserved. Must be 0 |

- The correction code of a read is CHECK XOR the check bits of DATA. Its
  bits have the order of the field "ECC bits" of the status register.
- A word of 0 is a correct word. The PS clears the region at the start,
  so each word is correct before the guest runs.
- A word with a reserved bit set has a format error. It does not come
  from a bit that changed in the memory. It comes from a write that is
  not a word: a wrong address, a write of other data, or one half of a
  word. It is thus a sign of a design error. The reader counts it and
  uses DATA and CHECK as they are.

## The PS side

All PS code reaches the guest memory through one type of `ks10-machine`:
the memory with its controller. The type has two stores:

| Store | Use | Contents |
|---|---|---|
| Words in the process | The processors in software | The data of each word, and a table of the words whose check bits are not the check bits of their data, with their correction code |
| The reserved region | A core in the PL | The 64-bit words of the table above, through the module of `plio::mmio` |

- In the first store, only an injection or a write with force bits puts
  a word into the table. If the table is empty, a read costs one test.
- A read gives the data after correction, and the kind of the result:
  correct, corrected or uncorrectable. The controller updates the status
  register as the MMC does.
- A write stores the data with its check bits and the force bits of the
  status register.
- The operator console and a checkpoint read the words as stored, with
  their correction code, and do not change the status register.
- A transfer from or to a file goes through a buffer of words, as the
  device models do today.

Thus no PS code sees the check bits in a `W36`. The devices of
`ks10-machine` take the memory type in place of `&mut [W36]`.

**[estimate]** The encoder does not limit the speed of the PS. Basis: a
read of one word of the region by the PS takes about 133 ns
([`mem-path-experiment.md`](mem-path-experiment.md), B8). The check bits
are 7 parities of 18 bits, a few instructions with a population count.

## Errors

An error must not stay silent. Each event goes to three places:

| Event | Guest | Operator | Test mode |
|---|---|---|---|
| One wrong bit | As on the KS10: corrected data, APR flag 29, the status register | Counter, and a latch of the address and the code | Failure, if no injection made it |
| Two wrong bits | As on the KS10: bad data, APR flag 28 and a page fail, the status register | Counter and latch | Failure, if no injection made it |
| Format error (PL only) | Nothing | Counter and latch | Failure |

- "Test mode" is each automatic test and each replay. There, an event
  that the test did not inject is an error of the design or of the
  hardware. In daily use, the system corrects and reports, as a KS10 does.
- The guest status register holds the first error only. The latch of the
  operator is separate: it holds the last event, and the counters count
  each event.
- The operator part of the PL is in `spec/regmap.*`: the counters, the
  latch and a bit that clears them.

### Injection of errors

- The operator console changes bits of a stored word: data bits, check
  bits or both. The next read of the word gives the event. A store of
  the word by the guest removes the error.
- The guest uses the force check bits and ECC OFF of the status
  register, as on a KS10.

## The PL side

- The decoder is on the path of a refill of the PL cache. The encoder is
  at the write queue. The force check bits are an input of the encoder.
- The cache holds DATA only: 36 bits, the width of a block RAM of the
  7 series (UG473). The check bits do not go into the cache.
- **[estimate]** The decoder adds one register stage to a refill. Basis:
  the code is some levels of XOR over 43 bits. For comparison, the median
  of a 1-beat read is 19 cycles at 100 MHz
  ([`mem-path-experiment.md`](mem-path-experiment.md), M1).
- The ECC covers the PS memory and the AXI path. It does not cover the
  cache, the write queue before the encoder, or the processor.
- The delay of the data cycle is a wait for memory. It adds clocks and no
  microcycle ([`pl-core.md`](pl-core.md), decision 3), so the model does
  not count it.
- The memory status register is in the PL, because the processor reads
  in the PL set its error fields. The PS reads and writes it through the
  register block. A read or a write of the PS memory by the PS updates it
  through the same registers.

## Watch registers

A core in the PL has the stop conditions of the processors in software
([`emulator.md`](emulator.md), "Debug stops"): one breakpoint, one watch
address and a stop count. The PL has one register for each:

| Register | Contents |
|---|---|
| Breakpoint | Kind (executive PC, user PC, physical fetch address), the address, enable |
| Watch | The physical address, READ, WRITE, enable |
| Stop count | The instruction count of the stop, enable |
| Hit | The condition, the address, the kind of access, the PC |

- The comparators are on the address path of the processor, before the
  PL cache. A hit of the KS10 cache in the RAM file matches too.
- The rules of the references that match, and the guest effects (none),
  are those of [`emulator.md`](emulator.md), "Debug stops".
- A device write is a write of the PS. The PS compares it in software,
  as the processors in software do.
- This is not the MAR of ITS. The KS10 has no address break: the ITS
  source assembles the MAR out for the KS10 **[its]**
  (`src/system/its.1652`, "KS10 HAS NO MAR"). A function that the guest
  can see is a change of the machine, and it needs its own entry in
  [`conformance.md`](conformance.md).

## Effects on other documents

| Where | Change |
|---|---|
| `spec/` | `ecc.toml` with a generator and tests |
| `spec/regmap.*` | The memory status register, the error counters and the latch, the watch, break, stop count and hit registers, `CAPS` bits |
| [`mem-path-experiment.md`](mem-path-experiment.md) | Repeat B9 with ECC. Measure the encoder of the PS side in B8 |
| [`emulator.md`](emulator.md) | The memory type, the injection command, the memory status register with errors |
| [`checkpoint.md`](checkpoint.md) | The correction code of each wrong word |
| [`conformance.md`](conformance.md) | ECC events come only from an injection or a fault |

## Open items

Each item needs a source or a design decision.

1. **A device read and APR flag 29.** The drawings show no gate, but the
   backplane wiring from MMCA to DPMB is not traced.
2. **The 32-bit mode of the HP ports.** If the bridge uses 32-bit beats,
   one word is two beats. This document assumes that both beats of a word
   are written together.
   [`mem-path-experiment.md`](mem-path-experiment.md), M2c, has the
   measurements of the 32-bit mode.
