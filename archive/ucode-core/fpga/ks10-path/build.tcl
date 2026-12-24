# Synthesis, place and route of the timing experiment of the microcycle,
# without a project and without a bitstream. build.sh runs it in the output
# directory:
#
#   vivado -mode batch -source build.tcl -tclargs <part> <cycle_clocks> <xdc> <cram> <drom> <source>...
set sources [lassign $argv part cycle_clocks xdc cram drom]

read_verilog -sv $sources
synth_design -top ks10_path_top -part $part -generic CYCLE_CLOCKS=$cycle_clocks \
    -generic "CRAM_FILE=\"$cram\"" -generic "DROM_FILE=\"$drom\""
report_utilization -file synth_utilization.rpt
report_utilization -hierarchical -file synth_utilization_hier.rpt
read_xdc $xdc
# The state of the path loads only in the last clock of a microcycle of
# cycle_clocks clocks. The paths between two state elements thus have
# cycle_clocks clocks. The clock enable and the registers of the top level
# keep one clock.
if {$cycle_clocks > 1} {
    set state [get_cells -hierarchical -filter {IS_SEQUENTIAL && NAME =~ core/*}]
    set_multicycle_path $cycle_clocks -setup -from $state -to $state
    set_multicycle_path [expr {$cycle_clocks - 1}] -hold -from $state -to $state
}
opt_design
place_design
phys_opt_design
route_design
report_timing_summary -max_paths 20 -file timing.rpt
report_timing -max_paths 10 -nworst 1 -path_type full -file paths.rpt
report_utilization -file utilization.rpt
report_ram_utilization -file ram.rpt
