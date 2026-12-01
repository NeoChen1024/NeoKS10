# Checkpoints

This document is the design of the checkpoints.

State (2026-12-01): `ks10-core-soft` and `ks10-core-uop` save and load
checkpoints, and each loads the checkpoints of the other. A run of the
model from a checkpoint of the model repeats the run that saved it
(decision 4)
([`emulator.md`](emulator.md), "Checkpoints", gives the file format).
Recipes, test items, the runs of segments, and the load into a core in
the simulation or on the board are not built. `ks10-core-soft` gets no
new functions until the core in the PL runs ITS
([`emulator.md`](emulator.md), "Design decisions", decision 29).

A checkpoint is the state of the machine at one instruction boundary. A
processor that loads it continues the run from that point. The run needs
no boot and no work before the point.

## Design decisions

1. 2026-11-29: the project gets checkpoints. The same checkpoints serve
   the software models, the simulation of the logic and the board.
   Reason: one state file lets each of them start a run in the middle of
   real work, without a boot.
2. 2026-11-29: `ks10-core-uop` starts at an instruction boundary from the
   state of `spec/state.toml` alone. The list needs no more registers.
   Reason: the test started a model at 11 points of the boot of ITS, from
   that state and random values in the other registers. At each point,
   the model runs as the original
   ([`microcode-model.md`](microcode-model.md), "Start at an instruction
   boundary").
3. 2026-11-29: a save makes a full copy of each disk and tape image.
   Reason: the copy is simple, and a load needs no other file. A base
   image with a file of changes needs less space, and is later work.
4. 2026-12-01: a checkpoint of `ks10-core-uop` also has the page table
   and the copy of the 1 ms flag (DPMC E3). They are the state of that
   implementation in `spec/state.toml`. `ks10-core-soft` gives 0 for
   them and ignores them on a load. A model that loads a checkpoint of
   `ks10-core-soft` clears its page table, as before. Since step R2c,
   each entry of `uop_page_table` has 14 bits: bit 13 VALID, 12
   WRITEABLE, 11 USER, 10–0 the page, as the port `PAGE_TABLE` of the
   core ([`pl-core.md`](pl-core.md), decision 33). Reasons:
   - In device time each microcycle adds to the time
     ([`time.md`](time.md)). Without the page table, the refills after a
     load take microcycles, and the ticks come at other instructions.
   - Without the copy, the loaded model can take a due tick one
     instruction earlier: its `START` word latches the 1 ms flag for the
     fetch (DPM6 E16), and the saved model has the latch of an earlier
     word.
   - A run from a checkpoint must repeat the run that saved it, so that
     the comparison of two models and the search for a fault work from
     any checkpoint ("Uses").

## Uses

| Use | What happens | Needs equal models |
|---|---|---|
| Statistics and benchmarks | A fast processor runs to the start point. The processor under study runs one segment from there and gives its counts | No |
| Comparison of two models | Two processors run the same segment. Their end states are compared | Yes |
| Co-simulation of the logic | The simulated core loads a checkpoint in the middle of real work and runs a short segment against its reference | Yes, core and reference |
| Tests on the board | The board loads a checkpoint through the register block of the core and runs a segment without a boot | Yes, for the end state |
| An error on the board | The fault is at instruction N. A software model makes a checkpoint shortly before N. The simulation continues from it with all signals visible | Yes |
| Design of the pipelined core | A performance model runs each segment. The results give an estimate for the full workload | No |
| Selection of segments | A model counts the instructions and the microcode addresses of each segment. The set with the best coverage becomes the test set | No |

The boot of ITS takes about 900 million microcycles on the model
([`microcode-model.md`](microcode-model.md), "Tests of the model",
`its_boot.rs`). The speed of a simulation of the logic for that length is not
known ([`unknowns.md`](unknowns.md)). Thus the tests of the logic start
from checkpoints.

Each segment starts from its own checkpoint. Thus the segments of one
long run are independent, and many host threads can run them at the same
time.

## Recipe and checkpoint

- A **recipe** is: the images of the start (by SHA-256), a record of the
  inputs from the boot (`--record`, [`emulator.md`](emulator.md)), and
  the instruction count of the point.
- A **checkpoint** is the result of the recipe: a file with the state.

The recipe is the source. The checkpoint is a product, as a build output
is. If the format of the state changes, the recipes make the checkpoints
again.

- Recipes are small. They can be in `tests/`.
- Checkpoints hold the software of the guest. They stay outside the
  repository (AGENTS.md, "Third-party material"). The recipe gives the
  SHA-256 that its checkpoint must have.
- A record needs a pace that can be repeated. `--pace normal` refuses
  `--record` ([`emulator.md`](emulator.md), "Time").

## Contents

A checkpoint has the state that each processor of this project has. It
also has the state of the microcode-level model that a run needs to
repeat the run that saved it (decision 4).

| Part | Contents |
|---|---|
| Header | The format version (3 since step R2b), the SHA-256 of `spec/state.toml`, the processor that made it, the state hash. Later: the recipe. A change of `spec/state.toml` changes the SHA-256, not the format version: the 14-bit entries of step R2c thus make a checkpoint of an earlier list fail to load, and its recipe makes it again |
| Processor | The accumulators of each block, PC, the flags, the paging registers, the PI and APR state, the timers, the one-proceed state. The time: the instruction count, `time_ns` and the MSEC counter with their remainders, the increment of `ucycle_ns`, the tick that is due, and the rate of `ks10-core-soft` ([`time.md`](time.md), "Records and checkpoints"). From the model also its page table and the copy of the 1 ms flag |
| Memory | Each word as 36 bits of data. A word whose check bits are not those of its data also has its correction code ([`memory-word.md`](memory-word.md)) |
| Devices | The state of each device model and of the console, and the list of events that are due |
| Media | A copy of each disk and tape image at the point, with its SHA-256 |
| Input | Later: the part of the record after the point |

The rows marked "later" are not in the built format. They need the
recipes, which do not exist yet.

Not in a checkpoint:

- The cache of the memory bridge. No processor of this project has the
  cache of the KS10 ([`pl-core.md`](pl-core.md), decision 29).
- The pager of `ks10-core-soft`. It clears its pager at each load. The
  model clears its page table at the load of a checkpoint of
  `ks10-core-soft`. The run fills them again.
- The internal state of the microcode (level C of
  [`conformance.md`](conformance.md)).
- The state of the front panel and of the watch registers.

The list of the processor state has one definition in `spec/state.toml`,
with a generator ([`state.md`](state.md)). The Rust code takes the list
from it. The C interface and the register map of the core will take
it from there too.

## Where a checkpoint is taken

- Only between two instructions.
- Preferably when no device has a transfer in progress. The device part
  is then small. A checkpoint at another point must hold the full state
  of the transfer.
- A disk image changes during a run. A checkpoint thus has a copy of
  each image of its point (decision 3).

## A test item

A test item or a benchmark item is:

| Field | Contents |
|---|---|
| Start | A recipe |
| Warm-up | A number of instructions before the measurement. The caches are empty after a load |
| Length | A number of instructions |
| End | The state hash at the end, and the set of fields that the hash covers |

- The length is a number of instructions, so each processor does the same
  work.
- The state hash has one definition in `spec/state.toml`. The fields that it leaves
  out for a comparison come from `spec/impldef.toml` through the
  generator, as the masks of the differential runs do (AGENTS.md).
- The slow environments need short items. Two sizes are useful: short
  items for the simulation of the logic, and long items for the software
  models and the board.

## Loading

| Processor | How |
|---|---|
| `ks10-core-soft` | It sets its state from the checkpoint (built) |
| `ks10-core-uop` | It sets the machine state, with the page table and the copy of the 1 ms flag of a checkpoint of the model, and puts the microcode at the NICOND dispatch, before the fetch of the next instruction (built; [`microcode-model.md`](microcode-model.md), "Start at an instruction boundary") |
| A core in the simulation | Through the C interface of the model and the same state list |
| A core on the board | Through the register block of the core ([`pl-core.md`](pl-core.md), "Registers"). The PS writes the memory directly |

## What a core in the PL must have

These are requirements for the register block of each core:

1. A path that loads and reads each item of the processor state. Speed is
   not important.
2. A counter of completed instructions.
3. A register "stop at count N". The core stops before the instruction
   with that count. This uses the stop of the watch registers
   ([`memory-word.md`](memory-word.md)).
4. A command that clears the cache, the page table and the cache
   directory. The first core has no cache of the KS10, and its page
   table has the port `PAGE_TABLE` (step R2c): the PS writes the 512
   entries.
5. For a record on the board: each input from the PS gets the device
   time of the stop ([`pl-core.md`](pl-core.md), decision 7, and
   "Determinism").
6. A path that loads and reads the time base: `TIME`, the MSEC counter,
   their remainders and the increments ([`pl-core.md`](pl-core.md),
   decision 36). A run from a checkpoint of the model repeats the saving
   run only if the core also takes the page table and the copy of the
   1 ms flag (decision 4). The page table has its port since step R2c.

With items 2 and 5, a run on the board has a record. A software model can
then repeat the run to any point.

## Two kinds of result

- **Counts only.** The end state is not compared. A small difference
  between two processors does not matter, because the next segment starts
  from its own checkpoint. Thus this kind needs no equal models. On
  2026-11-29, only `ks10-core-soft` and `ks10-core-uop` make and load
  checkpoints.
- **Comparison.** The end states must agree in the fields of the hash.
  Each difference that remains must be a case of
  [`impldef.md`](impldef.md). A difference that changes the flow of
  control (a trap that only one processor takes) makes the segment fail.

A segment that fails gives the interval of the fault. A second run of
that segment with a record at each instruction gives the instruction.

## Open items

1. **Compression of the memory part.** The file has no compression now
   ([`emulator.md`](emulator.md), "Checkpoints"). A compression crate
   would be a new dependency.
2. **The distance between checkpoints** of a long run, and the two item
   lengths.
3. **The copy of the 1 ms flag in the PL.** The core counts the device
   time of the model at each microcycle (step R2b), and the PS can load
   its page table (step R2c). Its register map has no port for the copy
   of the 1 ms flag (item 6 of "What a core in the PL must have").
4. **The same builds of ITS.** A recipe gives the same checkpoint on a
   second computer only if the build of the images can be repeated. The
   date that the build types into ITS must then be a fixed value.
