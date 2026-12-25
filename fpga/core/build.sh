#!/usr/bin/env sh
# Builds the pipelined core alone (fpga/core/core_top.sv) with Vivado, to the
# routed design and its timing report.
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
"$vivado" -mode batch -nojournal -log build.log -source "$here/build.tcl" \
    -tclargs xc7z020clg400-1 "$period" "$here/core.xdc" \
    "$root/rtl/core/pdp10_pkg.sv" "$root/rtl/gen/pdp10_ops_pkg.sv" \
    "$root/rtl/core/pdp10_decode.sv" "$root/rtl/core/pdp10_alu.sv" \
    "$root/rtl/core/pdp10_divide.sv" "$root/rtl/core/pdp10_long.sv" \
    "$root/rtl/core/pdp10_float.sv" "$root/rtl/core/pdp10_sys.sv" \
    "$root/rtl/core/pdp10_page.sv" \
    "$root/rtl/core/pdp10_core.sv" "$root/rtl/gen/ks10_ecc_pkg.sv" \
    "$root/rtl/core/pdp10_ram.sv" "$root/rtl/core/pdp10_mem.sv" \
    "$root/rtl/core/pdp10_cpu.sv" "$here/core_top.sv" \
    >build.out 2>&1 </dev/null || true
if grep -q '^ERROR' build.log; then
    echo "Vivado failed; see $out/build.log" >&2
    grep -E '^ERROR' build.log | head -5 >&2
    exit 1
fi
awk -v p="$period" '/WNS\(ns\) +TNS\(ns\)/ { getline; getline; printf "%s ns: setup slack %s ns, hold slack %s ns\n", p, $1, $5; exit }' timing.rpt
cat groups.rpt
