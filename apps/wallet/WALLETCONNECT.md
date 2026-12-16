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

## Experimental native Orien sign-in

The opt-in Cargo feature `native-walletconnect` adds connection and website sign-in to both wallet hosts. It is off by default. This uses the provisional `orien:mainnet` chain identifier and `orien:mainnet:<64 lowercase hex characters>` account format. No registry listing or third-party adoption is implied.

### Try the isolated build

In the Mac test build, Settings → Privacy and security → Touch ID for WalletConnect sign-ins stores a separate Keychain item for the selected wallet. It starts off. Enabling it requires Mac approval and the wallet password once. Each native sign-in then needs a fresh Touch ID approval. With the switch off or Touch ID unavailable, enter the wallet password. Cancel rejects the request. Turning off the switch or forgetting the wallet removes the item. ORN payment settings and EVM signatures are independent.

[Open the hosted sign-in demo](https://orien.network/wallet/connect-demo/). Use the isolated Mac build with a disposable identity. Published wallet builds currently lack this opt-in feature. The demo lives under the persistent wallet directory so regular website deployments leave it in place. Only the generated HTML and hashed JavaScript are served there.

From `apps/wallet/frontend`, run `pnpm install --frozen-lockfile` and then `node scripts/mac.mjs --test --native-walletconnect`. The Mac test bundle uses `network.orien.wallet.test.connect` with separate profile and keychain names. Use disposable accounts. The flag also works on the phone host through Cargo's feature list. Keep the existing platform features, including `android-mining` for direct Android builds.

Build the separate demo with `VITE_ORIEN_DEMO_PROJECT_ID=<public-app-project-id> pnpm build:connect-demo` after substituting the website's public WalletConnect project ID. Serve only `dist/connect-demo/` on the intended HTTPS origin. The browser must be able to reach WalletConnect Verify. The demo creates a fresh challenge and verifies the proof locally. It creates no server session.

1. Select **Connect Orien Wallet** in the demo. Scan the QR code or paste the private link into the wallet.
2. Check the website and Orien address. Approve the connection. Ethereum setup is optional.
3. Select **Sign in** on the site. Check the origin, account and challenge and approve or decline in the wallet. A missing or mismatched domain verification blocks signing.
4. Disconnect on either side. A website with a real login must handle its own logout.

### Website integration

Use [the TypeScript example](frontend/examples/orien-walletconnect.ts) with a WalletConnect SignClient. Request a dedicated session with `requiredNamespaces: { orien: { chains: ['orien:mainnet'], methods: ['orien_signIn'], events: [] } }`. An empty methods list permits address sharing only. Keep EVM requests in their own session.

The only native method is `orien_signIn`. Pass exactly `{ account, nonce }` with the bare address and a fresh 16–128 character challenge containing only letters, digits, underscores or hyphens. The wallet takes the HTTPS origin from verified session metadata. It returns `{ address, proof }` after a separate approval. The review expires in at most two minutes. No native transfers or arbitrary signatures are available.

For a real login, generate the challenge on the server with `newNonce()` from [Orien's verifier](../../web/public/orien-sign-in.js). Bind it to the intended account and browser session. Use the configured website origin and the stored challenge in `verifySignIn(proof, { origin, nonce })`. Compare the returned address to the expected address and atomically consume the challenge once before creating a login. The proof expires after five minutes. A connection alone never establishes identity.

## Delivery notes

The shared frontend and phone add-ons use the same WalletKit code. Run `pnpm build:v1-addons` in `frontend` after changing it, and keep both Tauri configurations and Cargo lockfiles in sync. Desktop uses the packaged wallet's normal signing policy. Development builds can restrict signing. The mobile URL scheme is configured through the Tauri deep-link plugin. No public directory submission is needed for QR pairing.

Before release, check camera access, cold and warm deep links, lock and profile changes, reconnect and disconnect on real devices. Verify signing, fee review, rejection, broadcast and receipt recovery with disposable funded accounts. Check the project dashboard's allowed origins against packaged webviews and review the bundled [WalletConnect Community License](frontend/src/features/walletconnect/LICENSE.md) for usage thresholds.

Portions © 2025 Reown, Inc. All Rights Reserved

The mark uses the [WalletConnect Brand Toolkit](https://github.com/WalletConnect/walletconnect-assets/tree/master/Logo).
