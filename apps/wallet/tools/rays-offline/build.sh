#!/bin/bash
# Build a standalone Apple Silicon copy with a local-only Market.
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$tools/../../../.." && pwd)
cd "$root"
export ORIEN_GENESIS="$root/web/public/network/genesis.json"
export CARGO_TARGET_DIR="$root/apps/wallet/target"
market_target=${MARKET_TARGET_DIR:-"$root/target"}
name='Orien Wallet Rays Offline.app'
dest="${1:-$CARGO_TARGET_DIR}/$name"
if [[ -e "$dest" ]]; then
    echo "Already exists: $dest" >&2
    exit 1
fi
cargo build --locked --target-dir "$market_target" --example rays_offline -p orien-market
python3 "$tools/prepare.py"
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
codesign --force --sign - --identifier network.orien.rays.offline.market --timestamp=none --entitlements "$work/child.plist" "$worker"
codesign --force --sign - --timestamp=none --entitlements "$work/app.plist" "$app"
codesign --verify --strict --deep "$app"
"$app/Contents/MacOS/orien-wallet" --check-offline
"$app/Contents/MacOS/orien-wallet" --check-webview
mv "$app" "$dest"
echo "$dest"
