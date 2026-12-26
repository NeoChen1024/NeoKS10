#!/usr/bin/env sh
# Builds the timing experiment of the pipelined core (rtl/core-path) with
# Vivado, to the routed design and its timing report (docs/core.md, "The
# timing experiment").
#
#   [VIVADO=/path/to/vivado] [STAGES=6] [EARLY=1] [PERIOD=10] [OUT=dir] sh fpga/core-path/build.sh
#
# STAGES is 5, 6 or 7. PERIOD is the clock period in ns. OUT is
# build/fpga/core-path-<STAGES>-<EARLY>-<PERIOD> by default; it gets the
# reports.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
renice -n 19 -p $$ >/dev/null 2>&1 || true
vivado="${VIVADO:-vivado}"
n="${STAGES:-6}"
early="${EARLY:-1}"
period="${PERIOD:-10}"
case "$n" in 5|6|7) ;; *) echo "STAGES must be 5 to 7" >&2; exit 2 ;; esac

out="${OUT:-$root/build/fpga/core-path-$n-$early-$period}"
rm -rf "$out"
mkdir -p "$out"
cd "$out"
"$vivado" -mode batch -nojournal -log build.log -source "$here/build.tcl" \
    -tclargs xc7z020clg400-1 "$n" "$early" "$period" "$here/core_path.xdc" \
    "$root/rtl/core-path/core_path.sv" "$root/rtl/core-path/core_path_top.sv" \
    >build.out 2>&1 </dev/null || true
if grep -q '^ERROR' build.log; then
    echo "Vivado failed; see $out/build.log" >&2
    grep -E '^ERROR' build.log | head -5 >&2
    exit 1
fi
awk -v n="$n" -v p="$period" '/WNS\(ns\) +TNS\(ns\)/ { getline; getline; printf "%s stages, %s ns: setup slack %s ns, hold slack %s ns\n", n, p, $1, $5; exit }' timing.rpt
cat groups.rpt
