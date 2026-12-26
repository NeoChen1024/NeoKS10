#!/usr/bin/env sh
# Builds the pipelined core for the PYNQ-Z2 (rtl/core/pdp10_top.sv) with Vivado:
# the timing report, and for a period of 10 ns the bitstream.
#
#   [VIVADO=/path/to/vivado] [PERIOD=10] [OUT=dir] sh fpga/core/build.sh
#
# PERIOD is the clock period in ns. OUT is build/fpga/core-<PERIOD> by
# default; it gets the reports.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
renice -n 19 -p $$ >/dev/null 2>&1 || true
vivado="${VIVADO:-vivado}"
period="${PERIOD:-10}"

out="${OUT:-$root/build/fpga/core-$period}"
rm -rf "$out"
mkdir -p "$out"
cd "$out"
# The design reads the files of the front panel from this directory.
cp "$root/rtl/gen/panel_map.hex" "$root/rtl/gen/panel_tiles.hex" .
build="$(git -C "$root" rev-parse --short=8 HEAD)"
if [ -n "$(git -C "$root" status --porcelain -- rtl fpga)" ]; then
    echo "warning: rtl/ or fpga/ has changes that are not committed; BUILD $build does not identify the design" >&2
fi
"$vivado" -mode batch -nojournal -log build.log -source "$here/build.tcl" \
    -tclargs xc7z020clg400-1 "$period" "$build" "$here/core.xdc" \
    "$root/rtl/core/pdp10_pkg.sv" "$root/rtl/gen/pdp10_ops_pkg.sv" \
    "$root/rtl/core/pdp10_decode.sv" "$root/rtl/core/pdp10_alu.sv" \
    "$root/rtl/core/pdp10_divide.sv" "$root/rtl/core/pdp10_long.sv" \
    "$root/rtl/core/pdp10_float.sv" "$root/rtl/core/pdp10_sys.sv" \
    "$root/rtl/core/pdp10_page.sv" \
    "$root/rtl/core/pdp10_core.sv" "$root/rtl/gen/ks10_ecc_pkg.sv" \
    "$root/rtl/core/pdp10_ram.sv" "$root/rtl/core/pdp10_mem.sv" \
    "$root/rtl/core/pdp10_cpu.sv" "$root/rtl/gen/regmap_pkg.sv" \
    "$root/rtl/gen/panel_pkg.sv" "$root/rtl/panel/panel_signals.sv" "$root/rtl/panel/panel_lamps.sv" \
    "$root/rtl/panel/panel_video.sv" "$root/rtl/panel/panel_tmds.sv" "$root/rtl/panel/panel_dvi.sv" \
    "$root/rtl/panel/panel_hdmi.sv" \
    "$root/rtl/core/pdp10_regs.sv" "$root/rtl/core/pdp10_pl.sv" "$root/rtl/core/pdp10_top.sv" \
    >build.out 2>&1 </dev/null || true
if grep -q '^ERROR' build.log; then
    echo "Vivado failed; see $out/build.log" >&2
    grep -E '^ERROR' build.log | head -5 >&2
    exit 1
fi
# If a name is used before its declaration, Vivado can make a second net without a
# driver, and only an INFO tells it. Verilator takes both as one net.
if grep -E 'Synth 8-(11241|8895|6901)\]' build.log >&2; then
    echo "a name is used before its declaration" >&2
    exit 1
fi
awk -v p="$period" '/WNS\(ns\) +TNS\(ns\)/ { getline; getline; printf "%s ns: setup slack %s ns, hold slack %s ns\n", p, $1, $5; exit }' timing.rpt
cat groups.rpt
if [ "$period" != 10 ]; then exit 0; fi
if [ ! -f core.bit ]; then
    echo "no bitstream; see $out/build.log" >&2
    exit 1
fi
if grep -q 'Timing constraints are not met' timing.rpt; then
    echo "timing is not met; see $out/timing.rpt" >&2
    rm -f core.bit
    exit 3
fi
echo "$out/core.bit"
