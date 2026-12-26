## Constraints of the pipelined core (rtl/core/pdp10_top.sv). build.tcl makes the
## clocks.

## Configuration bank voltage of the board: the lines of pynq_z2_master.xdc in
## the board repository (3rdparty/PYNQ-Z2).
set_property CFGBVS VCCO [current_design]
set_property CONFIG_VOLTAGE 3.3 [current_design]

## The HDMI output (3rdparty/PYNQ-Z2, docs/hdmi.md). The buffers give the I/O
## standard and the pins of the N sides.
set_property PACKAGE_PIN L16 [get_ports hdmi_tx_clk_p]
set_property PACKAGE_PIN K17 [get_ports {hdmi_tx_d_p[0]}]
set_property PACKAGE_PIN K19 [get_ports {hdmi_tx_d_p[1]}]
set_property PACKAGE_PIN J18 [get_ports {hdmi_tx_d_p[2]}]
