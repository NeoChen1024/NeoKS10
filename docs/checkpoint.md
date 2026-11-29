# Checkpoints

This document is the design of the checkpoints. Both processors in
software have them ([`emulator.md`](emulator.md), "Checkpoints"). The
other parts are later work.

A checkpoint is the state of the machine at one instruction boundary. A
processor that loads it continues the run from that point. The run needs
no boot and no work before the point.

## Design decision

Design decision 2026-11-29: the project gets checkpoints, and this
document records the main points of their design. The same checkpoints serve the
software models, the simulation of the logic, and the board.

## Uses

| Use | What happens | Needs equal models |
|---|---|---|
| Statistics and benchmarks | A fast processor runs to the start point. The processor under study runs one segment from there and gives its counts | No |
| Comparison of two models | Two processors run the same segment. Their end states are compared | Yes |
| Co-simulation of the logic | The simulated core loads a checkpoint in the middle of real work and runs a short segment against its reference | Yes, core and reference |
| Tests on the board | The board loads a checkpoint through the console registers and runs a segment without a boot | Yes, for the end state |
| An error on the board | The fault is at instruction N. A software model makes a checkpoint shortly before N. The simulation continues from it with all signals visible | Yes |
| Design of the pipelined core | A performance model runs each segment. The results give an estimate for the full workload | No |
| Selection of segments | A model counts the instructions and the microcode addresses of each segment. The set with the best coverage becomes the test set | No |

The simulation of the logic is too slow for a boot of ITS. Without
checkpoints it reaches only the first instructions of a run.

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
has no state of one implementation.

| Part | Contents |
|---|---|
| Header | The format version, the hash of the `spec/` list of the state, the recipe |
| Processor | The accumulators of each block, PC, the flags, the paging registers, the PI and APR state, the timers, the one-proceed state |
| Memory | Each word as 36 bits of data. A word whose check bits are not those of its data also has its correction code ([`memory-word.md`](memory-word.md)) |
| Devices | The state of each device model and of the console, and the list of events that are due |
| Media | A copy of each disk and tape image at the point, with its SHA-256 |
| Input | The part of the record after the point |

Not in a checkpoint:

- The cache of the memory bridge, the page table of the pager, and the
  cache directory of the KS10. A processor that loads a checkpoint clears
  them. The run fills them again.
- The internal state of the microcode (level C of
  [`conformance.md`](conformance.md)).
- The state of the front panel and of the watch registers.

The list of the processor state has one definition in `spec/state.toml`,
with a generator ([`state.md`](state.md)). The Rust code takes the list
from it. The C interface and the register map of the console will take
it from there too.

## Where a checkpoint is taken

- Only between two instructions.
- Preferably when no device has a transfer in progress. The device part
  is then small. A checkpoint at another point must hold the full state
  of the transfer.
- A disk image changes during a run. A checkpoint thus has a copy of
  each image of its point (open item 3).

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
| `ks10-core-uop` | It sets the machine state, and puts the microcode at the NICOND dispatch, before the fetch of the next instruction (built; [`microcode-model.md`](microcode-model.md), "Start at an instruction boundary") |
| A core in the simulation | Through the C interface of the model and the same state list |
| A core on the board | Through the console registers. The PS writes the memory directly |

## What a core in the PL must have

These are requirements for the console interface of each core:

1. A path that loads and reads each item of the processor state. Speed is
   not important.
2. A counter of completed instructions.
3. A register "stop at count N". The core stops before the instruction
   with that count. This uses the stop of the watch registers
   ([`memory-word.md`](memory-word.md)).
4. A command that clears the cache, the page table and the cache
   directory.
5. For a record on the board: each input from the PS gets the count of
   the instruction counter, as on the host.

With items 2 and 5, a run on the board has a record. A software model can
then repeat the run to any point.

## Two kinds of result

- **Counts only.** The end state is not compared. A small difference
  between two processors does not matter, because the next segment starts
  from its own checkpoint. This kind works today for each pair of
  processors.
- **Comparison.** The end states must agree in the fields of the hash.
  Each difference that remains must be a case of
  [`impldef.md`](impldef.md). A difference that changes the flow of
  control (a trap that only one processor takes) makes the segment fail.

A segment that fails gives the interval of the fault. A second run of
that segment with a record at each instruction gives the instruction.

## Effects on other documents

This document changes nothing else. These changes follow from it:

| Where | Change |
|---|---|
| [`emulator.md`](emulator.md) | The item format |
| [`csl-registers.md`](csl-registers.md) and `spec/regmap.*` | The load and read path, the instruction counter, the stop register |
| [`architecture.md`](architecture.md) | Checkpoints in the plan, before the logic of the first core |
| AGENTS.md | Where recipes and checkpoints are kept; the test rows that use items |
| [`mem-path-experiment.md`](mem-path-experiment.md) | Part A can take its traces from items |

## Open items

1. **The start of `ks10-core-uop` at an instruction boundary.** Answered
   2026-11-29: at 11 points of the boot of ITS, a model that starts from
   the state with random values in the other registers runs as the
   original ([`microcode-model.md`](microcode-model.md), "Start at an
   instruction boundary"). The state list needs no more registers.
2. **Compression of the memory part.** The file has no compression now
   ([`emulator.md`](emulator.md), "Checkpoints"). A compression crate
   would be a new dependency.
3. **Disk images at a point.** Decided 2026-11-29: a full copy at each
   save. A base image with a file of changes needs less space, and is
   later work.
4. **The distance between checkpoints** of a long run, and the two item
   lengths.
5. **The instruction counter in the PL.** It must count as the software
   models count, also at an interrupt, a trap and a page failure
   ([`emulator.md`](emulator.md) gives the rule of the models).
6. **The same builds of ITS.** A recipe gives the same checkpoint on a
   second computer only if the build of the images can be repeated. The
   date that the build types into ITS must then be a fixed value.
