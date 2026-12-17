#!/bin/bash
# Run as a dedicated, unprivileged collector with a pinned host key per observer.
# SSH aliases select trusted machines. The observer never chooses its own slot.
set -euo pipefail
slot=${1:?Observer slot 1, 2 or 3}
[[ "$slot" =~ ^[123]$ ]]
dir=${ORIEN_PUBLIC_PROBES:?Set the private directory shared with Market}
umask 027
tmp=$(mktemp "$dir/.probe-$slot.XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
# Read at most 64 KiB plus one byte, and never wait into the next sample period.
timeout 50s ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=6 \
    -o ClearAllForwardings=yes -o ForwardAgent=no "orien-probe-$slot" \
    'exec /usr/local/bin/public_probe /etc/orien/genesis.json "$HOME/observer.head"' \
    | head -c 65537 > "$tmp"
test "$(wc -c < "$tmp")" -le 65536
python3 - "$tmp" <<'PY'
import json, sys, time
with open(sys.argv[1]) as report:
    data = json.load(report)
if (not isinstance(data, dict) or not isinstance(data.get("network"), str)
    or type(data.get("epoch")) is not int or type(data.get("observed_at")) is not int
    or not 0 <= int(time.time()) - data["observed_at"] <= 120
    or not isinstance(data.get("answers"), dict)
    or data["epoch"] not in data["answers"].values()):
    raise SystemExit("Ignoring an incomplete or disconnected observation")
PY
chmod 640 "$tmp"
mv -fT "$tmp" "$dir/probe-$slot.json"
