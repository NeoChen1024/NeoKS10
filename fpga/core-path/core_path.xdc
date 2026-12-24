## Constraints of the timing experiment of the pipelined core
## (rtl/core-path/core_path_top.sv). The design has no I/O pin. build.tcl
## makes the clock.

## Configuration bank voltage of the board: the lines of pynq_z2_master.xdc in
## the board repository (3rdparty/PYNQ-Z2).
set_property CFGBVS VCCO [current_design]
set_property CONFIG_VOLTAGE 3.3 [current_design]
