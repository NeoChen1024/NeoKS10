# The archived microcode core

This directory has the first core of NeoKS10 in the PL: the KS10 data path
in SystemVerilog, which runs the assembled ITS microcode. Its work ended
at step R2f on 2026-12-24. The pipelined core replaces it
([`docs/architecture.md`](../../docs/architecture.md), "Design decisions",
decision 3).

Nobody maintains these files. No target of the `Makefile` builds them, no
check reads them, and they do not follow later changes of the live code.

## State at the end

- The core has the data path, paging, the I/O cycles, the device stops and
  the time base. It has no memory bridge: its guest memory is 64 Ki words
  of block RAM. It never booted ITS on the board.
- In co-simulation, it agrees with `ks10-core-uop` at each microcycle in
  the ITS boot to IN OPERATION and in the DEC diagnostics.
- On the board, it agrees with the model at each stop in DSKAA to DSKAI,
  DSKEC, DSKEA and DSKDA.
- It meets timing at 100 MHz with 3 clocks for each microcycle, and misses
  it with 2 clocks.

[`docs/pl-core.md`](docs/pl-core.md) has the design and its decisions.
[`docs/pl-core-results.md`](docs/pl-core-results.md) has the results of
each step. The text in them is that of the last day of the work: "the
plan" and "the next step" there are not current.

## Contents

The paths here are the paths of the old tree.

| Path | Contents |
|---|---|
| `rtl/ks10/`, `rtl/gen/` | The core, its system, and the generated package and memory files |
| `rtl/ks10-path/`, `fpga/ks10-path/` | The timing experiment of the microcycle |
| `fpga/ks10/` | The Vivado build of the system |
| `tb/ks10/`, `tb/gen/` | The co-simulation and the proof of `ks10_regs` |
| `tb/capi/`, `spec/capi.toml`, `emu/ks10-capi/` | The C interface of the microcode-level model |
| `emu/ks10-pl/` | The driver and the check program of the core, with its stop service (`src/service.rs`) |
| `emu/ks10-core-uop/` | The parts of the model that only the co-simulation used, with the test of the device stops (`tests/deadline.rs`). These two came here on 2026-12-26 |
| `spec/regmap-ks10.toml` | The block `ks10` of the register map, version 7 |
| `tests/` | The seeds of the random microwords |

## To build it

Use commit d87059a, the last one with the core in its place. Its
`AGENTS.md`, "Build and verification", gives the commands.
