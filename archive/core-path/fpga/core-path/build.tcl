# Synthesis, place and route of the timing experiment of the pipelined core,
# without a project and without a bitstream. build.sh runs it in the output
# directory:
#
#   vivado -mode batch -source build.tcl -tclargs <part> <stages> <early> <period> <xdc> <source>...
set sources [lassign $argv part stages early period xdc]

read_verilog -sv $sources
synth_design -top core_path_top -part $part -generic STAGES=$stages -generic EARLY=1'b$early
read_xdc $xdc
create_clock -name fclk0 -period $period [get_pins ps7_i/FCLKCLK[0]]
opt_design
place_design
phys_opt_design
route_design
report_timing_summary -max_paths 20 -file timing.rpt
report_utilization -hierarchical -file utilization.rpt

# The worst path into each group of end points: the stage that it closes.
set groups {
    {fetch-address  {f_way f_tag f_pa fd_reg ft_reg}}
    {instruction    {ir_reg ir_pa ir_pc ir_valid}}
    {address-in     {g_addr.xv g_addr.y g_a.a_u}}
    {data-address   {m_way m_tag m_pa m_ok md_reg g_table.e}}
    {operand        {x_mem x_way x_fwd x_fault x_u}}
    {result         {w_res w_valid}}
}
set f [open groups.rpt w]
foreach g $groups {
    lassign $g name pats
    set cells {}
    foreach p $pats {
        set cells [concat $cells [get_cells -quiet -hierarchical -filter "IS_SEQUENTIAL && NAME =~ core/*$p*"]]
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
