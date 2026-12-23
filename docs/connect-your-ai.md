# Connect your AI

Lets an AI app on the same computer (Claude, Codex, Cursor…) look after its owner's Exchange orders through Orien Wallet: read the market and the wallet's orders, place, reprice and cancel them, and trade at once. Desktop only, and off until the person connects an app in Settings, Connect your AI.

## How it fits together

```
AI app ──stdio (MCP)──> orien-wallet --mcp <app> ──127.0.0.1:47211 /ai──> the running wallet
```

All under `apps/wallet/frontend/src-tauri/src`:

- `ai/connect.rs` adds an entry to the AI app's own settings file: this program, started with `--mcp <app>`. The entry holds no secret, so sharing that file gives nothing away.
- `ai/stdio.rs` is what the AI app starts. It opens no window and holds no wallet key. It speaks MCP on standard input and output, and passes each call to the running wallet.
- `ai.rs` in the running wallet decides: is the app connected, is this allowed, is it within the limits, must the person be asked. Then it has it done, and writes it down.
- `exchange_cmd/ai.rs` holds the Exchange tools. They use the same code as the Exchange page.

The window's side is `features/settings/ConnectAi.svelte` (the settings page) and `desktop/AiAsk.svelte` (the question before an order).

## The connection

Connecting an app makes a random 32-byte key, kept as `<profile folder>/ai-keys/<app>` (readable by this user only). `--mcp <app>` reads it and sends it with each call; the wallet keeps only its hash, in `ai.json`. Disconnecting removes both, and the entry in the app's settings.

Another program running as the same user could read that key, as it could read the AI app's own files. That is why a key opens no more than the tools below, within the person's limits, and why the wallet's password never leaves the wallet.

`POST /ai` on `bridge::port()`, with `X-Orien-AI: <app>` and `X-Orien-AI-Key: <hex>`. A request that names an `Origin` is refused: web pages can't use it.

```
{ "tool": "place_order", "args": {…}, "client": "claude-ai 1.2" }
→ { "answer": <any JSON> }   or   { "refused": "Why, in plain words." }
```

`{ "tool": null }` asks nothing and only says the app started, for "Last used" in Settings.

AI apps give up on a call after a minute or so, while repricing a buy order takes longer. So a change that isn't finished after 45 seconds is answered with `"status": "working"` and a number, and `check_action` follows it. The same call sent again within two minutes gives the first one's outcome and never places a second order.

## The tools

| Tool | Needs |
| --- | --- |
| `wallet_status`, `market`, `my_orders`, `my_trades`, `check_action` | Look |
| `place_order`, `trade_now`, `reprice_order`, `cancel_order` | Trade |

There is no tool that sends coins, swaps, stakes, spends Rays, shows recovery words or a password, reads messages or Community, or changes these settings. Keep it so: what isn't there can't be talked into being used.

No name or word another person wrote is ever in an answer: only numbers and the wallet's own sentences. A stranger could otherwise write instructions for someone's AI into their name or a post. `no_words_of_other_people_are_told` checks it.

## Permissions

Look is always on for a connected app. Trade is off, ask me, or on. With ask me, the wallet shows what is about to happen and waits up to 10 minutes for a click.

Trading is approved like a payment (Touch ID or the wallet password), for the wallet that is open. The approval is kept in memory only: it ends when the wallet is closed or locked, and with Stop. Asking for more (on instead of ask me, a higher limit, another wallet) needs it again; asking for less doesn't. What `ai.json` says never raises what was approved.

Stop ends every app's access at once, and whatever is waiting. Orders already placed stay open.

## Limits

SOL spent and ORN sold in 24 hours, 0.2 SOL and 1,000 ORN at first.

- An order counts in full from the moment it is placed, for as long as it is open, and for 24 hours after it is over. So no 24 hours ever see more than the limit spent, however it is timed.
- A cancelled buy order goes on counting for what was bought of it. A sell order the AI cancels stops counting for what was left of it.
- Repricing counts what is placed again, less what it takes the place of. Repricing an order the person placed counts like a new one.
- An AI's sell order that joined the person's own order of the same price can't be told apart from it any more, so cancelling that one gives nothing back.

`ai-log.json` keeps what counts, and the log.

## Prices

An AI is refused what a person isn't:

- buying above 1.5 times, or selling below half, of what ORN trades at: the middle of the last nine trades within 30 days, and the last price on Xendris, whichever of the two allows more (with neither known, only the limits hold);
- an order that would cost more than taking one that is already there.

## Testing

`cargo test --lib` covers the rules above. `e2e/run.sh 15 16 17 18` has an AI trade on local test networks: repricing whole and partly filled orders, orders bought while they are being cancelled, and trading at once.
