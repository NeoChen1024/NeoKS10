# The memory word, ECC and watch registers

This document is a design. No part of it is built, and it contains no
measurement of its own. It gives:

- the use of the 64 bits that hold one 36-bit word in the PS memory;
- error detection and correction (ECC) on the path between the PL and the
  PS memory;
- watch registers: address comparators for the operator.

## Design decisions

Decided on 2026-11-28:

1. The spare bits of the 64-bit word hold check bits for ECC.
2. The watch function uses registers with comparators in the processor.
   It does not use a tag bit in each memory word. The reason is lower
   complexity.
3. The watch function is for the operator. The guest cannot see it.

## What the KS10 has

- The KS10 memory has ECC. The memory status register has the fields
  "ECC enabled", "ECC bits" (7 bits), "uncorrectable error", "error
  held", an error address, "force check bits" (7 bits: CP, C40, C20, C10,
  C04, C02, C01) and "disable error correction" **[its]** (`ksdefs.194`)
  **[manual]** (EK-OKS10-TM-002 figure 5-30). The table is in
  [`devices.md`](devices.md), device "Memory controller".
- Today the emulator has no check bits. The error fields of the status
  register are 0, and the force check bits have no effect
  ([`emulator.md`](emulator.md), "Unibus devices").
- The KS10 has no address break. ITS has this function (the MAR) on the
  KA10 and the KL10 only: the ITS source assembles it out for the KS10
  **[its]** (`src/system/its.1652`, the comments "KS10 HAS NO MAR" and
  "KS10 doesn't have a MAR and it never will").

## The 64-bit word

| Bits | Name | Contents |
|---|---|---|
| 35:0 | DATA | The 36-bit word. Bit 35 of this table is bit 0 of the DEC numbers |
| 42:36 | CHECK | 7 check bits for DATA. Valid only if V is 1 |
| 62:43 | | Reserved. Must be 0 |
| 63 | V | 1: CHECK is valid. 0: the word is a raw word |

A raw word has 0 in all bits 63:36. Thus each word of a disk image is a
raw word ([`emulator.md`](emulator.md), "Image formats in step 0"), and a
`pread` from an image into the guest memory needs no conversion.

### Who writes which form

| Writer | Form |
|---|---|
| The PL (the write queue of the memory bridge) | V = 1, with check bits |
| The device models on the PS (`pread` into the memory, DMA) | Raw |
| The operator console (`mem deposit`) | Raw |
| The software processors (`ks10-core-soft`, `ks10-core-uop`) | Raw |

### Rules for a reader

- If V is 0, bits 62:36 must be 0. If they are not, the word has a format
  error. The PL counts it and gives the data as it is.
- If V is 1, the reader checks CHECK against DATA.
- The reserved bits are not for other uses without a change of this
  document.

A format error does not come from a bit that changed in the memory. It
comes from a write that is not a word: a wrong address, a write of other
data, or one half of a word. It is thus a sign of a design error.

### The PS side

All PS code reads and writes the guest memory through one module (the
module that AGENTS.md permits for `unsafe`). That module has the only
knowledge of the format on the PS:

- A read gives DATA only.
- A write stores a raw word.
- A transfer from the memory to a file (a disk write, a tape write, a
  checkpoint) goes through a buffer, and the buffer has DATA only. A
  direct `pwrite` from the memory would put check bits into the image.
- A transfer from a file to the memory stays a direct `pread`.

**[estimate]** The buffer does not limit the speed. Basis: a read of one
word of the region by the PS takes about 133 ns
([`mem-path-experiment.md`](mem-path-experiment.md), B8), and a mask of
data that is in the CPU cache costs much less than that.

## The code

- The code is a single-error-correcting, double-error-detecting code for
  36 data bits. It needs 7 check bits: 6 bits locate one wrong bit among
  36 + 6 positions (2^6 = 64 is more than 43), and 1 bit is the parity of
  all.
- The KS10 also has 7 check bits (above). Its assignment of data bits to
  check bits is not known in this project yet ("Open items").
- `spec/` gets the one definition of the code. A generator writes the
  SystemVerilog and the Rust from it. This document does not give the
  matrix.

## Errors

An error must not stay silent. Each event goes to three places:

| Event | Guest (memory status register) | Operator | Test mode |
|---|---|---|---|
| One wrong bit, V = 1 | As the KS10 reports a corrected error | Counter, and a latch of the address and the syndrome | Failure |
| Two wrong bits, V = 1 | As the KS10 reports an uncorrectable error | Counter and latch | Failure |
| Format error, V = 0 | Nothing | Counter and latch | Failure |

- The PL corrects one wrong bit, gives the corrected data to the
  processor, and writes the corrected word back.
- The fields of the memory status register follow the KS10 documents.
  This document does not define them again.
- "Test mode" is each automatic test and each replay. There, an event
  that the test did not inject is an error of the design or of the
  hardware. In daily use, the system corrects and reports, as a KS10 does.
- The operator part is in `spec/regmap.*`: the counters, the latch and a
  bit that clears them.

### Injection of errors

- The operator can change bits of a stored word and keep V and CHECK. The
  next read of the word by the PL then gives an event.
- The guest can use the force check bits and the disable bit of the
  memory status register, as on a KS10. How the KS10 applies the forced
  bits is in the KS10 documents ("Open items").

Thus the error paths of ITS can be tested with the events of a real
machine.

### Scrub

When the PL reads a raw word, it can write the word back with check bits.
The memory then gets check bits as the processor uses it. This costs
writes on the path. It is a parameter of the memory bridge, and the
experiment decides its value ("Effects on other documents").

## The PL side

- The decoder is on the path of a cache refill. The encoder is at the
  write queue.
- The cache holds DATA only: 36 bits, the width of a block RAM of the
  7 series (UG473). The check bits do not go into the cache.
- **[estimate]** The decoder adds one register stage to a refill. Basis:
  the code is some levels of XOR over 43 bits. For comparison, the median
  of a 1-beat read is 19 cycles at 100 MHz
  ([`mem-path-experiment.md`](mem-path-experiment.md), M1).
- The ECC covers the PS memory and the AXI path. It does not cover the
  cache, the write queue before the encoder, or the processor.

The software processors have no check bits. With them, the memory status
register stays as it is today.

## Watch registers

A watch register stops the processor when the processor uses a selected
memory address. It is a tool for the operator.

### Registers

The processor has N watch registers. `CAPS` of the register map gives N.
Each register has:

| Field | Contents |
|---|---|
| ADDRESS | A memory address |
| MASK | The address bits that the comparison ignores. It gives a range that is a power of 2 |
| FETCH, READ, WRITE | The kinds of access that match |
| ENABLE | The register is in use |

The comparators are on the address path of the processor, before the
cache. Thus a cache hit matches as a cache miss does.

### A match

- The instruction that made the access completes. The processor then
  stops before the next instruction.
- A hit register gives: the watch register, the address, the kind of
  access, and the PC of the instruction.
- The PL sends an interrupt to the PS. The operator console shows the
  stop, as for `cpu halt`.
- The guest sees no effect: no page failure, no flag, no interrupt, and
  no time. The count of instructions does not move while the processor is
  stopped ([`emulator.md`](emulator.md), "Scripts").
- A watch register does not change a recorded run. A replay with watch
  registers gives the same guest state as one without.

### Limits

- An accumulator is not memory. A reference to the addresses 0 to 17 does
  not match.
- The comparators see the accesses of the processor only. A device model
  on the PS writes the memory directly ("Open items").
- This is not the MAR of ITS. A function that the guest can see is a
  change of the machine, and it needs its own entry in
  [`conformance.md`](conformance.md).

### The same function in software

`ks10-core-soft` and `ks10-core-uop` get the same watch function, so that
the operator console has one set of commands for each processor. The
commands and the fields have one definition, with the register map.

## Effects on other documents

This document changes nothing else. These changes follow from it:

| Where | Change |
|---|---|
| `spec/` | A new table for the word format and the code, with a generator and tests |
| `spec/regmap.*` | Error counters, the error latch, the watch registers, the hit register, `CAPS` bits |
| [`mem-path-experiment.md`](mem-path-experiment.md) | Repeat B9 with ECC. Measure B4 and B5 with scrub on and off. Measure the buffer of the PS side in B8 |
| [`emulator.md`](emulator.md) | The memory module of the PS, the buffer for transfers to files, the `watch` commands, the injection command, the memory status register with events |
| [`devices.md`](devices.md) | The behaviour of the force check bits and the disable bit |
| [`conformance.md`](conformance.md) | State that ECC events come only from an injection or a fault, and that the watch function is outside the levels |
| [`architecture.md`](architecture.md) | A link to this document in the row "Memory bridge" |

## Open items

Each item needs a source or a design decision.

1. **The code of the KS10.** Which data bits each of CP, C40, C20, C10,
   C04, C02 and C01 covers, and what the "ECC bits" field shows after an
   error. The memory controller drawings can give this. If they do, the
   project can use the same code, and the status register then shows the
   values of a real machine. If they do not, the code is one of this
   project.
2. **The force check bits.** When the KS10 applies them (to the next
   write, or to each write while they are set), and what the disable bit
   does to a read.
3. **A check on the PS side.** The PS can also check a word with V = 1
   when it reads the word, and correct its copy. Without this, a device
   model can write a wrong bit to a disk image. With it, each PS read
   costs more. A measurement in B8 can decide.
4. **Scrub.** On, off, or only while the write queue is empty.
5. **The number of watch registers.** **[estimate]** 4 are sufficient for
   work at the console. There is no measurement for this.
6. **Physical or virtual addresses.** A physical address is simple and
   has one meaning. A virtual address is what a person who examines an
   ITS job has, but it needs the context (executive or user, and which
   user). The first version can have physical addresses only.
7. **Writes of the device models.** The comparators do not see them. The
   device models can do the same comparison in software. A disk transfer
   that changes a watched word is a frequent case in a search for an
   error.
8. **The 32-bit mode of the HP ports.** If the bridge uses 32-bit beats,
   one word is two beats. This document assumes that both beats of a word
   are written together.
   [`mem-path-experiment.md`](mem-path-experiment.md), M2c, has the
   measurements of the 32-bit mode.
