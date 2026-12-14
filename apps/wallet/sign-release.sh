#!/usr/bin/env bash
# Signs the update files of a --sign-later build with the Orien update key
# (asks for its password once) and writes latest.json (Mac, Windows, Linux;
# no Android). Local only: it publishes nothing.
set -euo pipefail
cd "$(dirname "$0")"
VERSION=${1:?version} OUT=${2:?release folder}
KEY=${ORIEN_UPDATE_KEY:-$HOME/.orien-release/wallet-update.key}
FILES=(Orien-Wallet.app.tar.gz Orien-Wallet-setup.exe Orien-Wallet.AppImage)
for f in "${FILES[@]}"; do [ -f "$OUT/$f" ] || { echo "missing $f"; exit 1; }; done
echo "Orien Wallet $VERSION: signing the update."
read -r -s -p "Password for the update key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD; echo
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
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
