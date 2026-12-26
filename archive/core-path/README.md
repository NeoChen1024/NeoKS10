# The archived timing experiment of the pipelined core

This directory has the design that gave the number of stages of the pipelined
core. The experiment ended with that decision.
[`docs/core.md`](../../docs/core.md), "The timing experiment", has the
results.

Nobody maintains these files. No target of the `Makefile` builds them, and
no check reads them. `rtl/core-path/` has the design, and `fpga/core-path/`
its Vivado build.

To build it, use commit 9995495, the last one with these files in their
place: `make synth-core-path`.
