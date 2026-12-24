## Constraints of the timing experiment of the microcycle
## (rtl/ks10-path/ks10_path_top.sv). The design has no I/O pin.

## Configuration bank voltage of the board: the lines of pynq_z2_master.xdc in
## the board repository (3rdparty/PYNQ-Z2).
set_property CFGBVS VCCO [current_design]
set_property CONFIG_VOLTAGE 3.3 [current_design]

## FCLK0: 100 MHz in the board preset (docs/pl-interface.md of the board
## repository).
create_clock -name fclk0 -period 10.000 [get_pins ps7_i/FCLKCLK[0]]

## build.tcl gives the paths between the state elements CYCLE_CLOCKS
## clocks after it reads this file: an XDC file has no "if".
