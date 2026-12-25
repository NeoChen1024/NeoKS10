# The emulator part of the ITS build for neoks10 (NeoKS10,
# its/build/neoks10/build.tcl). It has the procedures of
# build/pdp10-ks/build.tcl of the ITS tree, with the same tape units:
# minsys.tape on 0, salv.tape on 1, dskdmp.tape on 2.
#
# `make its-build` of NeoKS10 runs it in a work directory: build/ is a
# copy of build/ of the ITS tree with this directory as build/neoks10/,
# and out/neoks10/ has the tapes of the ITS build. NEOKS10 names the
# program, NEOKS10_CPU its --cpu, NEOKS10_PACE its --pace,
# NEOKS10_MIPS its --mips for --cpu soft, NEOKS10_UCYCLE_NS its --ucycle-ns
# for --cpu uop,
# NEOKS10_WAIT the wait before a text (see `type` below), and
# NEOKS10_TYPIST=no selects the typing of build/build.tcl.
#
# The terminal of `neoks10 run` is the CTY. The operator commands go to
# the control socket with `neoks10 ctl`, so the build needs no escape
# character, and the machine runs while a command works.

set build [pwd]/build
set out "out/$env(EMULATOR)"
set emulator_escape ""
set neoks10 $env(NEOKS10)
set pace "fast"
if [info exists env(NEOKS10_PACE)] {
    set pace $env(NEOKS10_PACE)
}
# The name `cpu` belongs to build/ks10/include.tcl of the ITS tree
# (the directory of processor.tcl).
set neoks10_cpu "soft"
if [info exists env(NEOKS10_CPU)] {
    set neoks10_cpu $env(NEOKS10_CPU)
}
set control "$out/neoks10.sock"
# Instructions for each µs of virtual time: about the rate of SIMH and of
# the soft core (docs/verification.md, "Tests", `make mips`). At 1, the
# guest is too slow for the CPU time limits of the build.
set mips 30
if [info exists env(NEOKS10_MIPS)] {
    set mips $env(NEOKS10_MIPS)
}
# The time of a microcycle of the model in ns (docs/time.md): 40 is the
# default of neoks10.
set ucycle_ns 40
if [info exists env(NEOKS10_UCYCLE_NS)] {
    set ucycle_ns $env(NEOKS10_UCYCLE_NS)
}
# The wait of `type` before the first character of a text: a number of
# instructions of quiet CTY output, or "host" for the 0.1 s of host time
# of build/build.tcl (for --pace normal). 3400000 instructions are 0.1 s
# of SIMH at 34 MIPS.
set wait 3400000
if [info exists env(NEOKS10_WAIT)] {
    set wait $env(NEOKS10_WAIT)
}

# build/build.tcl converts two network addresses from the command line.
# The KS10 build does not use them.
if {[llength $argv] < 2} {
    set argv {0.0.0.0 0.0.0.0}
}

# One operator command, for example `ctl boot tape 1`. A command that
# fails ends the build.
proc ctl args {
    global neoks10 control
    exec $neoks10 ctl --control $control {*}$args
}

# Start the machine and wait for its control socket. The first start
# makes the disk image of build/neoks10/neoks10.toml.
proc start_neoks10 {} {
    global neoks10 control neoks10_cpu pace mips ucycle_ns out
    file delete $control
    if {![file exists "$out/rp0.dsk"]} {
        exec $neoks10 image create rp06 "$out/rp0.dsk"
    }
    if {$neoks10_cpu eq "uop"} {
        set time [list --ucycle-ns $ucycle_ns]
    } else {
        set time [list --mips $mips]
    }
    uplevel #0 [list spawn $neoks10 run build/neoks10/neoks10.toml \
                    --control $control --cpu $neoks10_cpu --pace $pace {*}$time]
    setup_timeout
    # H3MAKE gives DDT the command $$^K, and build/basics.tcl waits for this text.
    # DDT can type a new line before the ^K.
    expect_before -re {\*\$\$\r\n\^K} {}
    for {set k 0} {$k < 100} {incr k} {
        if {![catch {ctl show devices}]} {
            return
        }
        after 100
    }
    puts "neoks10 has no control socket"
    exit 1
}

proc start_salv {} {
    global out
    start_neoks10
    ctl tape 0 mount "$out/minsys.tape" --ro
    ctl tape 1 mount "$out/salv.tape" --ro
    ctl boot tape 1
    expect "MTBOOT"
}

proc restart_nsalv {} {
    ctl boot tape 1
    expect "MTBOOT"
}

proc start_dskdmp args {
    global out
    set tape ""
    if {[llength $args] == 1} {
        set tape [lindex $args 0]
    } {
        set tape "$out/sources.tape"
    }
    ctl tape 0 mount $tape --ro
    ctl tape 2 mount "$out/dskdmp.tape" --ro
    ctl boot tape 2
    respond "MTBOOT" "\033g"
}

proc start_its {} {
    start_neoks10
    ctl boot disk 0
}

proc mount_tape {file} {
    ctl tape 0 mount $file --ro
}

proc create_tape {file} {
    ctl tape 0 mount $file --create
}

proc quit_emulator {} {
    ctl quit
    expect eof
}

# The text of `type` for an operator command: each character that is
# not a letter or a digit as \xHH (docs/console.md). Then `exec` does not
# take a word such as ">" as a redirection, and the line protocol of the
# control socket gets no control character.
proc neoks10_text s {
    set t ""
    foreach c [split $s ""] {
        scan $c %c v
        if {![string match {[a-zA-Z0-9]} $c]} {
            append t [format "\\x%02x" $v]
        } else {
            append t $c
        }
    }
    return $t
}

# The `type` of build/build.tcl waits 0.1 s before each text and 0.03 s
# after each character, in host time. Here the wait before the text
# stays: the hardware does not show when a program is ready to read the
# first character (docs/emulator.md, "The ITS build"). The wait after
# each character goes: the echo of a character shows that the guest read
# it. As in build/build.tcl, each character waits for its echo before
# the next one. The characters go through the control socket, not the
# terminal. NEOKS10_TYPIST=no keeps the `type` of build/build.tcl.
if {![info exists env(NEOKS10_TYPIST)] || $env(NEOKS10_TYPIST) ne "no"} {
    proc type s {
        global wait
        set first 1
        if {$wait eq "host"} {
            sleep .1
            set first 0
        }
        foreach c [split $s ""] {
            if {$first} {
                ctl cty send [neoks10_text $c] --quiet $wait
                set first 0
            } else {
                ctl cty send [neoks10_text $c]
            }
            if [string match {[a-zA-Z0-9]} $c] {
                expect -nocase $c
            } else {
                expect "?"
            }
        }
    }
    # build/build.tcl defines `type` again: keep the one above.
    rename proc neoks10_proc
    neoks10_proc proc {name params body} {
        if {$name eq "type" && [llength [info procs type]]} {
            return
        }
        uplevel 1 [list neoks10_proc $name $params $body]
    }
}

proc initialize_comsat {} {
    respond "*" ":job comsat\r"
    respond "*" ":load .mail.;comsat launch\r"
    respond "*" "debug/-1\r"
    type "mfinit\033g"
	respond "Proceeding will launch Comsat" ":kill\r"
}

source build/ks10/include.tcl
source build/mchn/$mchn/mchn.tcl
source build/build.tcl
