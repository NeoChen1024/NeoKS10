# Synthesis, place and route of the design of step R1c (rtl/ks10/ks10_top.sv),
# without a project. build.sh runs it in the output directory:
#
#   vivado -mode batch -source build.tcl -tclargs <part> <cycle_clocks> <fill> <build> \
#       <xdc> <cram> <drom> <source>...
#
# fill: 10 hexadecimal digits; build: 8 hexadecimal digits for BUILD.
set sources [lassign $argv part cycle_clocks fill build xdc cram drom]

read_verilog -sv $sources
synth_design -top ks10_top -part $part -generic CYCLE_CLOCKS=$cycle_clocks \
    -generic "FILL=40'h$fill" -generic "BUILD=32'h$build" \
    -generic "CRAM_FILE=\"$cram\"" -generic "DROM_FILE=\"$drom\""
report_utilization -file synth_utilization.rpt

# The block RAM of the control RAM must hold the contents of $cram
# (decision 9). A design of all 0 bits passed the simulation, because
# Verilator and Vivado read the initial contents in different ways
# (rtl/ks10/ks10_cra.sv). Stop if no INIT bit of these cells is 1.
set cram_cells [get_cells -hierarchical -filter {REF_NAME =~ RAMB* && NAME =~ sys/core/i_cra/cram_reg*}]
if {[llength $cram_cells] == 0} { error "no block RAM of the control RAM" }
set cram_set 0
foreach c $cram_cells {
    foreach p [list_property $c -regexp {^INIT_[0-9A-F]+$}] {
        if {![regexp {^[0-9]+'h0+$} [get_property $p $c]]} { set cram_set 1; break }
    }
    if {$cram_set} break
}
if {!$cram_set} { error "the block RAM of the control RAM has no initial contents" }

read_xdc $xdc

# The timing exceptions of docs/pl-core.md, step R1c. STATE is the state of
# the core: each sequential cell of sys/core outside its sequencer
# sys/core/i_seq and its time base sys/core/i_time (the registers, the
# LUTRAM of the RAM file and of the 2901 registers, the block RAM of the
# control RAM and of the dispatch ROM). It
# loads only at the clock enable of the end of a microcycle; MB at its read,
# at least CYCLE_CLOCKS clocks before the end (decision 15); a port of the PS
# at least CYCLE_CLOCKS + 1 clocks before (decision 22); the microinstruction
# register also at a reload CYCLE_CLOCKS clocks after the end (`settled`).
# The I/O bus (sys/core/i_bus, step R2d): IO_DATA loads with DP in the last
# clock of a microcycle, as the write data of the guest memory; I/O LATCH and
# the wait of a read load also at the answer of the PS, while the core
# waits between microcycles, at least CYCLE_CLOCKS + 1 clocks before the
# next end. The answer comes from registers of sys/regs, outside STATE, so
# its paths into the core keep one clock (MB takes the answer word at its
# read, as a word of memory).
# So the paths from STATE to STATE have CYCLE_CLOCKS clocks (decision 13).
# The same holds for these paths from STATE:
#   - to the counts and NICOND of the sequencer, which load only at the end;
#   - to the write data of the guest memory, which it takes in the last
#     clock of the microcycle.
# All other paths keep one clock: the sequencer (busy, the count, idle),
# the time base (in wall clock its counters load in each clock; decision 36),
# the memory request, the answers of the memory, the register block and the
# signature. In particular, each path from the core into the register block
# and into the signature starts at a register, a block RAM output or a
# LUTRAM cell, and has no exception: the read ports of the PS take their
# addresses from registers of the register block (decision 22).
set state [get_cells -hierarchical -filter {IS_SEQUENTIAL && NAME =~ sys/core/* && NAME !~ sys/core/i_seq/* && NAME !~ sys/core/i_time/*}]
set time_cells [get_cells -hierarchical -filter {IS_SEQUENTIAL && NAME =~ sys/core/i_time/*}]
set seq_end [get_cells -hierarchical -filter {IS_SEQUENTIAL && (NAME =~ sys/core/i_seq/cycles_reg* || NAME =~ sys/core/i_seq/instructions_reg* || NAME =~ sys/core/i_seq/nicond_q_reg*)}]
set mem_wd [get_cells -hierarchical -filter {IS_SEQUENTIAL && NAME =~ sys/mem/wd_q_reg*}]

set f [open state_cells.txt w]
foreach c [lsort [get_property NAME $state]] { puts $f $c }
close $f
puts "exception sets: STATE [llength $state], sequencer counts [llength $seq_end], memory write data [llength $mem_wd]; time base outside STATE [llength $time_cells]"
if {[llength $state] == 0 || [llength $seq_end] == 0 || [llength $mem_wd] == 0 || [llength $time_cells] == 0} {
    puts "ERROR: an exception set is empty"
    exit 1
}
foreach c [get_property NAME $state] {
    if {[string match sys/core/i_seq/* $c] || [string match sys/core/i_time/* $c] || [string match sys/regs/* $c] || [string match sys/mem/* $c] || [string match sys/sig/* $c]} {
        puts "ERROR: $c is in STATE"
        exit 1
    }
}

if {$cycle_clocks > 1} {
    set hold [expr {$cycle_clocks - 1}]
    foreach to [list $state $seq_end $mem_wd] {
        set_multicycle_path $cycle_clocks -setup -from $state -to $to
        set_multicycle_path $hold -hold -from $state -to $to
    }
}

# The core has paths of about 28 ns through two sums (docs/pl-core.md,
# decision 25): the directives give place and route more effort for them.
opt_design -directive Explore
place_design -directive ExtraTimingOpt
phys_opt_design -directive AggressiveExplore
route_design -directive AggressiveExplore
if {[get_property SLACK [get_timing_paths -max_paths 1 -nworst 1 -setup]] < 0} {
    phys_opt_design -directive AggressiveExplore
}
report_timing_summary -max_paths 20 -file timing.rpt
report_timing -max_paths 20 -nworst 1 -path_type full -file paths.rpt
report_exceptions -file exceptions.rpt
# The paths from the core into the register block, the signature and the
# guest memory: each has one clock (see above).
set ps_cells [get_cells -hierarchical -filter {IS_SEQUENTIAL && (NAME =~ sys/regs/* || NAME =~ sys/sig/* || NAME =~ sys/mem/*)}]
# STATE again: the optimizations after the synthesis replace cells, and a
# report from the old list can stop Vivado ("instance has no parentViewLH").
set state [get_cells -hierarchical -filter {IS_SEQUENTIAL && NAME =~ sys/core/* && NAME !~ sys/core/i_seq/* && NAME !~ sys/core/i_time/*}]
report_timing -from $state -to $ps_cells -max_paths 10 -nworst 1 -path_type full -file paths_ps.rpt
# The paths from the time base, from TICK_MODE and the increments, and from
# the staging registers of the store of the counters (sys/regs, decision
# 67): each has one clock (decision 36). The store loads the copy of the
# MSEC counter in ks10_apr, in STATE, in one clock. Stop if the set is
# empty or has no cell of the register block: the names of the cells move.
set time_from [get_cells -hierarchical -filter {IS_SEQUENTIAL && (NAME =~ sys/core/i_time/* || NAME =~ sys/regs/tick_mode* || NAME =~ sys/regs/inc_* || NAME =~ sys/regs/tstage_*)}]
set time_regs [get_cells -hierarchical -filter {IS_SEQUENTIAL && (NAME =~ sys/regs/tick_mode* || NAME =~ sys/regs/inc_* || NAME =~ sys/regs/tstage_*)}]
puts "time base set: [llength $time_from] cells, [llength $time_regs] of sys/regs"
if {[llength $time_from] == 0 || [llength $time_regs] == 0} {
    puts "ERROR: the set of paths_time.rpt is empty or has no cell of sys/regs"
    exit 1
}
report_timing -from $time_from -max_paths 10 -nworst 1 -path_type full -file paths_time.rpt
report_utilization -file utilization.rpt
report_utilization -hierarchical -file utilization_hier.rpt
report_ram_utilization -file ram.rpt
report_methodology -file methodology.rpt
report_drc -file drc.rpt
write_checkpoint -force routed.dcp
write_bitstream -force ks10.bit
