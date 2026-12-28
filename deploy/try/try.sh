#!/usr/bin/env bash
# Puts the trial build on this server's validator and starts the guard.
# Changes nothing unless every check before it passes.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/settings.sh"
fail() { echo "STOPPED, nothing changed: $*"; exit 1; }
echo "== $(date -u +%FT%TZ) $(hostname)"
[ "$(id -u)" = 0 ] || fail "not root"
[ "$(systemctl is-active "$UNIT")" = active ] || fail "$UNIT is not running here"
running=$(systemctl list-units --no-legend --plain --state=running 'orien-validator@*' | wc -l)
[ "$running" = 1 ] || fail "$running validators run here, not one"
systemctl show -p ExecStart --value "$UNIT" | grep -q "path=$BIN " || fail "the service starts another program"
systemctl show -p ExecStart --value "$UNIT" | grep -q -- "-d $DATA " || fail "the service uses another data folder"
pid=$(systemctl show -p MainPID --value "$UNIT")
[ "$(sha "$BIN")" = "$OLD_SHA" ] || fail "the program in place is not the published $OLD_V"
[ "$(sha "/proc/$pid/exe")" = "$OLD_SHA" ] || fail "the running program is not the published $OLD_V"
[ "$(sha "$HERE/orien-$NEW_V")" = "$NEW_SHA" ] || fail "the new program arrived damaged"
[ "$(sha "$HERE/orien-$OLD_V")" = "$OLD_SHA" ] || fail "the old program arrived damaged"
[ ! -e "$HOLD" ] || fail "$HOLD is already there"
[ -d "$DATA" ] || fail "no data folder at $DATA"
for file in restored fresh.key; do [ ! -e "$DATA/$file" ] || fail "$DATA/$file is already there"; done

echo "== this server"
echo "processors $(nproc), kernel $(uname -r), $(ldd --version 2>/dev/null | head -1)"
free -m | sed -n 1,2p; df -h "$DATA" | tail -1
systemctl show -p LimitNOFILE -p TasksMax -p NRestarts -p ActiveEnterTimestamp "$UNIT"
echo "== before, on $OLD_V"
grep -E '^(VmRSS|VmHWM|Threads)' "/proc/$pid/status"
echo "keys: $(cd "$DATA" && for file in leaf-*; do printf '%s=%s ' "$file" "$(od -An -tu4 "$file" | tr -d ' ')"; done)"
as_orien "$BIN" validator health --data "$DATA" --offline
last=$(journalctl -u "$UNIT" --since -3h -o short-unix --no-pager | grep 'begins' | tail -1)
echo "last checkpoint: $last"
since=$(( $(date +%s) - $(cut -d. -f1 <<<"${last:-0}") ))
[ "$since" -ge "${SOON:-20}" ] && [ "$since" -le "${CALM:-1200}" ] || fail "it is $since s since the last checkpoint, not a calm moment"

install -d -m 755 "$HOLD"
install -m 755 "$HERE/orien-$OLD_V" "$HERE/orien-$NEW_V" "$HERE/back.sh" "$HERE/guard.sh" "$HOLD/" && install -m 644 "$HERE/settings.sh" "$HOLD/" || fail "could not set up $HOLD"
version=$(as_orien "$HOLD/orien-$NEW_V" --version) && [ "$version" = "orien $NEW_V" ] || { rm -r "$HOLD"; fail "the new program does not run here: $version"; }
answers 10 || { rm -r "$HOLD"; fail "the validator does not answer even now"; }

echo "== the swap"
date +%s > "$HOLD/began"
put "$HOLD/orien-$NEW_V" || { put "$HOLD/orien-$OLD_V"; fail "could not put the new program in place"; }
systemctl restart "$UNIT"
if took=$(until_it_answers 120); then note "$NEW_V is running; answered after $took s"; else exec bash "$HOLD/back.sh" "$NEW_V did not answer after starting"; fi
pid=$(systemctl show -p MainPID --value "$UNIT")
[ "$(sha "/proc/$pid/exe")" = "$NEW_SHA" ] || exec bash "$HOLD/back.sh" "the running program is not the new one"
[ "$(systemctl show -p NRestarts --value "$UNIT")" = 0 ] || exec bash "$HOLD/back.sh" "$NEW_V stopped by itself while starting"
echo 0 > "$HOLD/restarts"
systemd-run --quiet --unit="$GUARD" --description="Watch the trial of orien $NEW_V" --on-active=60 --on-unit-active=60 --timer-property=AccuracySec=5s /bin/bash "$HOLD/guard.sh" \
    || exec bash "$HOLD/back.sh" "the guard could not be started"

echo "== after ${SETTLE:-75} seconds"
sleep "${SETTLE:-75}"
trial_log | grep -v ' applied \| signed ' | tail -40
if records_old; then echo "!! ITS RECORDS ARE MARKED OLD"; elif records_good; then echo "its records are up to date"; else echo "!! still checking its records"; fi
grep -E '^(VmRSS|VmHWM|Threads)' "/proc/$pid/status"
as_orien "$BIN" validator health --data "$DATA" --offline
systemctl show -p NRestarts --value "$UNIT"; systemctl list-timers --no-pager "$GUARD.timer"
tail -3 "$HOLD/minutes.csv"; cat "$HOLD/what-happened.txt"
