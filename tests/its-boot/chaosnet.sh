#!/bin/sh
# `make its-chaosnet` (docs/emulator.md, "Chaosnet").
# Usage: chaosnet.sh NEOKS10 DISK DIR
#
# Two machines with ITS on one Chaosnet, on the loopback interface: DB at 177002
# and BRIDGE at 177001, names of the host table of the ITS build. DB makes a
# terminal connection to BRIDGE, logs in there and lists SYS;.
# Each machine boots with `--pace fast` and saves a checkpoint. The connection needs
# `--pace normal`: the two clocks must be the same.
set -e
neoks10=$1
disk=$2
dir=$3
src=$(cd "$(dirname "$0")" && pwd)
fail() { echo "its-chaosnet: $*" >&2; exit 1; }

rm -rf "$dir"
mkdir -p "$dir/db" "$dir/bridge"
cd "$dir"
trap 'kill $db $bridge 2>/dev/null || :' EXIT
machine() { # NAME ADDRESS PORT PEER PEERPORT
    cat > "$1/net.toml" <<X
[chaosnet]
address = 0o$2
listen = "127.0.0.1:$3"
[chaosnet.hosts]
$4 = "127.0.0.1:$5"
X
    cat "$src/its.toml" "$1/net.toml" > "$1/its.toml"
    cp "$src/chaosnet-boot.script" "$src/chaosnet-db.script" "$1/"
    cp "$disk" "$1/rp0.dsk"
    chmod u+w "$1/rp0.dsk"
}
boot() { # NAME
    cd "$1"
    exec "$neoks10" run its.toml --no-control --script chaosnet-boot.script < /dev/null > boot.out
}
connect() { # NAME [OPTION...]
    cd "$1"
    shift
    exec "$neoks10" run net.toml --no-control --checkpoint up.ckpt --pace normal "$@" \
        < /dev/null > out.txt
}
machine db 177002 42062 177001 42063
machine bridge 177001 42063 177002 42062
(boot db) & db=$!
(boot bridge) & bridge=$!
wait $db || fail "DB did not boot: $dir/db/boot.out"
wait $bridge || fail "BRIDGE did not boot: $dir/bridge/boot.out"
(connect bridge) & bridge=$!
(connect db --script chaosnet-db.script) & db=$!
wait $db || fail "the connection failed: $dir/db/out.txt"
# The console of BRIDGE has the message of the login.
grep -q "LOGIN  NEOC" bridge/out.txt || fail "no login on BRIDGE"
grep -q "FREE BLOCKS" db/out.txt || fail "no listing on DB"
rm -f */rp0.dsk */up.ckpt*
echo "its-chaosnet: a terminal connection from ITS to ITS listed SYS;"
