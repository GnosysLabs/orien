#!/bin/bash
# TEMPORARY diagnostic, not for merging. Builds the sample-data preview twice,
# with main's Data rain (old) and with the self-healing one (new), and runs
# rain-test3.swift on each. Run from a throwaway worktree of this branch.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=${1:-$HOME/Dev/Orien/_rain-test}
mkdir -p "$OUT"
RAIN=src/features/looks/Rain.svelte
pnpm install --frozen-lockfile >/dev/null
node scripts/preview.mjs >/dev/null
cp "dist/Orien Wallet 2.0 Preview.html" "$OUT/preview-new.html"
git show 5089528:apps/wallet/frontend/$RAIN > $RAIN
node scripts/preview.mjs >/dev/null
cp "dist/Orien Wallet 2.0 Preview.html" "$OUT/preview-old.html"
git checkout -- $RAIN
swift scripts/rain-check/rain-test3.swift "$OUT/preview-old.html" "$OUT" old
swift scripts/rain-check/rain-test3.swift "$OUT/preview-new.html" "$OUT" new
