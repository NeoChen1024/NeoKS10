# Synthesis, place, route and bitstream of the pipelined core, without a project.
# build.sh runs it in the output directory:
#
#   vivado -mode batch -source build.tcl -tclargs <part> <period> <build> <xdc> <source>...
set sources [lassign $argv part period build xdc]

read_verilog -sv $sources
synth_design -top pdp10_top -part $part -generic "BUILD=32'h$build"
read_xdc $xdc
create_clock -name fclk0 -period $period [get_pins ps7_i/FCLKCLK[0]]
# The clocks of the HDMI output. Between them and the clock of the core there are
# a memory with two clocks and one synchronizer (rtl/panel/panel_lamps.sv).
set_clock_groups -asynchronous -group fclk0 \
    -group [get_clocks -of_objects [get_pins {hdmi/mmcm/CLKOUT0 hdmi/mmcm/CLKOUT1}]]
opt_design
# Most of the delay of the longest paths is in the wires, so the placement
# decides the slack.
place_design -directive ExtraTimingOpt
phys_opt_design -directive AggressiveExplore
route_design -directive AggressiveExplore
report_timing_summary -max_paths 20 -file timing.rpt
report_clocks -file clocks.rpt
report_cdc -details -file cdc.rpt
report_utilization -hierarchical -file utilization.rpt

# The worst path into each group of end points: the stage that it closes.
set groups {
    {fetch-address  {f_pc f_valid}}
    {instruction    {ir_reg ir_pc ir_valid}}
    {D-to-A         {a_u a_used a_xv a_y}}
    {A-to-M         {m_u m_ad m_b}}
    {M-to-X         {x_u x_ad x_b x_rot x_places x_pc1 x_there}}
    {X-to-W         {w_reg w_valid w_set w_clr}}
    {state          {flags pc_reg ac_}}
}
set f [open groups.rpt w]
foreach g $groups {
    lassign $g name pats
    set cells {}
    foreach p $pats {
        set cells [concat $cells [get_cells -quiet -hierarchical -filter "IS_SEQUENTIAL && NAME =~ *core/*$p*"]]
    }
    if {[llength $cells] == 0} { puts $f "$name: no cells"; continue }
    set path [get_timing_paths -quiet -to $cells -max_paths 1 -nworst 1]
    if {[llength $path] == 0} { puts $f "$name: no path"; continue }
    set need [expr {$period - [get_property SLACK $path]}]
    puts $f [format "%-14s %6.3f ns  %2d levels  %s -> %s" $name $need \
        [get_property LOGIC_LEVELS $path] \
        [get_property STARTPOINT_PIN $path] [get_property ENDPOINT_PIN $path]]
}
close $f
report_timing -max_paths 5 -nworst 1 -unique_pins -path_type full -file paths.rpt
# FCLK0 has 100 MHz. Another period is only for the timing.
if {$period == 10} {
    report_drc -file drc.rpt
    write_bitstream -force core.bit
}
