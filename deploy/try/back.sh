#!/usr/bin/env bash
# Puts orien 1.13.4 back on this validator:  back.sh "why"
# Only the program changes. The data folder stays as it is: putting an older
# copy of that back could make the validator use a one-time key twice.
set -uo pipefail
. "$(dirname "$0")/settings.sh"
systemctl stop "$GUARD.timer" 2>/dev/null
stay() { note "DID NOT GO BACK (${1}): its records are marked old, and $OLD_V would sign on regardless; $NEW_V stays, and votes on nothing until it has a new key"; exit 1; }
if records_old; then stay "${1:-by hand}"; fi
[ "$(sha "$HOLD/orien-$OLD_V")" = "$OLD_SHA" ] || { note "CANNOT go back: the kept $OLD_V is damaged"; exit 1; }
# Stopped first: once it is, it cannot mark its records any more.
systemctl stop "$UNIT"
if records_old; then systemctl start "$UNIT"; stay "${1:-by hand}"; fi
put "$HOLD/orien-$OLD_V" || { systemctl start "$UNIT"; note "CANNOT go back: could not put the program in place"; exit 1; }
systemctl start "$UNIT"
if took=$(until_it_answers 120); then
    note "WENT BACK to $OLD_V (${1:-by hand}); answered after $took s"
else
    note "WENT BACK to $OLD_V (${1:-by hand}); no answer yet"; exit 1
fi
