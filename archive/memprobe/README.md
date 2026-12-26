# The archived test of the memory path

This directory has the test design and the program of Part B of the memory
path experiment. The experiment ended on 2026-12-26: the pipelined core runs
ITS on the board with the cache that its results gave. The method and the
results stay in
[`docs/mem-path-experiment.md`](../../docs/mem-path-experiment.md), and the
data files in `docs/data/`.

Nobody maintains these files. No target of the `Makefile` builds them, no
check reads them, and they do not follow later changes of the live code.

## Contents

The paths here are the paths of the old tree.

| Path | Contents |
|---|---|
| `rtl/memprobe/` | The test design: a traffic generator on the HP ports, latency timers, histograms and a data checker |
| `fpga/memprobe/` | Its Vivado build |
| `tb/memprobe/` | Its testbenches and proofs |
| `tests/memprobe-pattern.txt` | Recorded values of the data pattern |
| `emu/memprobe/` | The program on the PS |
| `spec/regmap-memprobe.toml` | The block `memprobe` of the register map, version 3 |

## To build it

Use commit 9995495, the last one with these files in their place. Its
`AGENTS.md`, "Build and verification", gives the commands: `make synth` and
`make cross`.
