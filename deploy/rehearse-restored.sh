#!/usr/bin/env bash
# Rehearses the check a validator makes before it signs, and its recovery
# from an old backup (docs/resilience.md), on this machine, with the programs
# themselves: the one from before the change and the one with it, on one
# network.
#
#   deploy/rehearse-restored.sh OLD_REF
#
# OLD_REF is a commit from before the change, such as the one the live
# validators run. Four launch seats and one outside validator start on the
# OLD program. Then:
#
#   1. the outside one updates; the others can't tell it what they have seen
#      from it, and it signs on all the same,
#   2. its folder is put back to a backup; it finds out, votes on nothing,
#      gets a new key with only old validators around it, and keeps its stake,
#   3. the seats update one by one, and each signs on,
#   4. all five are killed at the same moment and start again,
#   5. seat 1 is put back to a backup, and recovers as well.
#
# Everything lives in a fresh folder under /tmp and is stopped at the end.
set -euo pipefail
cd "$(dirname "$0")/.."

OLD_REF=${1:?usage: deploy/rehearse-restored.sh OLD_REF (a commit from before the change)}
EPOCH=${EPOCH:-6}     # seconds between checkpoints
PORT=${PORT:-7501}    # seat 1 listens here, the rest on the next ports
WORK=$(mktemp -d /tmp/orien-restored-XXXX)
NET=$WORK/net
declare -A PID

stop_all() {
    for pid in "${PID[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait 2>/dev/null || true
    git worktree remove --force "$WORK/old-src" 2>/dev/null || true
}
trap stop_all EXIT

if git cat-file -e "$OLD_REF:crates/net/src/node/restored.rs" 2>/dev/null; then
    echo "$OLD_REF already has the change; give a commit from before it"; exit 1
fi

# OLD_TARGET keeps the old program's build for the next time.
echo "== building the new program and the one at $OLD_REF"
cargo build --release -q -p orien-cli
NEW=${CARGO_TARGET_DIR:-$PWD/target}/release/orien
git worktree add -q --detach "$WORK/old-src" "$OLD_REF"
(cd "$WORK/old-src" && CARGO_TARGET_DIR=${OLD_TARGET:-$WORK/old-target} cargo build --release -q -p orien-cli)
OLD=${OLD_TARGET:-$WORK/old-target}/release/orien

$NEW devnet init --dir "$NET" --validators 4 --height 12 --epoch-seconds "$EPOCH" \
    --delegation-from 0 --base-port "$PORT" --name rehearse-restored >/dev/null
G=$NET/genesis.json
$NEW keygen "$NET/validators/v5.key" --height 12 >/dev/null

# start NAME PROGRAM: its log goes on in the same file.
start() {
    local name=$1 program=$2 listen=()
    [ "$name" = v5 ] && listen=(--listen "127.0.0.1:$((PORT + 4))")
    "$program" node -g "$G" -k "$NET/validators/$name.key" -d "$NET/data/$name" --no-auto-update "${listen[@]}" \
        >>"$NET/$name.log" 2>&1 &
    PID[$name]=$!
}
stop() { kill "$2" "${PID[$1]}"; wait "${PID[$1]}" 2>/dev/null || true; }

status() { $NEW status -g "$G" 2>/dev/null; }
epoch() { status | sed -n 's/^epoch \([0-9]*\),.*/\1/p'; }
fail() { echo "FAILED: $1; logs are in $NET"; exit 1; }
# until_true SECONDS WHAT COMMAND...
until_true() {
    local end=$((SECONDS + $1)) what=$2; shift 2
    until "$@"; do [ "$SECONDS" -lt "$end" ] || fail "$what"; sleep 0.3; done
}
reached() { [ "$(epoch || echo 0)" -ge "$1" ] 2>/dev/null; }
epochs_go_by() { until_true $((60 + $1 * EPOCH * 2)) "checkpoints go on" reached $(( $(epoch) + $1 )); }
# How often a log holds a line: said NAME TEXT
said() { grep -c -- "$2" "$NET/$1.log" || true; }
more() { [ "$(said "$1" "$2")" -gt "$3" ]; }
pay() {
    $NEW send -g "$G" -w "$NET/wallets/alice.wallet" --to "$NET/wallets/carol.wallet" --amount 5 >/dev/null \
        || fail "a payment goes through ($1)"
    echo "   a payment went through ($1)"
}
OLD_RECORDS="RECORDS ARE OLD"
update() {
    local before; before=$(said "$1" "they are up to date")
    stop "$1" -TERM; start "$1" "$NEW"
    until_true 60 "$1 finds its records up to date" more "$1" "they are up to date" "$before"
    [ "$(said "$1" "$OLD_RECORDS")" = 0 ] || fail "$1 takes its own records for old"
    grep "they are up to date" "$NET/$1.log" | tail -1
}
put_back() {
    local name=$1 fresh; fresh=$(said "$name" "fresh key tree")
    cp -a "$NET/data/$name" "$WORK/backup-$name"
    epochs_go_by 2; pay "after the backup of $name"
    stop "$name" -KILL
    mv "$NET/data/$name" "$WORK/original-$name"; mv "$WORK/backup-$name" "$NET/data/$name"
    echo "   $name is back at the backup, in epoch $(epoch)"
    start "$name" "$NEW"
    until_true 60 "$name finds its records old" more "$name" "$OLD_RECORDS" 0
    grep "$OLD_RECORDS" "$NET/$name.log" | head -1
    pay "while $name is silent"
    until_true $((60 + 5 * EPOCH)) "$name gets a new key" more "$name" "fresh key tree" "$fresh"
    grep "names its new key\|fresh key tree" "$NET/$name.log" | tail -2
    [ ! -e "$NET/data/$name/restored" ] || fail "$name is done"
    epochs_go_by 2; pay "after the recovery of $name"
}

for n in 1 2 3 4 5; do start "v$n" "$OLD"; done
sleep 2
$NEW stake -g "$G" -w "$NET/wallets/alice.wallet" --amount 210000 \
    --validator-key "$NET/validators/v5.key" --address "127.0.0.1:$((PORT + 4))" >/dev/null
staked() { [ "$(status | grep -c 'staked by')" -ge 1 ]; }
until_true 60 "v5 is chosen" staked
epochs_go_by 1

echo; echo "== 1. v5 updates, the only one so far"; update v5
echo; echo "== 2. v5 is put back to a backup"; put_back v5
staked || fail "the stake behind v5 is still there"
echo; echo "== 3. the seats update one by one"
for n in 1 2 3 4; do update "v$n"; done
epochs_go_by 1; pay "all updated"
echo; echo "== 4. all five are killed at the same moment"
for n in 1 2 3 4 5; do kill -KILL "${PID[v$n]}"; done
wait 2>/dev/null || true
for n in 1 2 3 4 5; do start "v$n" "$NEW"; done
epochs_go_by 2; pay "all restarted"
for n in 1 2 3 4; do [ "$(said "v$n" "$OLD_RECORDS")" = 0 ] || fail "v$n takes its own records for old"; done
echo; echo "== 5. seat 1 is put back to a backup"; put_back v1
echo; status | sed -n '/^validators of epoch/,$p'
echo; echo "rehearsal passed; logs are in $NET"
