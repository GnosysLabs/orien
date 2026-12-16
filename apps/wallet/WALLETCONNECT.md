# WalletConnect

On a phone, use the WalletConnect mark in the wallet action row or the Connect tab. On desktop use Network → WalletConnect. Settings also has a WalletConnect shortcut. The telescope immediately to the left of Notifications opens Explorer. Unlock the wallet and make balances visible first.

Scan the app's WalletConnect v2 QR, open its QR image on a computer, or paste the connection link. The same-device mobile target is `orienwallet://wc?uri=<percent-encoded-WalletConnect-URI>`. Treat the URI as private. The wallet displays the requesting origin, account, networks and methods. Check those before connecting. Return to the requesting app after deciding. Orien does not follow arbitrary return URLs.

## Scope

The seven EVM mainnets come from the Rust network catalog. They are Ethereum, Base, Arbitrum One, Optimism, Polygon, Avalanche C-Chain and BNB Smart Chain. The wallet advertises only the supported intersection with the proposal. Standard builds exclude native Orien, Solana, Bitcoin, custom RPCs and testnets.

- `personal_sign` supports readable UTF-8 messages. Sign-in messages must match the origin, account and chain.
- `eth_signTypedData_v4` supports bounded EIP-712 data with a matching chain ID. Review the entire message, especially permits and spending limits.
- `eth_sendTransaction` supports legacy and type 2 transactions with empty access lists. The decoder recognizes native transfers, selected token transfers and approvals, deposits and withdrawals, and selected exact-input router swaps. Unsupported calls, including arbitrary multicalls and contract creation, are refused. Selectors indicate a possible interpretation, not proof of contract behavior. Gas estimation cannot predict all effects.
- `wallet_switchEthereumChain` requires a connected destination. Each request is independently scoped to a network and account.

WalletKit maintains sessions in the wallet webview. Local Rust code controls private keys and binds approval to a reviewed payload. Open the wallet to handle requests. There is no background push integration. Disconnect in Connected apps to end the session. Disconnecting does not revoke on-chain approvals. After a timeout check the original hash in Activity before retrying.

## Experimental ORIEN connections and payments

The opt-in Cargo feature `native-walletconnect` adds ORIEN connections, website sign-in, profile linking and individual ORN payments to both wallet hosts. It is off by default. This uses the provisional `orien:mainnet` chain identifier and `orien:mainnet:<64 lowercase hex characters>` account format. No registry listing or third-party adoption is implied.

### Link a public ORIEN Network profile

In the wallet, select **Link wallet** in your profile and review the username. One approval publishes the selected wallet’s ORN, Solana, Bitcoin and shared EVM receiving addresses together. This works with zero ORN and uses no spending keys or validator calls.

On the website, **Account → Your wallets → Link with WalletConnect** uses an isolated session requesting only `orien_linkProfile`. The wallet requires WalletConnect Verify to match `https://orien.network` and asks for explicit publication approval. The browser closes the session after the request. Disconnecting a session leaves the public profile intact. Use **Unlink** to remove the addresses.

Deploy the Market service before updating the clients. The authenticated `/api/market/me/wallet/link/challenge` endpoint creates a five-minute challenge for one username, account and ORN wallet. A new challenge replaces that account’s previous challenge. The wallet binds the ORN identity proof to the complete set of signed receiving keys and the profile using a dedicated signing purpose. The `/api/market/me/wallet/link/confirm` endpoint checks the current account, username and signatures, consumes the challenge and publishes all addresses in one transaction. Earlier clients can still complete payment-based links.

### Try the isolated build

In the Mac test build, Settings → Privacy and security → Touch ID for WalletConnect sign-ins stores a separate Keychain item for the selected wallet. It starts off. To enable it, enter the wallet password once and then confirm on your Mac. Each native sign-in then needs a fresh Touch ID approval. With the switch off or Touch ID unavailable, enter the wallet password. Cancel rejects the request. Turning off the switch or forgetting the wallet removes the item. ORN payment settings and EVM signatures are independent.

For ORN requests, the Mac test build uses **Remember wallet password** in the same settings panel. With a saved payment password, approve each payment on the Mac. Otherwise, approve an encrypted wallet’s payment by entering its password directly. If the saved password fails after device approval, that request stops. Check the setting before starting a fresh request.

[Open the hosted sign-in demo](https://orien.network/wallet/connect-demo/). Use the isolated Mac build with a disposable identity. Published wallet builds currently lack this opt-in feature. The demo lives under the persistent wallet directory so regular website deployments leave it in place. Only the generated HTML and hashed JavaScript are served there.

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
