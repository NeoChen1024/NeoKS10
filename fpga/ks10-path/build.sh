#!/usr/bin/env sh
# Builds the timing experiment of the microcycle (rtl/ks10-path) with Vivado,
# to the routed design and its timing report (step R1a of docs/pl-core.md).
#
#   [VIVADO=/path/to/vivado] [CYCLE_CLOCKS=2] [OUT=dir] sh fpga/ks10-path/build.sh
#
# CYCLE_CLOCKS is the number of clocks of 10 ns in a microcycle. OUT is
# build/fpga/ks10-path-<CYCLE_CLOCKS> by default; it gets the reports.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
renice -n 19 -p $$ >/dev/null 2>&1 || true
vivado="${VIVADO:-vivado}"
n="${CYCLE_CLOCKS:-2}"
case "$n" in 1|2|3|4) ;; *) echo "CYCLE_CLOCKS must be 1 to 4" >&2; exit 2 ;; esac

out="${OUT:-$root/build/fpga/ks10-path-$n}"
rm -rf "$out"
mkdir -p "$out"
cd "$out"
"$vivado" -mode batch -nojournal -log build.log -source "$here/build.tcl" \
    -tclargs xc7z020clg400-1 "$n" "$here/ks10_path.xdc" \
    "$root/rtl/gen/ks10_cram.mem" "$root/rtl/gen/ks10_drom.mem" \
    "$root/rtl/gen/ks10_ucode_pkg.sv" \
    "$root/rtl/ks10-path/ks10_path.sv" "$root/rtl/ks10-path/ks10_path_top.sv" \
    >build.out 2>&1 </dev/null || true
if grep -q '^ERROR' build.log; then
    echo "Vivado failed; see $out/build.log" >&2
    grep -E '^ERROR' build.log | head -5 >&2
    exit 1
fi
awk '/WNS\(ns\) +TNS\(ns\)/ { getline; getline; printf "setup slack %s ns, hold slack %s ns\n", $1, $5; exit }' timing.rpt
echo "$out/timing.rpt"
