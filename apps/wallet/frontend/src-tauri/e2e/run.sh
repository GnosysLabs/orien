#!/bin/bash
# End-to-end run of Orien Wallet 2.0's exchange on test coins only:
# a local solana-test-validator (with orien-lock and orien-book), a local
# Orien devnet and a local Market, all started here and stopped at the end.
# Nothing is sent to mainnet (only the programs are read from it), and
# nothing touches orien.network, ~/.orien or the Keychain.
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

# The programs as deployed on mainnet, at their mainnet ids: read (never
# written) from mainnet with `solana program dump`, so the run uses the very
# bytes buyers and sellers use. E2E_BUILT=1 builds them from this repo instead
# (they matched the dumps byte for byte on 2026-12-14).
LOCK_ID=DAeXj31NAoSgno7SiFX7t4tWoMDBtpN9rn8c2X7WNtYE    # MAINNET_LOCK_PROGRAM
BOOK_ID=91kXkHE87VAvHr52oKrXcMyycSc1jkyYrSgWLMAuMCdD    # MAINNET_BOOK_PROGRAM
ORDER_ID=2HnMh1nAs5cShirEhk726KjBiQr4sxxMNv2qapjdYKN9   # orien-order, as the Market lists it
SOL_PORT=18899
ORIEN_PORT=17101
MARKET_PORT=17277

PIDS=()
stop_all() {
  for f in "$DIR"/market-*.pid; do [ -f "$f" ] && PIDS+=($(cat "$f")); done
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

# --- Programs -------------------------------------------------------------------
PROGRAMS="$DIR/mainnet"
if [ "${E2E_BUILT:-}" = 1 ]; then
  PROGRAMS="$DIR/sbf/out"
  if [ ! -f "$PROGRAMS/orien_lock.so" ] || [ ! -f "$PROGRAMS/orien_book.so" ] || [ ! -f "$PROGRAMS/orien_order.so" ]; then
    echo "== building orien-lock, orien-book and orien-order"
    for p in orien-lock orien-book orien-order; do
      (cd "$REPO/programs/$p" && CARGO_TARGET_DIR="$DIR/sbf/target" cargo-build-sbf --sbf-out-dir "$PROGRAMS" >"$DIR/sbf-$p.log" 2>&1)
    done
    rm -rf "$DIR/sbf/target"
  fi
else
  mkdir -p "$PROGRAMS"
  for p in lock:$LOCK_ID book:$BOOK_ID order:$ORDER_ID; do
    [ -f "$PROGRAMS/orien_${p%%:*}.so" ] || solana program dump -u https://api.mainnet-beta.solana.com "${p#*:}" "$PROGRAMS/orien_${p%%:*}.so" >/dev/null
  done
fi
shasum -a 256 "$PROGRAMS"/orien_*.so

echo "== building orien and orien-market"
(cd "$REPO" && cargo build -q -p orien-cli -p orien-market)
BUILT="${CARGO_TARGET_DIR:-$REPO/target}/debug"
ORIEN="$BUILT/orien"
MARKET="$BUILT/orien-market"

# --- Solana ------------------------------------------------------------------
echo "== starting solana-test-validator"
solana-test-validator --ledger "$DIR/ledger" --rpc-port $SOL_PORT --faucet-port 19900 \
  --bind-address 127.0.0.1 --quiet --reset \
  --bpf-program $LOCK_ID "$PROGRAMS/orien_lock.so" \
  --bpf-program $BOOK_ID "$PROGRAMS/orien_book.so" \
  --bpf-program $ORDER_ID "$PROGRAMS/orien_order.so" >"$DIR/solana.log" 2>&1 &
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
# An hour per checkpoint, as on the real network. ORN can be locked for sale
# from its first epoch.
orien devnet init --dir "$DIR/orien" --validators 4 --base-port $ORIEN_PORT --epoch-seconds 3600 --sales-from 0 >"$DIR/orien-init.log"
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
# What it seals the secrets of locked sell orders with, beside that key.
(umask 077 && head -c 32 /dev/urandom | od -An -vtx1 | tr -d ' \n' >"$DIR/sale-key")
curl -s "$SOL" -H 'content-type: application/json' \
  -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"requestAirdrop\",\"params\":[\"$RELAYER\",10000000000]}" >/dev/null
CASES="${*:-1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25}"
rm -rf "$DIR"/market*.db* "$DIR"/market*.data "$DIR"/market*.pid "$DIR"/market*.log
# A Market per case, so no case's buyer plans across another's offers, all
# on the one Solana and Orien network. Each is started by a script of its
# own (`market-start.sh N`), so a case can stop its Market and start it
# again on the same database and port (a blip); its process id is kept in
# market-N.pid, which the cleanup reads too. Each has a data folder of its
# own: only one program at a time sells the locked ORN of a folder's Market.
cat >"$DIR/market-start.sh" <<START
#!/bin/bash
cd "$DIR"
N=\$1; PORT=\$(( $MARKET_PORT + \$1 ))
mkdir -p "$DIR/market-\$N.data"
HOME="$DIR/home" "$MARKET" --db "$DIR/market-\$N.data/market.db" --listen 127.0.0.1:\$PORT --origin http://127.0.0.1:\$PORT \\
  --genesis "$GENESIS" --address "$CAROL" --support "" \\
  --book-program $BOOK_ID --solana-rpc "$SOL" --solana-fallback none --solana-relayer-key "$DIR/relayer.json" >>"$DIR/market-\$N.log" 2>&1 &
echo \$! >"$DIR/market-\$N.pid"
for _ in \$(seq 60); do
  curl -s "http://127.0.0.1:\$PORT/api/market/swaps" >/dev/null && exit 0
  sleep 0.5
done
exit 1
START
cat >"$DIR/market-stop.sh" <<STOP
#!/bin/bash
N=\$1; PORT=\$(( $MARKET_PORT + \$1 ))
[ -f "$DIR/market-\$N.pid" ] && kill \$(cat "$DIR/market-\$N.pid") 2>/dev/null
for _ in \$(seq 40); do
  curl -s "http://127.0.0.1:\$PORT/api/market/swaps" >/dev/null || exit 0
  sleep 0.25
done
STOP
chmod +x "$DIR/market-start.sh" "$DIR/market-stop.sh"
STARTS=()
for n in $CASES; do "$DIR/market-start.sh" "$n" & STARTS+=($!); done
for pid in "${STARTS[@]}"; do wait "$pid"; done

# --- The cases ---------------------------------------------------------------
echo "== running the cases (the wallet engine, as the app runs it)"
export E2E_DIR="$DIR" E2E_SOLANA="$SOL" E2E_GENESIS="$GENESIS" \
  E2E_MARKET_PORT="$MARKET_PORT" E2E_ALICE="$DIR/orien/wallets/alice.wallet" E2E_CASES="$CASES"
# Built as the packaged app is, since a dev build never takes the wallet's
# writer (`payments::available`), with an empty page for its window.
mkdir -p "$DIR/page"
echo "<!doctype html>" >"$DIR/page/index.html"
export TAURI_CONFIG="{\"build\":{\"frontendDist\":\"$DIR/page\"}}"
# Every wallet of the run is in this one process, and takes turns at one list
# lock, with its password being stretched inside: unoptimised that takes
# seconds, and the wallets would wait minutes for each other.
FAST=()
for name in argon2 blake2 curve25519-dalek ed25519-dalek sha2 orien-crypto orien-ledger orien-net orien-swap; do
    FAST+=(--config "profile.dev.package.$name.opt-level=3")
done
set +e
(cd "$TAURI" && cargo test "${FAST[@]}" -q --lib --features tauri/custom-protocol exchange_cmd::e2e -- --ignored --nocapture --test-threads 1) 2>&1 | tee "$DIR/cases.log"
STATUS=${PIPESTATUS[0]}
set -e
echo
echo "== results"
sed -n '/^RESULTS/,/^END RESULTS/p' "$DIR/cases.log"
# A run that found no cases to run is not a pass.
grep -q '^END RESULTS' "$DIR/cases.log" || { echo "No results: the cases didn't run to the end." >&2; [ "$STATUS" != 0 ] || STATUS=1; }
echo "Logs: $DIR (solana.log, orien.log, market-N.log, cases.log)"
exit $STATUS
