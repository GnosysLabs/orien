#!/usr/bin/env bash
# Signs the update files of a --sign-later build with the Orien update key
# (asks for its password once) and writes latest.json (Mac, Windows, Linux;
# no Android). Local only: it publishes nothing.
#
#   bash sign-release.sh VERSION OUT          sign a finished --sign-later build
#   bash sign-release.sh --wait VERSION OUT   start it alongside
#       release.sh VERSION --sign-later: asks for the password straight away
#       (and checks it), then waits for the builds and signs the moment they
#       are done, so nobody waits on the password at the end.
set -euo pipefail
cd "$(dirname "$0")"
WAIT=0
[ "${1:-}" != "--wait" ] || { WAIT=1; shift; }
VERSION=${1:?version} OUT=${2:?release folder}
KEY=${ORIEN_UPDATE_KEY:-$HOME/.orien-release/wallet-update.key}
FILES=(Orien-Wallet.app.tar.gz Orien-Wallet-setup.exe Orien-Wallet.AppImage)
if [ $WAIT = 0 ]; then
    for f in "${FILES[@]}"; do [ -f "$OUT/$f" ] || { echo "missing $f"; exit 1; }; done
fi
echo "Orien Wallet $VERSION: signing the update."
CHECK=$(mktemp -d)
trap 'rm -rf "$CHECK"' EXIT
touch "$CHECK/started"
for try in 1 2 3; do
    read -r -s -p "Password for the update key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD; echo
    export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    # A typo shows up now, not after the builds.
    echo check > "$CHECK/check"
    if env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$CHECK/check" >/dev/null 2>&1; then
        break
    fi
    unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    [ $try = 3 ] && { echo "That password doesn't open the update key."; exit 1; }
    echo "That password doesn't open the update key. Try again."
done
if [ $WAIT = 1 ]; then
    echo "Password OK. Waiting for the builds (you can leave this window)..."
    # Only markers written after this window opened count, so an older
    # build's BUILT_OK is never signed. Gives up after 90 minutes.
    for _ in $(seq 1 1080); do
        if [ -f "$OUT/BUILD_FAILED" ] && [ "$OUT/BUILD_FAILED" -nt "$CHECK/started" ]; then
            echo "The build failed, so nothing was signed."; exit 1
        fi
        if [ -f "$OUT/BUILT_OK" ] && [ "$OUT/BUILT_OK" -nt "$CHECK/started" ] \
            && [ "$(cat "$OUT/BUILT_OK")" = "$VERSION" ]; then
            break
        fi
        sleep 5
    done
    [ -f "$OUT/BUILT_OK" ] && [ "$OUT/BUILT_OK" -nt "$CHECK/started" ] || { echo "No finished build after 90 minutes; nothing was signed."; exit 1; }
    for f in "${FILES[@]}"; do [ -f "$OUT/$f" ] || { echo "missing $f"; exit 1; }; done
    echo "Builds done. Signing."
fi
for f in "${FILES[@]}"; do
    rm -f "$OUT/$f.sig"
    env -u TAURI_SIGNING_PRIVATE_KEY cargo tauri signer sign -f "$KEY" "$OUT/$f" >/dev/null
    echo "signed $f"
done
unset TAURI_SIGNING_PRIVATE_KEY_PASSWORD
python3 - "$VERSION" "$OUT" <<'PY'
import json, sys, datetime
version, out = sys.argv[1:]
base = "https://orien.network/wallet"
sig = lambda n: open(f"{out}/{n}.sig").read()
p = lambda n: {"signature": sig(n), "url": f"{base}/{version}/{n}"}
json.dump({"version": version, "notes": f"Orien Wallet {version}",
  "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
  "platforms": {"darwin-aarch64": p("Orien-Wallet.app.tar.gz"), "windows-x86_64": p("Orien-Wallet-setup.exe"),
                "linux-x86_64": p("Orien-Wallet.AppImage")}}, open(f"{out}/latest.json", "w"), indent=2)
PY
echo "SIGNED_OK $VERSION. You can close this window."
