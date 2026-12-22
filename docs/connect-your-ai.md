# Connect your AI

Lets an AI app on the same computer (Claude, Codex, ChatGPT's desktop app, Cursor…) use Orien Wallet for its owner: read the market, manage orders, post to Community and upload videos. Desktop only.

## How it fits together

```
AI app ──stdio (MCP)──> orien-wallet --mcp <app> ──127.0.0.1:47211 /ai──> the running wallet
```

- `ai/connect.rs` adds an entry to the AI app's own settings file: this program, started with `--mcp <app>`. The entry holds no secret, so sharing that file gives nothing away.
- `ai/stdio.rs` is what the AI app starts. It opens no window and holds no keys. It speaks MCP on standard input and output, and passes each call to the running wallet.
- `ai.rs` in the running wallet decides: is the app connected, is this allowed, is it within the limits, must the person be asked. Then it does it and writes it down.
- `exchange_cmd/ai.rs` and `ai/social.rs` hold the tools.

## The connection between the two

Connecting an app makes a random 32-byte key, kept as `<profile folder>/ai-keys/<app>` (readable by this user only). `--mcp <app>` reads it and sends it with each call; the wallet keeps its hash in `ai.json`. Disconnecting deletes both.

`POST /ai` on `bridge::port()`, with `X-Orien-AI: <app>` and `X-Orien-AI-Key: <hex>`. A request with an `Origin` header is refused: web pages can't use it.

```
{ "tool": "place_order", "args": {…}, "client": "claude-ai 1.2" }
→ { "answer": <any JSON> }   or   { "refused": "Why, in plain words." }
```

`{ "tool": null }` asks nothing and only says the app started (Settings shows it as working).

## What it can never do

There is no tool for sending coins, swapping, staking, recovery words, passwords, private messages, spending Rays, or changing these settings.

## Permissions

`Look` is always on for a connected app. `Post` and `Trade` are each off, ask, or on. With ask, the wallet shows what is about to happen and waits for a click.

Trading is approved like a payment (Touch ID or the wallet password), for the wallet that is open, with a limit on SOL to spend and ORN to sell in any 24 hours. The approval is kept in memory only: after the wallet is closed and opened again, it has to be given again.
