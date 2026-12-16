# WalletConnect

On a phone, use the WalletConnect mark in the wallet action row or the Connect tab. On desktop use Network → WalletConnect. Settings also has a WalletConnect shortcut. The telescope immediately to the left of Notifications opens Explorer. Unlock the wallet and make balances visible first.

Scan the app's WalletConnect v2 QR, open its QR image on a computer, or paste the connection link. The same-device mobile target is `orienwallet://wc?uri=<percent-encoded-WalletConnect-URI>`. Treat the URI as private. The wallet displays the requesting origin, account, networks and methods. Check those before connecting. Return to the requesting app after deciding. Orien does not follow arbitrary return URLs.

## Scope

The seven EVM mainnets come from the Rust network catalog. They are Ethereum, Base, Arbitrum One, Optimism, Polygon, Avalanche C-Chain and BNB Smart Chain. The wallet advertises only the supported intersection with the proposal. Native ORN, Solana, Bitcoin, custom RPCs and testnets are outside this integration.

- `personal_sign` supports readable UTF-8 messages. Sign-in messages must match the origin, account and chain.
- `eth_signTypedData_v4` supports bounded EIP-712 data with a matching chain ID. Review the entire message, especially permits and spending limits.
- `eth_sendTransaction` supports legacy and type 2 transactions with empty access lists. The decoder recognizes native transfers, selected token transfers and approvals, deposits and withdrawals, and selected exact-input router swaps. Unsupported calls, including arbitrary multicalls and contract creation, are refused. Selectors indicate a possible interpretation, not proof of contract behavior. Gas estimation cannot predict all effects.
- `wallet_switchEthereumChain` requires a connected destination. Each request is independently scoped to a network and account.

WalletKit maintains sessions in the wallet webview. Local Rust code controls private keys and binds approval to a reviewed payload. Open the wallet to handle requests. There is no background push integration. Disconnect in Connected apps to end the session. Disconnecting does not revoke on-chain approvals. After a timeout check the original hash in Activity before retrying.

## Delivery notes

The shared frontend and phone add-ons use the same WalletKit code. Run `pnpm build:v1-addons` in `frontend` after changing it, and keep both Tauri configurations and Cargo lockfiles in sync. Desktop uses the packaged wallet's normal signing policy. Development builds can restrict signing. The mobile URL scheme is configured through the Tauri deep-link plugin. No public directory submission is needed for QR pairing.

Before release, check camera access, cold and warm deep links, lock and profile changes, reconnect and disconnect on real devices. Verify signing, fee review, rejection, broadcast and receipt recovery with disposable funded accounts. Check the project dashboard's allowed origins against packaged webviews and review the bundled [WalletConnect Community License](frontend/src/features/walletconnect/LICENSE.md) for usage thresholds.

Portions © 2025 Reown, Inc. All Rights Reserved

The mark uses the [WalletConnect Brand Toolkit](https://github.com/WalletConnect/walletconnect-assets/tree/master/Logo).
