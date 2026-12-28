#!/usr/bin/env bash
# Once a minute during the trial: writes down how the validator is doing,
# and goes back to 1.13.4 if it crashed, stopped answering, fell behind the
# network, never finished checking its records or takes far too much memory.
set -uo pipefail
. "$(dirname "$0")/settings.sh"
stop() { note "$1"; systemctl stop "$GUARD.timer"; exit 0; }
[ "$(sha "$BIN")" = "$NEW_SHA" ] || stop "another version is installed now; watching ended"
age=$(( $(date +%s) - $(cat "$HOLD/began") ))
[ "$age" -lt 129600 ] || stop "36 hours are over; watching ended"
# Stopped by someone on purpose: leave it alone.
state=$(systemctl is-active "$UNIT"); [ "$state" != inactive ] || exit 0

# count NAME yes|no : how many times in a row it has been yes
count() {
    local file="$HOLD/count-$1" seen=0
    [ "$2" = no ] || seen=$(( $(cat "$file" 2>/dev/null || echo 0) + 1 ))
    echo "$seen" | tee "$file"
}
crashes=$(systemctl show -p NRestarts --value "$UNIT"); crashes=$(( ${crashes:-0} - $(cat "$HOLD/restarts" 2>/dev/null || echo 0) ))
asked=$(date +%s%N); answered=no; answers "${WAIT:-20}" && answered=yes
took=$(( ($(date +%s%N) - asked) / 1000000 ))
pid=$(systemctl show -p MainPID --value "$UNIT")
memory=$(awk '/^VmRSS/ { print $2 }' "/proc/$pid/status" 2>/dev/null)
threads=$(awk '/^Threads/ { print $2 }' "/proc/$pid/status" 2>/dev/null)
maps=$(wc -l < "/proc/$pid/maps" 2>/dev/null)
files=$(ls "/proc/$pid/fd" 2>/dev/null | wc -l)
cpu=$(awk '{ print int(($14 + $15) / 100) }' "/proc/$pid/stat" 2>/dev/null)
health=$(as_orien "$BIN" validator health --data "$DATA" --offline 2>/dev/null)
epoch=$(sed -n 's/^Epoch  *\([0-9]*\).*/\1/p' <<<"$health")
open=$(sed -n 's/^Connections  *\([0-9]*\) of [0-9]* open, peak \([0-9]*\).*/\1,\2/p' <<<"$health")
records=waiting; ! records_good || records=good; ! records_old || records=OLD
network=
if [ $(( $(date +%s) / 60 % ${EVERY:-5} )) = 0 ]; then
    network=$(curl -s -m 10 "$API" | sed -n 's/.*"epoch":\([0-9]*\),"epoch_seconds".*/\1/p')
fi
[ -s "$HOLD/minutes.csv" ] || echo "time,state,answered,ms,crashes,records,epoch,network_epoch,memory_kb,threads,maps,files,cpu_s,open,peak" > "$HOLD/minutes.csv"
echo "$(date -u +%FT%TZ),$state,$answered,$took,$crashes,$records,$epoch,$network,$memory,$threads,$maps,$files,$cpu,${open:-,}" >> "$HOLD/minutes.csv"

if [ "$records" = OLD ]; then
    # Said once. It carries on by itself with a new key; see settings.sh.
    [ -e "$HOLD/said-old" ] || { note "ITS RECORDS ARE MARKED OLD: $(tr -d '\n' < "$DATA/restored" | cut -c1-600)"; touch "$HOLD/said-old"; }
    exit 0
fi
[ "$crashes" -lt 1 ] || exec bash "$HOLD/back.sh" "it stopped by itself $crashes time(s)"
[ "$records" = good ] || [ "$age" -lt "${CHECK_MOST:-600}" ] || exec bash "$HOLD/back.sh" "it did not finish checking its records in $age s"
[ "$(count silent "$([ $answered = yes ] && echo no || echo yes)")" -lt 4 ] || exec bash "$HOLD/back.sh" "no answer 4 minutes in a row"
[ "$(count memory "$([ "${memory:-0}" -gt 3000000 ] && echo yes || echo no)")" -lt 5 ] || exec bash "$HOLD/back.sh" "over 3 GB of memory for 5 minutes"
if [ -n "$network" ] && [ -n "$epoch" ]; then
    [ "$(count behind "$([ "$network" -gt "$epoch" ] && echo yes || echo no)")" -lt 3 ] || exec bash "$HOLD/back.sh" "behind the network for 3 checks in a row (at $epoch, the network at $network)"
fi
exit 0
