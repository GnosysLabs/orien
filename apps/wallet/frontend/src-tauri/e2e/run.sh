#!/bin/bash
# End-to-end run of Orien Wallet 2.0's exchange on test coins only:
# a local solana-test-validator (with orien-lock and orien-book), a local
# Orien devnet and a local Market, all started here and stopped at the end.
# Nothing touches mainnet, orien.network, ~/.orien or the Keychain.
#
#   apps/wallet/frontend/src-tauri/e2e/run.sh [case numbers...]   (default: all)
#
# Needs solana-test-validator and cargo-build-sbf (Solana's tools) on PATH.
# E2E_DIR picks the working folder (default: a new one under $TMPDIR).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
TAURI="$(cd "$HERE/.." && pwd)"
REPO="$(cd "$TAURI/../../../.." && pwd)"
DIR="${E2E_DIR:-$(mktemp -d "${TMPDIR:-/tmp}/orien-e2e.XXXXXX")}"
mkdir -p "$DIR"
DIR="$(cd "$DIR" && pwd)"
export CARGO_INCREMENTAL=0

LOCK_ID=99zcMPAgZwXxoLDwor424zro9BGMATTsMk8djqov2qKf   # DEVNET_LOCK_PROGRAM
BOOK_ID=5CjV4BhYX4kEydMEmKgX75fiAo8etX4mUxQfyheM6tDP   # DEVNET_BOOK_PROGRAM
SOL_PORT=18899
ORIEN_PORT=17101
MARKET_PORT=17277

PIDS=()
stop_all() {
  for pid in "${PIDS[@]:-}"; do
    [ -n "$pid" ] && kill "$pid" 2>/dev/null || true
  done
  sleep 1
  for pid in "${PIDS[@]:-}"; do
    [ -n "$pid" ] && kill -9 "$pid" 2>/dev/null || true
  done
  # The test ledger and the networks' state are big and made here only.
  rm -rf "$DIR/ledger" "$DIR/orien/validator-"*/data 2>/dev/null || true
}
trap stop_all EXIT

echo "== working in $DIR"

# --- Programs: built from this repo ------------------------------------------
if [ ! -f "$DIR/sbf/out/orien_lock.so" ] || [ ! -f "$DIR/sbf/out/orien_book.so" ]; then
  echo "== building orien-lock and orien-book"
  for p in orien-lock orien-book; do
    (cd "$REPO/programs/$p" && CARGO_TARGET_DIR="$DIR/sbf/target" cargo-build-sbf --sbf-out-dir "$DIR/sbf/out" >"$DIR/sbf-$p.log" 2>&1)
  done
  rm -rf "$DIR/sbf/target"
fi

echo "== building orien and orien-market"
(cd "$REPO" && cargo build -q -p orien-cli -p orien-market)
ORIEN="$REPO/target/debug/orien"
MARKET="$REPO/target/debug/orien-market"

# --- Solana ------------------------------------------------------------------
echo "== starting solana-test-validator"
solana-test-validator --ledger "$DIR/ledger" --rpc-port $SOL_PORT --faucet-port 19900 \
  --bind-address 127.0.0.1 --quiet --reset \
  --bpf-program $LOCK_ID "$DIR/sbf/out/orien_lock.so" \
  --bpf-program $BOOK_ID "$DIR/sbf/out/orien_book.so" >"$DIR/solana.log" 2>&1 &
PIDS+=($!)
SOL="http://127.0.0.1:$SOL_PORT"
for _ in $(seq 60); do
  curl -s "$SOL" -H 'content-type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"getHealth"}' | grep -q '"ok"' && break
  sleep 1
done

# --- Orien -------------------------------------------------------------------
echo "== starting a local Orien network"
# orien keeps its files under ~/.orien: here, never the real one.
mkdir -p "$DIR/home"
orien() { HOME="$DIR/home" "$ORIEN" "$@"; }
rm -rf "$DIR/orien"
# An hour per checkpoint, as on the real network.
orien devnet init --dir "$DIR/orien" --validators 4 --base-port $ORIEN_PORT --epoch-seconds 3600 >"$DIR/orien-init.log"
HOME="$DIR/home" "$ORIEN" devnet run --dir "$DIR/orien" >"$DIR/orien.log" 2>&1 &
PIDS+=($!)
GENESIS="$DIR/orien/genesis.json"
for _ in $(seq 60); do
  orien balance -g "$GENESIS" "$(orien wallet address "$DIR/orien/wallets/alice.wallet" 2>/dev/null | tail -1)" >/dev/null 2>&1 && break
  sleep 1
done
CAROL="$(orien wallet address "$DIR/orien/wallets/carol.wallet" | tail -1)"

# --- Market ------------------------------------------------------------------
echo "== starting the Market"
# Its filler key, which claims buy orders' parts on Solana: made here, test SOL only.
solana-keygen new --no-bip39-passphrase --silent --force -o "$DIR/relayer.json" >/dev/null
RELAYER="$(solana-keygen pubkey "$DIR/relayer.json")"
curl -s "$SOL" -H 'content-type: application/json' \
  -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"requestAirdrop\",\"params\":[\"$RELAYER\",10000000000]}" >/dev/null
rm -f "$DIR/market.db"*
(cd "$DIR" && HOME="$DIR/home" exec "$MARKET" --db "$DIR/market.db" --listen 127.0.0.1:$MARKET_PORT --origin http://127.0.0.1:$MARKET_PORT \
  --genesis "$GENESIS" --address "$CAROL" --support "" \
  --book-program $BOOK_ID --solana-rpc "$SOL" --solana-relayer-key "$DIR/relayer.json" >"$DIR/market.log" 2>&1) &
PIDS+=($!)
for _ in $(seq 60); do
  curl -s "http://127.0.0.1:$MARKET_PORT/api/market/swaps" >/dev/null && break
  sleep 1
done

# --- The cases ---------------------------------------------------------------
echo "== running the cases (the wallet engine, as the app runs it)"
export E2E_DIR="$DIR" E2E_SOLANA="$SOL" E2E_GENESIS="$GENESIS" \
  E2E_MARKET="http://127.0.0.1:$MARKET_PORT/api/market" E2E_MARKET_LOG="$DIR/market.log" \
  E2E_ALICE="$DIR/orien/wallets/alice.wallet" E2E_CASES="${*:-}"
set +e
(cd "$TAURI" && cargo test -q --bin orien-wallet exchange_cmd::e2e -- --ignored --nocapture --test-threads 1) 2>&1 | tee "$DIR/cases.log"
STATUS=${PIPESTATUS[0]}
set -e
echo
echo "== results"
sed -n '/^RESULTS/,/^END RESULTS/p' "$DIR/cases.log"
echo "Logs: $DIR (solana.log, orien.log, market.log, cases.log)"
exit $STATUS
