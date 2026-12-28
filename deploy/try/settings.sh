# What the trial of orien 1.13.5 on validator 2 works with.
N=${N:-2}
UNIT=orien-validator@$N.service
BIN=${BIN:-/var/lib/orien/bin/orien}
DATA=${DATA:-/var/lib/orien/v$N/data}
PORT=${PORT:-710$N}
OLD_V=1.13.4
NEW_V=1.13.5
HOLD=${HOLD:-/usr/local/lib/orien/try-1.13.5}
API=${API:-https://orien.network/api/explorer/stats}
OLD_SHA=${OLD_SHA:-4ee602f11f1244f112da7282ff9e8aaf9394e51c6f6a4a9ddbb058389b7ed37f}
NEW_SHA=${NEW_SHA:-8e535e6203f4bf937e2fb769440e939e1839d242e7d132780cc5c955a46937b9}
GUARD=orien-try-guard
as_orien() { runuser -u orien -- env HOME=/var/lib/orien "$@"; }
sha() { sha256sum "$1" 2>/dev/null | cut -c1-64; }
note() { echo "$(date -u +%FT%TZ) $*" | tee -a "$HOLD/what-happened.txt"; }
# Swaps the program in whole, with the owner and rights the old one had.
put() {
    local owner group mode
    owner=$(stat -c %U "$BIN"); group=$(stat -c %G "$BIN"); mode=$(stat -c %a "$BIN")
    install -o "$owner" -g "$group" -m "$mode" "$1" "$BIN.try" && mv -f "$BIN.try" "$BIN"
}
answers() { as_orien "$HOLD/orien-$OLD_V" ping "127.0.0.1:$PORT" --wait "${1:-5}" >/dev/null 2>&1; }
# Seconds until it answers, or fails after $1 tries.
until_it_answers() {
    local start; start=$(date +%s.%N)
    for _ in $(seq 1 "$1"); do
        if answers 2; then echo "$(date +%s.%N) $start" | awk '{ printf "%.1f\n", $1 - $2 }'; return 0; fi
        sleep 0.5
    done
    return 1
}
# The new version writes this file when it finds its records older than what
# it has signed. The old version does not know the file and would sign on,
# maybe with a one-time key used before. So from then on nothing goes back.
records_old() { [ -e "$DATA/restored" ]; }
trial_log() { journalctl -u "$UNIT" --since "@$(cat "$HOLD/began")" --no-pager -o short-iso; }
# Whether it has said since the trial began that its records are up to date.
# Read to the end (no grep -q): with pipefail, a log cut short counts as a miss.
records_good() {
    [ -e "$HOLD/records-good" ] || { [ "$(trial_log 2>/dev/null | grep -c 'they are up to date')" -gt 0 ] && touch "$HOLD/records-good"; }
}
