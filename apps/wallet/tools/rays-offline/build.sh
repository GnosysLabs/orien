#!/bin/bash
# Usage: build.sh [--hot] [destination-directory] (Apple Silicon, local Market only).
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$tools/../../../.." && pwd)
cd "$root"
export ORIEN_GENESIS="$root/web/public/network/genesis.json"
export CARGO_TARGET_DIR="$root/apps/wallet/target"
market_target=${MARKET_TARGET_DIR:-"$root/target"}
name='Orien Wallet Rays Offline.app'
mode=""
if [[ ${1:-} == --hot ]]; then
    mode=--hot
    name='Orien Wallet Rays Hot Reload.app'
    shift
fi
dest="${1:-$CARGO_TARGET_DIR}/$name"
if [[ -e "$dest" ]]; then
    echo "Already exists: $dest" >&2
    exit 1
fi
cargo build --locked --target-dir "$market_target" --example rays_offline -p orien-market
python3 "$tools/prepare.py" "$mode"
(cd "$CARGO_TARGET_DIR/rays-offline-app" && cargo tauri build --target aarch64-apple-darwin --bundles app --no-sign -- --locked)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/$name"
ditto "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/bundle/macos/$name" "$app"
worker="$app/Contents/MacOS/rays-offline-market"
install -m 755 "$market_target/debug/examples/rays_offline" "$worker"
# WebKit needs the client entitlement even to display packaged pages.
# The child inherits the app sandbox. It uses stdio and a local-only router.
cat > "$work/base.plist" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>com.apple.security.app-sandbox</key><true/>
</dict></plist>
XML
sed 's|</dict>|<key>com.apple.security.network.client</key><true/></dict>|' "$work/base.plist" > "$work/app.plist"
sed 's|</dict>|<key>com.apple.security.inherit</key><true/></dict>|' "$work/base.plist" > "$work/child.plist"
if [[ $mode == --hot ]]; then
    # This Mac only. Grant read access solely to the checkout's UI folder.
    python3 - "$work/app.plist" "$root/apps/wallet/ui/" <<'PY'
import plistlib, sys
with open(sys.argv[1], 'rb') as f:
    entitlements = plistlib.load(f)
entitlements['com.apple.security.temporary-exception.files.absolute-path.read-only'] = [sys.argv[2]]
with open(sys.argv[1], 'wb') as f:
    plistlib.dump(entitlements, f)
PY
fi
codesign --force --sign - --identifier network.orien.rays.offline.market --timestamp=none --entitlements "$work/child.plist" "$worker"
codesign --force --sign - --timestamp=none --entitlements "$work/app.plist" "$app"
codesign --verify --strict --deep "$app"
"$app/Contents/MacOS/orien-wallet" --check-offline
"$app/Contents/MacOS/orien-wallet" --check-webview
mv "$app" "$dest"
echo "$dest"
