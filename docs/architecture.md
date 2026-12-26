# Architecture and plan

This document is the map of NeoKS10. It gives the parts, the reasons
for the division, the components, the target machine, the levels of
verification, the plan and an index of all the documents.

## Parts

The Zynq-7000 chip of the PYNQ-Z2 has two parts. The programmable logic
(PL) holds the processor. The processing system (PS) runs Linux and the
program `neoks10`, which supplies the memory and all the devices.

| Part | Where | Contents |
|---|---|---|
| Processor | PL | A pipelined PDP-10 of its own design that runs ITS ([`conformance.md`](conformance.md)). It runs ITS on the board ([`core.md`](core.md)) |
| Console | PS, software | A high-level model of the 8080 console: the console words, the boot, examine, deposit, halt and continue ([`console-interface.md`](console-interface.md)). It does not run the 8080 program, and it has no time base of its own. It reaches the processor through the console registers of the PS/PL interface |
| Main memory | PS DDR3 | 512 Ki words **[its]** (`TSYSM==512.`, machine `DB` of the ITS build), 8 bytes for each 36-bit word (4 MiB) |
| Memory bridge | PL | A write-through cache of 16 Ki words in block RAM, with lines of 8 words and 2 ways ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 11, and "Memory"). A write queue to the PS memory. The ECC of the KS10 memory controller ([`memory-word.md`](memory-word.md)) |
| Devices | PS, software | Disk (RH11, RP06), tape (RH11, TM03), terminal lines (DZ11), Chaosnet (CH11), IMP interface |
| Front panel | PL to HDMI | Lamps only. The PL makes the video signal. It has no switches and does not change the processor state ([`front-panel.md`](front-panel.md)) |
| Operation | PS, software | The operator console of `neoks10`: a command line, a configuration file, a control socket and scripts. Its escape character is Ctrl-]. The functions of the prompt `KS10>` of the 8080 program (`msg.m80`, `KSPRMT`) **[its]** are commands of the operator console |

The pipelined core runs ITS first: ITS paging and the ITS I/O
instructions. Its design keeps TOPS-10 and TOPS-20 possible ("Design
decisions", decision 4). The microcode-level model already runs the DEC
microcode, which these systems need
([`microcode-model.md`](microcode-model.md), "DEC microcode").

The software processor `ks10-core-soft` gives the behaviour of the ITS
microcode only (ITS paging and the ITS I/O instructions). It does not
run microcode. It is the reference of the pipelined core ("Design
decisions", decision 6). [`time.md`](time.md) gives the time base of the
microcode-level model: nanoseconds and the 4.1 MHz MSEC counter, with
fractional remainders.

An earlier core in the PL ran the ITS microcode on the KS10 data path. Its
work ended at step R2f. It is in
[`archive/ucode-core`](../archive/ucode-core/README.md), without
maintenance ("Design decisions", decision 3).

The PS maps the guest memory without the CPU cache. Thus the PS and the
PL see the same data without cache maintenance. On the board, `memprobe
consistency` wrote 1000341504 words in each direction and found 0
mismatches **[measured]** 2026-11-26
([`mem-path-experiment.md`](mem-path-experiment.md), "M1: full B9, loads
on the PS, and B7"). The cost is about 133 ns for each word that the PS
reads **[measured]** 2026-11-26, `memprobe ps-access`
([`mem-path-experiment.md`](mem-path-experiment.md), "B8: access of the
PS to the region").

## Reasons for the division

- **A 36-bit word does not fit a 32-bit ARM core well.** The PL has DSP
  slices and block RAM that fit a 36-bit data path. Thus the processor is
  the part that gets hardware.
- **Devices are slow and complex.** Software on the PS is sufficient for
  them. Software is easier to change and to test than logic.
- **The emulator is new code.** It does not use the code of SIMH or KLH10.
  It has its own command line, configuration file and disk image format.
  The other emulators are references for tests only.
- **A software processor makes the system usable without the PL.** The
  emulator has an interpreter for the full instruction set.
- **The real microcode decides questions about the processor.** A model of
  the KS10 data path runs the microcode of the ITS build. If
  `ks10-core-soft` and another source differ, this model gives the
  behaviour of the microcode.
- **The real console program decides questions about the console.** The
  system in daily use has a high-level console. A model of the 8080 that
  runs the DEC console program is for tests only, with the
  microcode-level model. It records the effects that the high-level
  console must give ([`console-interface.md`](console-interface.md)).

## Design decisions

1. 2026-11-29: systems other than ITS are not excluded. The reason: the
   KS10 data path runs any KS10 microcode, and the microcode-level model
   already runs the DEC microcode.
2. 2026-11-30: the design goal is the fastest KS10. No part reproduces
   the speed or the timing of a real KS10. The reason: a copy of the
   speed or the timing of a KS10 adds logic to the core and detail to
   the model, and it has no value for this goal. The model can change a
   function to its simplest definition, each change as a dated decision ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 28).
   This applies where the hardware is undefined, an estimate or an
   unknown. It also applies where no supported microcode and no
   applicable diagnostic can see a difference.
3. 2026-12-24: the core in the PL is a pipelined core of its own design.
   The work on the core with the KS10 data path ends at step R2f, and its
   files are in [`archive/ucode-core`](../archive/ucode-core/README.md).
   Steps R3 to R5 of its plan are not done. The reasons:
   - It is slow by its structure. The estimate is 3.0 million
     instructions in each second with 3 clocks for each microcycle, and
     4.3 million with 2 clocks **[estimate]**
     ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Microcycle",
     "Speed"). The builds with 2 clocks miss timing. Both estimates are
     below the goal of 4.5 MIPS ("Plan").
   - The microcycles set most of that time, not the memory. An
     instruction takes about 10 microcycles.
   - The core must agree with the model at each microcycle. Much of that
     work is on behaviour that no program can see. The pipelined core
     does not have this behaviour.
   - `ks10-core-uop` already gives an exact machine to compare with. A
     second one in logic is not necessary.
4. 2026-12-24: the pipelined core runs ITS first. TOPS-10 and TOPS-20 stay
   possible. The functions that differ between ITS and the DEC systems
   are in parts with a clear boundary: paging and the page fail word, the
   privileged I/O instructions and the process tables. No other part
   assumes ITS. Thus a later step can add the DEC form without a new
   pipeline. For the DEC systems, `ks10-core-uop` with a DEC microcode is
   the reference, because `ks10-core-soft` has only the ITS form.
5. 2026-12-24: the pipelined core does not need all the instructions in
   logic. At an instruction that it does not have, the core stops before
   the instruction. The PS runs the instruction with `ks10-core-soft` on
   the state of the core, and writes the result back. The reason: ITS can
   run on the core early, with the frequent instructions in logic. Later
   steps move more instructions into the logic. EXTEND is an example of a
   rare instruction. Floating point is not: it gets a unit in the logic
   ([`core.md`](core.md), "Points decided", 2).
6. 2026-12-24: `ks10-core-soft` is the reference of the pipelined core, at
   each instruction ([`conformance.md`](conformance.md), "Comparisons").
   It gets the functions that this comparison needs. `ks10-core-uop`
   stays as the executable form of the microcode, for questions between
   sources. It gets only corrections.

## Components

| Component | Path | Function |
|---|---|---|
| Instruction table | `spec/instructions.toml` | One definition of each instruction. Decoders, documents and coverage lists come from it ([`instructions.md`](instructions.md)) |
| Device register table | `spec/devices.toml` | One definition of each I/O device register ([`devices.md`](devices.md)) |
| Register map | `spec/regmap.toml` | One definition of the PS/PL interface. Now it has only the block of the memory path test. A SystemVerilog package and Rust constants come from it ([`regmap.md`](regmap.md)) |
| Checkpoint state | `spec/state.toml` | The list of the processor state of a checkpoint ([`state.md`](state.md), [`checkpoint.md`](checkpoint.md)) |
| Check bits | `spec/ecc.toml` | The check bits of the KS10 memory controller, for Rust and SystemVerilog ([`memory-word.md`](memory-word.md)) |
| Implementation differences | `spec/impldef.toml` | One case for each behaviour in which the implementations differ, with the choice of each core ([`impldef.md`](impldef.md)) |
| Microcode assembler | `spec/micro.py` | Assembles the ITS microcode. The model tables come from its output |
| Word and tables | `emu/pdp10` | The 36-bit word type, the instruction tables and the implementation differences, from `spec/` |
| Machine | `emu/ks10-machine` | The machine around the processor: memory, ECC, Unibus adapters, devices, the console words and the boot commands, debug stops, the checkpoint state, and the disk and tape image formats ([`machine.md`](machine.md)) |
| Software processor | `emu/ks10-core-soft` | The interpreter of the full instruction set ([`emulator.md`](emulator.md), "Processor model") |
| Microcode-level model | `emu/ks10-core-uop` | The data path and the assembled ITS microcode, or a DEC microcode that the console loads ([`microcode-model.md`](microcode-model.md)) |
| CSL board model | `emu/ks10-csl` | For tests only: a model of the CSL board that runs the DEC console program. With `ks10-core-uop`, it boots ITS from the disk to `IN OPERATION` ([`csl-model.md`](csl-model.md)) |
| PL access | `emu/plio` | The access of the PS to the PL on Linux: the register window, the reserved memory region and the width of the HP ports |
| Performance model | `emu/ks10-perf` | The clocks for each instruction of candidate pipelines, on a workload of `ks10-core-soft` ([`perf-model.md`](perf-model.md)) |
| Pipelined core | `rtl/core/`, `fpga/core/`, `emu/ks10-core-pl` | A PDP-10 of its own design that runs ITS, its Vivado build, and its driver on the PS. It follows levels A and B of [`conformance.md`](conformance.md) ([`core.md`](core.md)) |
| Comparison of the core | `emu/ks10-cosim`, `tb/core/` | Random programs on the core in Verilator, with `ks10-core-soft` as the reference |
| Emulator program | `emu/neoks10` | Configuration, operator console, control socket, scripts, the host side of the devices and the creation of new images ([`emulator.md`](emulator.md)) |
| Memory bridge | `rtl/core/pdp10_mem.sv` | The cache, the write queue and the AXI master to the PS memory ([`core.md`](core.md), "Step P5") |
| Panel | `spec/panel.toml`, `rtl/panel/`, `emu/ks10-panel`, `emu/neoks10-panel` | The lamps, the panel on HDMI, and the panel on the screen of a host ([`front-panel.md`](front-panel.md)) |
| Microcode core | `archive/ucode-core/` | The archived core with the KS10 data path, without maintenance ([`README.md`](../archive/ucode-core/README.md)) |
| Ended experiments | `archive/memprobe/`, `archive/core-path/` | The test of the memory path and the timing experiment of the pipelined core, without maintenance ([`mem-path-experiment.md`](mem-path-experiment.md); [`core.md`](core.md), "The timing experiment") |
| Differential tests | `emu/ks10-core-soft/tests/oracle.rs`, `oracle/` | Rust tests that run random single instructions on `ks10-core-soft` and on SIMH `pdp10-ks` and KLH10, and compare the results. `oracle/` has the pinned commits and the trace patches ([`verification.md`](verification.md), "Differential runs") |
| Test tools | `tb/` | Verilator co-simulation, mutation, SymbiYosys proofs and the cache model |

## Target

The microcode-level model follows one configuration of the machine:

- **The microcode** is that of the ITS build, `KSHACK; MCR 262`
  ([`microcode-model.md`](microcode-model.md)). The DEC microcodes V117,
  V123 and V130 also run on the model. They test the data path with the
  DEC diagnostics and do not define the behaviour of the target.
- **The data path** follows the drawings of MP00540 (KS10 maintenance
  schematics, March 1981). MP00540 has two print sets of each board.
  Each citation in the code and the documents gives the revision of its
  sheet. [`data-path.md`](data-path.md), "Drawings and revisions",
  gives the index of the revisions and the set that the readings use.
- **Behaviour outside the PRM and the DEC diagnostics** is
  implementation-defined ([`conformance.md`](conformance.md), "The
  behaviour of the KS10"). For the microcode-level model, this project
  selects the behaviour of this configuration. The cases are in
  [`impldef.md`](impldef.md).

## Verification

Each level is examined against the level above it. The definition of
each comparison is in [`conformance.md`](conformance.md), "Comparisons".

1. **External references**: the sources of [`AGENTS.md`](../AGENTS.md),
   "Sources of truth", and ITS itself, which must boot and build itself.
2. **`ks10-core-uop`**: the executable form of the microcode. It decides
   questions between the sources.
3. **`ks10-core-soft`**: the reference of the pipelined core, at each
   instruction.
4. **The two models**: compared at each instruction. The differences are
   in [`impldef.md`](impldef.md).
5. **The console**: the high-level console against the DEC console
   program ([`console-interface.md`](console-interface.md),
   "Comparison").

The tests, the differential runs and the diagnostics, with the current
result of each, are in [`verification.md`](verification.md).
[`AGENTS.md`](../AGENTS.md), "Build and verification", gives when each
test runs.

## Plan

| Step | Result | State |
|---|---|---|
| 0 | A reference emulator builds and boots ITS on a host computer. This gives known-good disk images and traces | Done |
| 1 | The Rust emulator with the software processor passes the diagnostics and boots ITS on a host computer | Done ([`emulator.md`](emulator.md)) |
| 2 | The same emulator runs on the PS of the board | Done with step P6: `neoks10` runs on the PS with the core in the PL. With the software processor, it ran on the board up to the prompt of DSKDMP |
| 3 | Measurements of the PS/PL memory path | Ended. Part B is measured, and Part A for the ITS boot. The PL cache is decided. Part C is not done ([`mem-path-experiment.md`](mem-path-experiment.md)) |
| 4a | The microcode-level model | Done. It boots ITS to a login. With the DEC microcode, it boots TOPS-10 7.04 to "Why reload:" ([`microcode-model.md`](microcode-model.md)) |
| 4b | The core with the KS10 data path, which agrees with the model in co-simulation | Ended at step R2f and archived ("Design decisions", decision 3). It passes its co-simulation, and the DEC diagnostics of its board sessions |
| 5 | The pipelined core runs ITS on the board, with the devices on the PS ("Steps of the pipelined core") | Done with step P6 ([`core.md`](core.md)). Step P7 made it faster |
| 6 | Chaosnet, then the IMP interface with TCP/IP, then the front panel on HDMI | Done. Chaosnet and TCP/IP work ([`emulator.md`](emulator.md), "Chaosnet", "TCP/IP"). The front panel works on HDMI and in a window on the host ([`front-panel.md`](front-panel.md)) |

Goals for the speed (not measurements):

- The core is as fast as its design permits ("Design decisions",
  decision 2).
- The pipelined core runs at more than 4.5 MIPS on a workload of this
  project, for example an assembly of a fixed source with MIDAS under
  ITS. 4.5 MIPS is the figure of the English Wikipedia article "Foonly"
  for the Foonly F1 (revision 1373290044, read 2026-11-28). The article
  names no benchmark.
- Under consideration as the long-term goal: an in-order core that starts
  two instructions in each clock. [`dual-issue.md`](dual-issue.md) gives 6 to
  15 % more speed than the same core with one instruction, for the kind of the
  second lane **[estimate]**.

### Steps of the pipelined core

| Step | Result | Check |
|---|---|---|
| P1 | Done ([`perf-model.md`](perf-model.md)). A performance model in software. It reads traces of `ks10-core-soft`: the instruction mix, the dependencies and the memory references. It gives the clocks for each instruction of each candidate pipeline | The mix agrees with the counts of the emulator. The memory references agree with Part A of [`mem-path-experiment.md`](mem-path-experiment.md) |
| P2 | Done ([`core.md`](core.md)). The design document: the pipeline, the instruction record, the stop for the PS (decision 5), the register block, the boundary of the DEC form (decision 4), and the time | The open cases of [`impldef.md`](impldef.md) have a choice for this core |
| P3 | Done ([`core.md`](core.md), "What is built"). The integer and floating point instructions on a memory of the testbench, without paging | The record of each instruction against `ks10-core-soft`; the first DEC diagnostics |
| P4 | Done ([`core.md`](core.md), "Step P4"). Paging, traps, interrupts and the I/O instructions with the devices on the PS | The same comparison in the ITS boot; the DEC diagnostics |
| P5 | Done ([`core.md`](core.md), "Step P5"). The memory bridge: the cache, the write queue and the AXI master | Co-simulation with an AXI model of random latency; a proof of the order; the timing report |
| P6 | Done ([`core.md`](core.md), "Step P6"). `neoks10` with the core in the PL | The ITS boot on the board; a replay on `ks10-core-soft` |
| P7 | Done ([`core.md`](core.md), "Step P7"). Fewer stalls: the table of targets, the return addresses, the words for D and the clears of the page table. The second lane is set aside ([`dual-issue.md`](dual-issue.md)) | The speed on the board |

The core stops at an instruction count, and the events of the devices come only at
such a stop. So the same input gives the same run on the core and on
`ks10-core-soft` ([`core.md`](core.md), "The time").

## Documents

**Design.** Each document gives the design of one part and its
decisions.

| Document | Contents |
|---|---|
| [`architecture.md`](architecture.md) | This map: parts, design decisions, components, target, verification, plan |
| [`conformance.md`](conformance.md) | The contract of each core: levels A, B and C, and the comparisons |
| [`emulator.md`](emulator.md) | The program `neoks10` and the Rust workspace: time, the operator console, the control RAM, debug stops, checkpoints, scripts, the DZ11 lines |
| [`machine.md`](machine.md) | The machine around the processor (`emu/ks10-machine`): the configuration, the Unibus devices, the 8080 console, the device model, the image formats |
| [`microcode-model.md`](microcode-model.md) | The microcode-level model `ks10-core-uop`: the microcode of the ITS build, the DEC microcodes, the model and its tests |
| [`core.md`](core.md) | The pipelined core: its design, the steps and their results |
| [`perf-model.md`](perf-model.md) | The performance model of the pipelined core: the method, the instruction mix and the candidates |
| [`memory-word.md`](memory-word.md) | The storage word in the PS memory, the ECC of the KS10 and the watch registers |
| [`checkpoint.md`](checkpoint.md) | Checkpoints: contents, loading, test items |
| [`front-panel.md`](front-panel.md) | The front panel: the lamps, the drawing model, the samples, the host program and HDMI |
| [`console-interface.md`](console-interface.md) | The effects of the high-level console, against the DEC 8080 program, and the plan of their comparison |
| [`csl-model.md`](csl-model.md) | The model of the CSL board (`emu/ks10-csl`), for tests only: the 8080 program, the model, the results |

**Proposals.** These documents are partly decided.

| Document | Contents |
|---|---|
| [`time.md`](time.md) | One time base in nanoseconds for all the cores |
| [`dual-issue.md`](dual-issue.md) | Two instructions in each clock in the pipelined core: the measurements, the cost, the steps and the points to decide |
| [`unified-core.md`](unified-core.md) | One processor in software: the microcode-level model with a fast path. Set aside on 2026-12-24 |

**Reference and record.**

| Document | Contents |
|---|---|
| [`data-path.md`](data-path.md) | The KS10 data path: what each microword field does, from the field definitions and MP00540 |
| [`csl-registers.md`](csl-registers.md) | The registers and the wiring of the CSL board, from MP00540 |
| [`verification.md`](verification.md) | How each part is tested: the reference implementations, the tests, the differential runs, the DEC diagnostics, and the current result of each |
| [`mem-path-experiment.md`](mem-path-experiment.md) | The plan and the results of the PS/PL memory path experiment. The data files are in `docs/data/` |

**Lists.**

| Document | Contents |
|---|---|
| [`discrepancies.md`](discrepancies.md) | Cases in which two sources disagree, and the source that the project uses |
| [`unknowns.md`](unknowns.md) | Values that no source gives yet |

**Generated.** `make gen` writes these documents from their sources.

| Document | Source |
|---|---|
| [`instructions.md`](instructions.md) | `spec/instructions.toml` |
| [`devices.md`](devices.md) | `spec/devices.toml` |
| [`regmap.md`](regmap.md) | `spec/regmap.toml` |
| [`impldef.md`](impldef.md) | `spec/impldef.toml` |
| [`state.md`](state.md) | `spec/state.toml` |
| [`console.md`](console.md) | The command table of `emu/neoks10` |

**Archive.** [`archive/ucode-core`](../archive/ucode-core/README.md) has
the core with the KS10 data path, with its design (`pl-core.md`) and its
results (`pl-core-results.md`). Many comments and documents cite decisions
of `pl-core.md`: those decisions also define the model.

**Rules.** [`AGENTS.md`](../AGENTS.md) gives the rules for work in this
repository. [`README.md`](../README.md) is the entry for visitors.
