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
| Processor | PL | The KS10 data path. It runs the microcode of the ITS build. Later, a second core: a pipelined PDP-10 of its own design ([`conformance.md`](conformance.md)) |
| Console | PS, software | A high-level model of the 8080 console: the console words, the boot, examine, deposit, halt and continue ([`console-interface.md`](console-interface.md)). It does not run the 8080 program, and it has no time base of its own. It reaches the processor through the console registers of the PS/PL interface |
| Main memory | PS DDR3 | 512 Ki words **[its]** (`TSYSM==512.`, machine `DB` of the ITS build), 8 bytes for each 36-bit word (4 MiB) |
| Memory bridge | PL | A write-through cache of 16 Ki words in block RAM, with lines of 8 words and 2 ways ([`pl-core.md`](pl-core.md), decision 11, and "Memory"). A write queue to the PS memory. The ECC of the KS10 memory controller ([`memory-word.md`](memory-word.md)) |
| Devices | PS, software | Disk (RH11, RP06), tape (RH11, TM03), terminal lines (DZ11), Chaosnet (CH11), IMP interface |
| Front panel | PL to HDMI | Lamps only. The PL makes the video signal. It has no switches and does not change the processor state |
| Operation | PS, software | The operator console of `neoks10`: a command line, a configuration file, a control socket and scripts. Its escape character is Ctrl-]. The functions of the prompt `KS10>` of the 8080 program (`msg.m80`, `KSPRMT`) **[its]** are commands of the operator console |

The first core runs the ITS microcode: ITS paging and the ITS I/O
instructions. Systems other than ITS are not excluded ("Design
decisions", decision 1). The microcode-level model already runs the DEC
microcode, which TOPS-10 and TOPS-20 need
([`microcode-model.md`](microcode-model.md), "DEC microcode").

The software processor `ks10-core-soft` gives the behaviour of the ITS
microcode only (ITS paging and the ITS I/O instructions). It does not
run microcode. It gets no new functions until the core in the PL runs
ITS. [`emulator.md`](emulator.md), "Design decisions", decision 29,
gives this decision of 2026-11-29. [`unified-core.md`](unified-core.md) proposes to replace
`ks10-core-soft` by a fast path of the microcode-level model.
[`time.md`](time.md) gives the time base of the microcode-level model
and the core in the PL since step R2b: nanoseconds and the 4.1 MHz MSEC
counter, with fractional remainders.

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
- **The real microcode is the reference of the first core.** A model of
  the KS10 data path runs the microcode of the ITS build. The logic of the
  first core is compared with this model.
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
   the model, and it has no value for this goal. The model and the first
   core can change a function together to its simplest definition, each
   change as a dated decision ([`pl-core.md`](pl-core.md), decision 28).
   This applies where the hardware is undefined, an estimate or an
   unknown. It also applies where no supported microcode and no
   applicable diagnostic can see a difference.

## Components

| Component | Path | Function |
|---|---|---|
| Instruction table | `spec/instructions.toml` | One definition of each instruction. Decoders, documents and coverage lists come from it ([`instructions.md`](instructions.md)) |
| Device register table | `spec/devices.toml` | One definition of each I/O device register ([`devices.md`](devices.md)) |
| Register map | `spec/regmap.toml` | One definition of the PS/PL interface. A SystemVerilog package and Rust constants come from it ([`regmap.md`](regmap.md)) |
| C interface table | `spec/capi.toml` | One definition of the C interface of the microcode-level model. A C header and the Rust declarations come from it |
| Checkpoint state | `spec/state.toml` | The list of the processor state of a checkpoint ([`state.md`](state.md), [`checkpoint.md`](checkpoint.md)) |
| Check bits | `spec/ecc.toml` | The check bits of the KS10 memory controller, for Rust and SystemVerilog ([`memory-word.md`](memory-word.md)) |
| Implementation differences | `spec/impldef.toml` | One case for each behaviour in which the implementations differ, with the choice of each core ([`impldef.md`](impldef.md)) |
| Microcode assembler | `spec/micro.py` | Assembles the ITS microcode. The model tables and the control RAM files of the core come from its output |
| Word and tables | `emu/pdp10` | The 36-bit word type, the instruction tables and the implementation differences, from `spec/` |
| Machine | `emu/ks10-machine` | The machine around the processor: memory, ECC, Unibus adapters, devices, the console words and the boot commands, debug stops, the checkpoint state, and the disk and tape image formats ([`machine.md`](machine.md)) |
| Software processor | `emu/ks10-core-soft` | The interpreter of the full instruction set ([`emulator.md`](emulator.md), "Processor model") |
| Microcode-level model | `emu/ks10-core-uop` | The data path and the assembled ITS microcode, or a DEC microcode that the console loads ([`microcode-model.md`](microcode-model.md)) |
| C interface | `emu/ks10-capi` | A static library of the microcode-level model, for the co-simulation and the PL bridge |
| CSL board model | `emu/ks10-csl` | For tests only: a model of the CSL board that runs the DEC console program. With `ks10-core-uop`, it boots ITS from the disk to `IN OPERATION` ([`csl-model.md`](csl-model.md)) |
| PL access | `emu/plio` | The access of the PS to the PL on Linux: the register window, the reserved memory region and the width of the HP ports |
| Memory path test | `emu/memprobe`, `rtl/memprobe/` | The program and the logic of the memory path test ([`mem-path-experiment.md`](mem-path-experiment.md)) |
| Emulator program | `emu/neoks10` | Configuration, operator console, control socket, scripts, the host side of the devices and the creation of new images ([`emulator.md`](emulator.md)) |
| Processor core | `rtl/ks10/` | The KS10 data path in SystemVerilog. It is multi-cycle ([`pl-core.md`](pl-core.md)) |
| Memory bridge | Not built | In SystemVerilog: the cache, the write queue and the AXI master to the PS memory |
| Panel | Not built | In SystemVerilog: the lamp brightness and the HDMI signal |
| Pipelined core | Not built | In SystemVerilog: a PDP-10 of its own design that runs ITS. It follows levels A and B of [`conformance.md`](conformance.md), not the microcode steps |
| Differential tests | `emu/ks10-core-soft/tests/oracle.rs`, `oracle/` | Rust tests that run random single instructions on `ks10-core-soft` and on SIMH `pdp10-ks` and KLH10, and compare the results. `oracle/` has the pinned commits and the trace patches ([`verification.md`](verification.md), "Differential runs") |
| Test tools | `tb/` | Verilator co-simulation, mutation, SymbiYosys proofs, the cache model and the C caller of the C interface |

## Target

The microcode-level model and the first core follow one configuration of
the machine:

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
2. **`ks10-core-uop`**: the reference of the first core, at each
   microcycle.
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
| 2 | The same emulator runs on the PS of the board | It builds for the board and passes its tests in qemu-arm. It has not run on the board |
| 3 | Measurements of the PS/PL memory path | Part B is measured, and Part A for the ITS boot. The PL cache is decided. Part C is open ([`mem-path-experiment.md`](mem-path-experiment.md)) |
| 4a | The microcode-level model | Done. It boots ITS to a login. With the DEC microcode, it boots TOPS-10 7.04 to "Why reload:" ([`microcode-model.md`](microcode-model.md)) |
| 4b | The processor core, which agrees with the model in co-simulation | Steps R0 to R2d are done in simulation: the core with paging and the I/O cycles agrees with the model, also in DSKAA to DSKAH on the ITS microcode and on the DEC microcodes V117, V123 and V130. The cores of steps R2c to R2e also agree on the board. The design of step R2e (the device stops and the lockstep mode) is decided. Its first part R2e1, the model and the C interface for the device side, is done. Its second part R2e2, the device stops of the core, is done in simulation: the core agrees with the model in the ITS boot to IN OPERATION and in the SMCPU programs. Its third part R2e3, the register block of version 6 and the lockstep mode of `ks10-pl`, is done: on the board, the core agrees with the model in DSKAA to DSKAH on ITS and in DSKEC and DSKEA on V117 at each stop. Step R2f, the registers of the time base (register map version 7) and their use in `ks10-pl`, is done on the Verilator model; its board sessions are open ([`pl-core.md`](pl-core.md), "Plan") |
| 5 | The core runs on the board with the devices on the PS | Not started. The interface is designed ([`pl-core.md`](pl-core.md), "Interface to `neoks10`") |
| 6 | Front panel on HDMI, Chaosnet, IMP interface | The CH11 and IMP registers are modelled with no network. The rest is not started |
| 7 | The pipelined core ([`conformance.md`](conformance.md)) | Not started |

Goals for the speed (not measurements):

- Each core is as fast as its design permits ("Design decisions",
  decision 2). [`pl-core.md`](pl-core.md), "Speed" in "Microcycle",
  estimates the speed of the first core.
- The pipelined core runs at more than 4.5 MIPS on a workload of this
  project, for example an assembly of a fixed source with MIDAS under
  ITS. 4.5 MIPS is the figure of the English Wikipedia article "Foonly"
  for the Foonly F1 (revision 1373290044, read 2026-11-28). The article
  names no benchmark.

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
| [`pl-core.md`](pl-core.md) | The first core in the PL and its interface to `neoks10` |
| [`memory-word.md`](memory-word.md) | The storage word in the PS memory, the ECC of the KS10 and the watch registers |
| [`checkpoint.md`](checkpoint.md) | Checkpoints: contents, loading, test items |
| [`console-interface.md`](console-interface.md) | The effects of the high-level console, against the DEC 8080 program, and the plan of their comparison |
| [`csl-model.md`](csl-model.md) | The model of the CSL board (`emu/ks10-csl`), for tests only: the 8080 program, the model, the results |

**Proposals.** These documents are partly decided.

| Document | Contents |
|---|---|
| [`time.md`](time.md) | One time base in nanoseconds for all the cores |
| [`unified-core.md`](unified-core.md) | One processor in software: the microcode-level model with a fast path |

**Reference and record.**

| Document | Contents |
|---|---|
| [`data-path.md`](data-path.md) | The KS10 data path: what each microword field does, from the field definitions and MP00540 |
| [`csl-registers.md`](csl-registers.md) | The registers and the wiring of the CSL board, from MP00540 |
| [`pl-core-results.md`](pl-core-results.md) | The results of the steps of the first core in the PL: co-simulation, mutants, timing, the run on the board |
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

**Rules.** [`AGENTS.md`](../AGENTS.md) gives the rules for work in this
repository. [`README.md`](../README.md) is the entry for visitors.
