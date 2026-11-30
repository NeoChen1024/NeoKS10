#!/bin/sh
# `make its-checkpoint` (docs/emulator.md, "Checkpoints").
# Usage: checkpoint.sh NEOKS10 DISK DIR
#
# Each processor boots ITS from a copy of DISK, saves mid.ckpt when ITS
# is up, logs in, lists SYS; and saves a-end.ckpt (checkpoint-save.script).
# Then each pair FROM-TO loads the mid.ckpt of FROM on the processor TO,
# does the same steps (checkpoint-load.script) with a record, and a
# replay of the record repeats that run. Each run must list SYS;, and the
# replay must give its CTY output. If FROM and TO are the same processor,
# the CTY output must be that of the first run. If both are the software
# processor, the state hash at the end and the disk at the end must also
# be those of the first run.
# - The two processors have different device times: the model counts
#   microcycles, the software processor 1000 ns for each instruction
#   (docs/time.md). ITS prints a time value ("Fair share"), so the CTY
#   output of a run on the other processor can differ from the first run.
# - A load clears the page table of the model (docs/checkpoint.md). The
#   refills after the load add microcycles of device time, so the ticks
#   come at other instructions than in the first run, and the state at
#   the end differs from it.
set -e
neoks10=$1
disk=$2
dir=$3
src=$(cd "$(dirname "$0")" && pwd)
fail() { echo "its-checkpoint: $*" >&2; exit 1; }
hash_of() { sed -n 2p "$1" | grep -o '"state_hash":"[0-9a-f]*"'; }

rm -rf "$dir"
mkdir -p "$dir"
cd "$dir"
for c in soft uop; do
    mkdir "$c"
    cp "$src/its.toml" "$src/checkpoint-save.script" "$c/"
    cp "$disk" "$c/rp0.dsk"
    (cd "$c" && "$neoks10" run its.toml --cpu "$c" --no-control \
        --script checkpoint-save.script < /dev/null > a.out) ||
        fail "$c: the first run failed"
    grep -q "FREE BLOCKS" "$c/a.out" || fail "$c: the first run did not list SYS;"
done
for p in soft-soft uop-uop soft-uop uop-soft; do
    from=${p%-*}
    to=${p#*-}
    mkdir "$p"
    cp "$src/checkpoint-load.script" "$p/"
    (
        cd "$p"
        "$neoks10" run --no-control --cpu "$to" --checkpoint "../$from/mid.ckpt" \
            --script checkpoint-load.script --record b.rec < /dev/null > b.out ||
            fail "$p: the run from the checkpoint failed"
        grep -q "FREE BLOCKS" b.out || fail "$p: the run from the checkpoint did not list SYS;"
        "$neoks10" run --no-control --replay b.rec < /dev/null > c.out ||
            fail "$p: the replay failed"
        cmp -s b.out c.out || fail "$p: the replay gave another CTY output"
        if [ "$from" = "$to" ]; then
            cmp -s "../$from/a.out" b.out || fail "$p: another CTY output than the first run"
        fi
        if [ "$p" = soft-soft ]; then
            [ -n "$(hash_of "../$from/a-end.ckpt")" ] || fail "$p: no state hash"
            [ "$(hash_of "../$from/a-end.ckpt")" = "$(hash_of b-end.ckpt)" ] ||
                fail "$p: another state hash than the first run"
            cmp -s "../$from/a-end.ckpt.disk0" b-end.ckpt.disk0 ||
                fail "$p: another disk than the first run"
        fi
    )
    echo "its-checkpoint: $p: listed SYS;$([ "$from" = "$to" ] && echo " with the output of the first run"), the replay repeated the run$([ "$p" = soft-soft ] && echo ", the same state hash and disk as the first run")"
done
rm -f ./*/*.disk0 ./*/*.run ./*/rp0.dsk
