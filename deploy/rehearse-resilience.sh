#!/usr/bin/env bash
# Rehearses the upgrade that keeps the network going when validators go
# down (docs/resilience.md), on this machine, with the programs themselves:
# the one from before the change and the one with it, on one network.
#
#   deploy/rehearse-resilience.sh OLD_REF
#
# OLD_REF is a commit from before the change, such as the one the live
# validators run. The network is laid out like the live one: four launch
# seats at about 22.6% of the vote each, and two outside validators at about
# 7% and 2.5%. The 2.5% one runs the OLD program, like an operator who
# never updates. Then:
#
#   1. the new rules switch on at epoch FROM; the old validator stops
#      following and the rest go on,
#   2. seat 1 is killed; after six checkpoints it has left the vote,
#   3. seat 2 is killed too, which used to stop the network; it goes on,
#      and a payment still goes through.
#
# Everything lives in a fresh folder under /tmp and is stopped at the end.
set -euo pipefail
cd "$(dirname "$0")/.."

OLD_REF=${1:?usage: deploy/rehearse-resilience.sh OLD_REF (a commit from before the change)}
EPOCH=${EPOCH:-4}     # seconds between checkpoints
FROM=${FROM:-14}      # the epoch the new rules switch on
PORT=${PORT:-7401}    # seat 1 listens here, the rest on the next ports
WORK=$(mktemp -d /tmp/orien-rehearse-XXXX)
NET=$WORK/net
PIDS=()

stop_all() {
    for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait 2>/dev/null || true
    git worktree remove --force "$WORK/old-src" 2>/dev/null || true
}
trap stop_all EXIT

if git cat-file -e "$OLD_REF:crates/ledger/src/attendance.rs" 2>/dev/null; then
    echo "$OLD_REF already has the change; give a commit from before it"; exit 1
fi

echo "== building the new program and the one at $OLD_REF"
cargo build -q -p orien-cli
NEW=$PWD/target/debug/orien
git worktree add -q --detach "$WORK/old-src" "$OLD_REF"
(cd "$WORK/old-src" && CARGO_TARGET_DIR=${OLD_TARGET:-$WORK/old-target} cargo build -q -p orien-cli)
OLD=${OLD_TARGET:-$WORK/old-target}/debug/orien

$NEW devnet init --dir "$NET" --validators 4 --height 12 --epoch-seconds "$EPOCH" \
    --delegation-from 0 --base-port "$PORT" --name rehearse-resilience >/dev/null
G=$NET/genesis.json
$NEW keygen "$NET/validators/v5.key" --height 12 >/dev/null
$NEW keygen "$NET/validators/v6.key" --height 12 >/dev/null

# start NAME PROGRAM [extra arguments]
start() {
    local name=$1 program=$2; shift 2
    "$program" node -g "$G" -k "$NET/validators/$name.key" -d "$NET/data/$name" --no-auto-update "$@" \
        >"$NET/$name.log" 2>&1 &
    PIDS+=($!)
    eval "PID_$name=$!"
}
for n in 1 2 3 4; do start "v$n" "$NEW" --rehearse-resilience-from "$FROM"; done
start v5 "$NEW" --rehearse-resilience-from "$FROM" --listen "127.0.0.1:$((PORT + 4))"
start v6 "$OLD" --listen "127.0.0.1:$((PORT + 5))"

status() { $NEW status -g "$G" 2>/dev/null; }
epoch() { status | sed -n 's/^epoch \([0-9]*\),.*/\1/p'; }
wait_for_epoch() {
    local want=$1
    until [ "$(epoch || echo 0)" -ge "$want" ] 2>/dev/null; do sleep 1; done
}
show() { echo; echo "== $1"; status | sed -n '/^validators of epoch/,$p'; }

echo "== staking 210,000 behind v5 (new) and 75,000 behind v6 (old)"
sleep 2
$NEW stake -g "$G" -w "$NET/wallets/alice.wallet" --amount 210000 \
    --validator-key "$NET/validators/v5.key" --address "127.0.0.1:$((PORT + 4))" >/dev/null
$NEW stake -g "$G" -w "$NET/wallets/bob.wallet" --amount 75000 \
    --validator-key "$NET/validators/v6.key" --address "127.0.0.1:$((PORT + 5))" >/dev/null
until [ "$(status | grep -c 'staked by')" -ge 2 ]; do sleep 1; done
show "six validators, the old one among them, before the switch at epoch $FROM"

wait_for_epoch $((FROM + 8))
show "eight checkpoints after the switch: the old validator has stopped and left the vote"
grep -m1 "not following it" "$NET/v6.log" && echo "(v6's own log)"

kill "$PID_v1"
echo; echo "== seat 1 killed at epoch $(epoch)"
wait_for_epoch $(( $(epoch) + 8 ))
show "seat 1 down for eight checkpoints"

kill "$PID_v2"
at=$(epoch)
echo; echo "== seat 2 killed at epoch $at (the old rules stop here: 55% is left)"
wait_for_epoch $((at + 4))
$NEW send -g "$G" -w "$NET/wallets/alice.wallet" --to "$NET/wallets/carol.wallet" --amount 5 >/dev/null
show "seat 2 down too: checkpoints go on, and a payment went through"
echo; echo "rehearsal passed; logs are in $NET"
