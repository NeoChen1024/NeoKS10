#!/usr/bin/env sh
# Builds the design of step R1c (rtl/ks10, top ks10_top) with Vivado
# (docs/pl-core.md, "Step R1c").
#
#   [VIVADO=/path/to/vivado] [CYCLE_CLOCKS=3] [FILL=0000000000] [OUT=dir] sh fpga/ks10/build.sh
#
# CYCLE_CLOCKS is the parameter of the core (2, 3 or 4), FILL its fill in 10
# hexadecimal digits. OUT is build/fpga/ks10-c<CYCLE_CLOCKS>-f<FILL> by
# default; it gets the reports and ks10-c<CYCLE_CLOCKS>-f<FILL>.bit. The
# BUILD register gets the first 8 digits of the git commit; if rtl/ or fpga/
# has changes, BUILD does not identify the design. If the setup or the hold
# slack is negative, the script deletes the bitstream and exits with 3.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
renice -n 19 -p $$ >/dev/null 2>&1 || true
vivado="${VIVADO:-vivado}"
n="${CYCLE_CLOCKS:-3}"
fill="${FILL:-0000000000}"
case "$n" in 2|3|4) ;; *) echo "CYCLE_CLOCKS must be 2, 3 or 4" >&2; exit 2 ;; esac
case "$fill" in [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]) ;;
    *) echo "FILL must be 10 lower-case hexadecimal digits" >&2; exit 2 ;; esac

build="$(git -C "$root" rev-parse --short=8 HEAD)"
if [ -n "$(git -C "$root" status --porcelain -- rtl fpga)" ]; then
    echo "warning: rtl/ or fpga/ has changes that are not committed; BUILD $build does not identify the design" >&2
fi

name="ks10-c$n-f$fill"
out="${OUT:-$root/build/fpga/$name}"
rm -rf "$out"
mkdir -p "$out"
cd "$out"
"$vivado" -mode batch -nojournal -log build.log -source "$here/build.tcl" \
    -tclargs xc7z020clg400-1 "$n" "$fill" "$build" "$here/ks10.xdc" \
    "$root/rtl/gen/ks10_cram.mem" "$root/rtl/gen/ks10_drom.mem" \
    "$root/rtl/gen/ks10_ucode_pkg.sv" "$root/rtl/gen/ks10_sig_pkg.sv" "$root/rtl/gen/regmap_pkg.sv" \
    "$root/rtl/ks10/ks10_core_pkg.sv" "$root/rtl/ks10/ks10_alu.sv" "$root/rtl/ks10/ks10_drom.sv" \
    "$root/rtl/ks10/ks10_cra.sv" "$root/rtl/ks10/ks10_scad.sv" "$root/rtl/ks10/ks10_dbus.sv" \
    "$root/rtl/ks10/ks10_ramfile.sv" "$root/rtl/ks10/ks10_flags.sv" "$root/rtl/ks10/ks10_mem.sv" \
    "$root/rtl/ks10/ks10_time.sv" \
    "$root/rtl/ks10/ks10_apr.sv" "$root/rtl/ks10/ks10_bus.sv" "$root/rtl/ks10/ks10_seq.sv" \
    "$root/rtl/ks10/ks10_core.sv" \
    "$root/rtl/ks10/ks10_gmem.sv" "$root/rtl/ks10/ks10_sig.sv" "$root/rtl/ks10/ks10_regs.sv" \
    "$root/rtl/ks10/ks10_sys.sv" "$root/rtl/ks10/ks10_top.sv" >build.out 2>&1 </dev/null || true
if grep -q '^ERROR' build.log; then
    echo "Vivado failed; see $out/build.log" >&2
    grep -E '^ERROR' build.log | head -5 >&2
    exit 1
fi
grep '^exception sets' build.log || true
if [ ! -f ks10.bit ]; then
    echo "no bitstream; see $out/build.log" >&2
    exit 1
fi
slack="$(awk '/WNS\(ns\) +TNS\(ns\)/ { getline; getline; print $1, $5; exit }' timing.rpt)"
wns="${slack% *}"
whs="${slack#* }"
echo "$name: setup slack $wns ns, hold slack $whs ns"
# Vivado writes the bitstream also when timing fails: such a bitstream is not used.
if grep -q 'Timing constraints are not met' timing.rpt || awk -v a="$wns" -v b="$whs" 'BEGIN { exit !(a < 0 || b < 0) }'; then
    echo "timing is not met; see $out/timing.rpt" >&2
    rm -f ks10.bit
    exit 3
fi
mv ks10.bit "$name.bit"
echo "$out/$name.bit"
