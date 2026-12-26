# WalletConnect

On iPhone and Android, open WalletConnect or Explorer from Home. On desktop, open Network → WalletConnect in the sidebar. Unlock the wallet and make balances visible first.

Scan the app's WalletConnect v2 QR, open its QR image on a computer, or paste the connection link. The same-device link for mobile and Mac is `orienwallet://wc?uri=<percent-encoded-WalletConnect-URI>`. Treat the URI as private. The wallet shows the requesting website, whether WalletConnect verified it, and the wallet it would connect. **Show details** lists the networks, addresses and permissions. Check those before connecting. Return to the requesting app after deciding. Orien does not follow arbitrary return URLs.

## Scope

The seven EVM mainnets come from the Rust network catalog. They are Ethereum, Base, Arbitrum One, Optimism, Polygon, Avalanche C-Chain and BNB Smart Chain. The wallet advertises only the supported intersection with the proposal. ORIEN and [Solana mainnet](#solana) are supported alongside EVM. Bitcoin, custom RPCs and testnets are excluded.

- `personal_sign` supports readable UTF-8 messages. Sign-in messages must match the origin, account and chain.
- `eth_signTypedData_v4` supports bounded EIP-712 data with a matching chain ID. Review the entire message, especially permits and spending limits.
- `eth_sendTransaction` supports legacy and type 2 transactions with empty access lists. The decoder recognizes native transfers, selected token transfers and approvals, deposits and withdrawals, and selected exact-input router swaps. Unsupported calls, including arbitrary multicalls and contract creation, are refused. Selectors indicate a possible interpretation, not proof of contract behavior. Gas estimation cannot predict all effects.
- `wallet_switchEthereumChain` requires a connected destination. Each request is independently scoped to a network and account.

WalletKit maintains sessions in the wallet webview. Local Rust code controls private keys and binds approval to a reviewed payload. Open the wallet to handle requests. There is no background push integration. Disconnect in Connected apps to end the session. Disconnecting does not revoke on-chain approvals. After a timeout check the original hash in Activity before retrying.

## Solana

Websites can use the wallet's Solana address on `solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp`, for example to pay a checkout in Solana USDC or USDT. Three methods are supported and nothing else.

- `solana_signTransaction` takes `{ transaction }` in base64 and returns `{ signature, transaction }`: the wallet's own signature in base58 and the full signed transaction in base64. The website sends it.
- `solana_signAndSendTransaction` takes `{ transaction, sendOptions? }`. The wallet sends the transaction itself and decides how, so `sendOptions` changes nothing. Every other signature must already be there and valid. The native result is `{ hash, status }`. `hash` is the transaction ID, which is the fee payer's signature.
- `solana_signMessage` takes `{ message, pubkey }` with the message in base58 and returns `{ signature }`. The message must be readable UTF-8 text of at most 8,192 bytes and never something Solana could read as a transaction. A Solana sign-in message must name the website's own host, this wallet's address and, if it has one, a URI on the same origin.

The parameters may also come as a list holding that one object. Older fields beside `transaction` are ignored, because only `transaction` is signed.

### What is checked

The website builds the transaction, so nothing it says is trusted. `crates/swap/src/solana/dapp.rs` reads legacy, version 0 and version 1 ([SIMD-0385](https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0385-transaction-v1.md)) transactions byte for byte. The size limits are 1,232 bytes for the first two and 4,096 for version 1. Address lookup tables are read from Solana. This wallet must be one of the signers. A sponsor may pay the fee, and other signatures are never changed.

Some requests are refused outright: durable nonces, which never expire, handing over the wallet's account, token approvals and authority changes, closing a token account in someone else's favor, network fees above 0.01 SOL, and transactions that touch a nonce, stake or program account this wallet controls.

Solana then runs the exact bytes as a test. The review shows what the wallet would pay and receive, and any deposit for a new token account. A request is refused if the test fails or if it would give anyone new control of the wallet or its token accounts. When every instruction is one the wallet can read, the test must also match those instructions exactly.

A checkout may use a Solana program of its own. The review then lists the program and says that Orien tested it but cannot guarantee what it will do. A program can act differently later than in a test.

### Approval and recovery

An approval works once, for the reviewed bytes, wallet and website, for at most two minutes and never past the request's own expiry. This is checked again after unlocking. A transaction the wallet sends is saved in `chain-sends-v1/<owner>/solana` before the first network write and is never signed again. `Pending` means a Solana service took it. `Unknown` means no clear answer came, so check the transaction ID before paying again. The wallet sends no second website payment while the last one could still go through. That ends when it confirms or fails, or at most ten minutes after it was sent.

To check the reader and the test run against mainnet without signing or sending, run `cargo test -p orien-swap --lib solana::dapp -- --ignored --nocapture --test-threads 1`. Set `ORIEN_SOL_RPC` to use another service.

## ORIEN connections and payments

The default Cargo feature `native-walletconnect` adds ORIEN connections, website sign-in, profile linking and individual ORN payments to both wallet hosts. Both release targets require it as of 2.0.12. This uses the provisional `orien:mainnet` chain identifier and `orien:mainnet:<64 lowercase hex characters>` account format. No registry listing or third-party adoption is implied.

### Sign in to an existing ORIEN Network account

Go to [Your account](https://orien.network/account/) and select **Sign in with ORIEN**. You need a verified wallet and a build with native ORIEN support. Email remains available for all accounts. Open ORIEN Wallet, copy the link or scan the private QR code. The website requests only `orien_signIn` on `orien:mainnet`. The SDK keeps that connection in the same browser after sign-out. Each new sign-in still requires approving a fresh challenge. With multiple eligible wallets, select the one to use. To remove the connection, disconnect ORIEN Network in WalletConnect. Pair again after disconnecting, expiry or clearing browser storage. Closing a private browsing session may clear the connection. The button no longer asks the extension to handle the click. Existing extension pass links remain available.

The separate preview uses the same WalletSignIn component as the main site. Only its standalone build belongs in the persistent `/wallet/sign-in-test/` directory. From the repository root, after installing the web and wallet frontend dependencies, run

```sh
(cd web && pnpm build)
preview=$(mktemp -d)
apps/wallet/frontend/node_modules/.bin/vite build web/sign-in-preview --outDir "$preview/page"
```

The invite URL ends in `/wallet/sign-in-test/#<ticket>`. Use 32 random bytes encoded as 64 lowercase hex digits. Keep the ticket out of source control and deployed assets. In Market’s data directory, `wallet-signin-preview` contains the expiry in Unix seconds, a space and the lowercase SHA-256 digest of the ASCII ticket. The browser removes the fragment and exchanges the ticket for a Secure, HttpOnly cookie valid for at most an hour. Removing the file or letting it expire closes the standalone preview. Public sign-in and account sessions are independent of this invitation.

The Market API creates a two-minute challenge at `POST /api/market/wallet/sign-in/challenge` for a single verified ORN owner. The wallet sees a random nonce. A separate HttpOnly cookie stays in the browser. `POST /api/market/wallet/sign-in/finish` verifies the signed origin, address, nonce and times, then consumes the challenge, rechecks ownership and suspension, and issues a normal account session in one transaction. A successful sign-in grants access to the existing account. No account or wallet link is created.

An account may verify multiple wallets. Each ORN address may be verified on only one account at a time. Pending payments and payout preferences do not establish ownership. Conflicting historical links cannot be used for wallet login. Existing links, public address lookups and payouts are preserved. Those accounts can still use email. Before rollout, count conflicts with this read-only query on the Market database.

```sql
SELECT COUNT(*) AS disputed_addresses FROM (
  SELECT address FROM verified_wallets WHERE proven IS NOT NULL
  GROUP BY address HAVING COUNT(*) > 1
);
```

### Link a public ORIEN Network profile

In the wallet, select **Link wallet** in your profile and review the username. One approval publishes the selected wallet’s ORN, Solana, Bitcoin and shared EVM receiving addresses together. This works with zero ORN and uses no spending keys or validator calls.

On the website, **Account → Your wallets → Link with WalletConnect** uses an isolated session requesting only `orien_linkProfile`. The wallet requires WalletConnect Verify to match `https://orien.network` and asks for explicit publication approval. The browser closes the session after the request. Disconnecting a session leaves the public profile intact. Use **Unlink** to remove the addresses.

Deploy the Market service before updating the clients. The authenticated `/api/market/me/wallet/link/challenge` endpoint creates a five-minute challenge for one username, account and ORN wallet. A new challenge replaces that account’s previous challenge. The wallet binds the ORN identity proof to the complete set of signed receiving keys and the profile using a dedicated signing purpose. The `/api/market/me/wallet/link/confirm` endpoint checks the current account, username and signatures, consumes the challenge and publishes all addresses in one transaction. Earlier clients can still complete payment-based links.

### Try the isolated build

On Mac, select the wallet and open **Settings → Privacy and security → Use Touch ID**. Enter the wallet password once and confirm with Touch ID. This opt-in covers payments, swaps, staking, WalletConnect sign-ins, profile links and other signatures. Old payment-only and sign-in-only settings do not grant this permission. Startup lock, recovery and device transfers remain separate.

Each routine approval requires a fresh Touch ID check. With the switch off or Touch ID unavailable, an encrypted wallet asks for its password directly. Cancellation or a stale saved password stops the request. Turn the setting off and on to replace a stale password. Turning it off or forgetting the wallet removes the saved signing password.

[Open the hosted sign-in demo](https://orien.network/wallet/connect-demo/). Use the isolated Mac build with a disposable identity. Use 2.0.12 or later for native ORIEN verification. The demo lives under the persistent wallet directory so regular website deployments leave it in place. Only the generated HTML and hashed JavaScript are served there.

On Mac, quit older test copies before trying **Open ORIEN Wallet** in Safari. The main wallet window opens WalletConnect and fills in the link. Choose **Connect** to start pairing, then review the app and sign-in request. If no compatible app is registered, use **Copy link** and paste it into WalletConnect. The regular desktop release does not register the scheme.

From `apps/wallet/frontend`, run `pnpm install --frozen-lockfile` and then `node scripts/mac.mjs --test --native-walletconnect`. The Mac test bundle uses `network.orien.wallet.test.connect` with separate profile and keychain names. Use disposable accounts. The flag also works on the phone host through Cargo's feature list. Keep the existing platform features, including `android-mining` for direct Android builds.

Build the separate demo with `VITE_ORIEN_DEMO_PROJECT_ID=<public-app-project-id> pnpm build:connect-demo` after substituting the website's public WalletConnect project ID. Serve only `dist/connect-demo/` on the intended HTTPS origin. The browser must be able to reach WalletConnect Verify. The demo creates a fresh challenge and verifies the proof locally. It creates no server session.

1. Select **Connect Orien Wallet** in the demo. Scan the QR code or paste the private link into the wallet.
2. Check the website and Orien address. Approve the connection. Ethereum setup is optional.
3. Select **Sign in** on the site. Check the origin, account and challenge and approve or decline in the wallet. A missing or mismatched domain verification blocks signing.
4. Disconnect on either side. A website with a real login must handle its own logout.

The example defaults to sign-in only. On an HTTPS site serving this revised build, append `?mixed=1` to request ORIEN and read-only access to all seven EVM networks together. Verify the wallet’s EVM address first if needed. Check both addresses at Connect. The payment form starts blank. **Approving a payment sends real mainnet ORN.** To exercise review without spending, enter another valid recipient and an affordable amount, then decline in the wallet.

### Website integration

Use [the TypeScript example](frontend/examples/orien-walletconnect.ts) with a WalletConnect SignClient. `connectOrien(client)` requests only `orien_signIn`. Add `payments: true` to request `orien_sendTransaction`. Include `evmChains` and optionally `evmMethods` in the same options object for a combined session. For example, `connectOrien(client, { evmChains: [1, 8453], payments: true })` requests ORIEN sign-in and payments alongside Ethereum and Base address access. The site can associate the two addresses. Request only the permissions you need.

SignClient 2.26 can transmit required namespaces as optional. When the required list is empty, the test wallet includes ORIEN alongside EVM only for explicit supported ORIEN methods. When EVM is required and ORIEN is separately optional, the wallet shares only EVM. Check the returned session for every required account, chain and method. Existing connections need to reconnect to add permissions.

For `orien_signIn`, pass exactly `{ account, nonce }` with the bare address and a fresh 16–128 character challenge containing only letters, digits, underscores or hyphens. The wallet takes the HTTPS origin from verified session metadata. It returns `{ address, proof }` after a separate approval. The review expires in at most two minutes.

For a real login, generate the challenge on the server with `newNonce()` from [Orien's verifier](../../web/public/orien-sign-in.js). Bind it to the intended account and browser session. Use the configured website origin and the stored challenge in `verifySignIn(proof, { origin, nonce })`. Compare the returned address to the expected address and atomically consume the challenge once before creating a login. The proof expires after five minutes. A connection alone never establishes identity.

### Native ORN payments

Call `requestOrnPayment(client, session, to, amount)` only after a user action. The method `orien_sendTransaction` accepts exactly `{ account, to, amount }` on `orien:mainnet`. Both addresses are bare, lowercase 64-character hex strings. Send the positive amount as a decimal string with up to nine fractional digits and no trailing fractional zeros, such as `"1.25"`. The site cannot choose the fee or order number.

Each request requires a verified site and a separate confirmation showing recipient, sender, amount, fee and total. The wallet uses its ordinary ORN payment approval settings and rechecks the order before signing. A review expires within two minutes. The wallet returns `{ reference: "<sender>/<sequence>" }` after finality. Merchants must verify the final order, amount and recipient independently and apply each order once. If the response is lost, check Activity and pending orders before requesting another transfer. Never retry automatically. This method is independent of WalletConnect Pay checkout.

## Delivery notes

The shared frontend and phone add-ons use the same WalletKit code. Run `pnpm build:v1-addons` in `frontend` after changing it, and keep both Tauri configurations and Cargo lockfiles in sync. Desktop uses the packaged wallet's normal signing policy. Development builds can restrict signing. The mobile URL scheme is configured through the Tauri deep-link plugin. No public directory submission is needed for QR pairing.

Before release, check camera access, cold and warm deep links, lock and profile changes, reconnect and disconnect on real devices. Verify signing, fee review, rejection, broadcast and receipt recovery with disposable funded accounts. Check the project dashboard's allowed origins against packaged webviews and review the bundled [WalletConnect Community License](frontend/src/features/walletconnect/LICENSE.md) for usage thresholds.

Portions © 2025 Reown, Inc. All Rights Reserved

The mark uses the [WalletConnect Brand Toolkit](https://github.com/WalletConnect/walletconnect-assets/tree/master/Logo).
