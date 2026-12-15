# Multichain release audit

15 December 2026 · **Hold release**

The review covered the shared multichain engine and the desktop and mobile wallet paths at `44088078`. The relevant chain engine and portfolio sources were unchanged at `e16a5e54`. This was a source and fixture audit. No installed wallet, user profile, device keychain, real funds or live broadcasts were used. The working checkout also contained separate authentication and packaging edits. Repeat the signed upgrade checks on the exact candidate that will ship.

## Release readiness follow-up

The numbered recovery changes are in `1b05e646`. The Apple credential changes are in `1b5149b1`. The Arbitrum recovery fix and regenerated mobile assets are in `de0afb4b`. The checks below used disposable data. There is no signed candidate build number yet.

| Area | What passed locally | Remaining evidence |
| --- | --- | --- |
| Recovery | Restoring accounts 1 and 2 from a single backup reproduced the expected ORN, SOL, BTC and EVM identities. The desktop form and phone handlers rejected invalid account numbers. Phone backup and import preserved account 2. Pairing preserved numbered accounts and rolled back an incomplete import. | Restore on fresh devices using the packaged apps. Confirm account numbers and network addresses side by side. Check the recovery text in each supported language. |
| Upgrade and rollback | Temporary Rust harnesses compiled wallet readers from 1.12.27 (`90b69efe`) and 2.0.7 (`553780ec`) with local dependencies. Both test accounts rejected incorrect passwords, retained identical file contents after address verification, and opened with the old reader after the current writer rotated their fixture passwords. | Exercise signed installers, the updater, a failed update, rollback and a second update with active and stopped mining. Include device pairing and returning-user unlock. |
| Bitcoin | Bitcoin Core 30.2 regtest accepted a signed transfer of 12,345,678 sats. The quoted 282-sat fee, received amount and restored sender change matched. The harness used regtest address encoding, a local explorer adapter and a fixed fee rate. | The public three-block fee estimate was readable. Verify fee and change presentation in the signed app. |
| Solana | A local validator finalized SOL, USDC and two USDT transfers with synthetic SPL balances. The first USDT transfer created a recipient account for 2,039,280 lamports. The second required no deposit. All four fees were 5,000 lamports each. Restored balances matched. | Verify packaged transaction history and fee disclosures. |
| EVM | Anvil settled all 14 configured combinations of seven chain IDs and supported assets. The harness verified restored balances, recipient amounts and fees against the review. It used stand-in token contracts and fixed Base and OP fee oracles. | Compare quoted fees to a representative Base and OP receipt. Synthetic contracts cannot establish live issuer behavior. |
| Authentication | Local tests covered canceled prompts, late answers, wallet-specific approvals, password selection and locking. A temporary in-memory Keychain substitute exercised denied saves, denied reads, missing items, recovery and deletion with and without background prompt suppression. | Verify real Keychain permissions and biometrics on signed device builds. Some legacy exchange callers ignore approval storage errors. Check reapproval after a storage failure without repeating an order. |

### Provider and build checks

The shared network client queried read-only endpoints with synthetic or zero addresses on 15 December 2026. PublicNode returned HTTP 403 for the Arbitrum One finalized nonce. The wallet now verifies chain 42161 at [Arbitrum’s documented RPC](https://docs.arbitrum.io/chain-info) for that lookup. No other request moved. The portfolio discloses this address lookup. All seven EVM chain ID, gas price, finalized nonce and first-page native history checks subsequently succeeded. Base and OP returned numeric L1 fee upper bounds and operator fees. These checks establish availability at the time of the test. They do not establish historical completeness or service capacity.

Desktop and phone frontend builds and the mobile add-ons completed. The frontend type check reported zero errors and six warnings. The macOS, iOS and Android Rust library checks passed through the Apple credential changes. The final Arbitrum logic compiled and ran in the shared Rust harness. Full native packaging and Windows and Linux checks remain open.

### Draft release notes

- Switch between Orien, Solana, Bitcoin, Ethereum, BNB Smart Chain, Base, Arbitrum One, Polygon, Avalanche C-Chain and OP Mainnet from the wallet toolbar. The portfolio groups holdings by network.
- After restarting the app, unlock your wallet to verify its Bitcoin, EVM and Solana addresses before receiving. Check the network and asset before sharing an address.
- Restore a numbered account by choosing its original account number and entering your 24 Orien recovery words. The default is 1. If you used multiple accounts, restore each number separately. Older backups may omit the number. Check the original wallet’s recovery screen where available and compare the restored address with your records.
- When a transfer is unresolved, the wallet pauses new sends on that network. If the wallet reports an unknown outcome, confirm whether the recipient was paid before sending again.
- Portfolio totals distinguish an unavailable estimate from a known zero. Only supported assets are listed.

## Initial fixes checked locally

- **Receive addresses** — An unlocked wallet now derives Bitcoin, EVM and Solana addresses together. The app keeps these public addresses in memory per profile and ORN owner until exit. After restarting, verify the wallet again to use those addresses. The legacy cache files remain untouched. Profile links cannot populate Receive.
- **Missing transactions** — [Receipt recovery](src/chains/recovery.rs) checks the stored transaction against the active wallet. For a missing Bitcoin ID, a different confirmed spend must consume an original input. On EVM, the current and finalized sender counters must both pass the signed nonce before a second receipt lookup can establish a consumed nonce with unknown outcome. Either case may have paid the recipient. The review screen asks for acknowledgment before sending the same asset to that recipient again. A timeout or an unresolved absence still blocks a fresh send on that network. Only a fresh missing result with no prior resolved observation permits resubmitting the original signed bytes.
- **Portfolio value** — An incomplete subtotal of zero displays a dash. A fully priced empty portfolio still displays zero.

Nine chain tests and ten frontend tests passed. Desktop and phone frontend builds, the mobile add-ons and iOS and Android library checks completed. A temporary offline transport fixture simulated a restart, a failed lookup, an identical retry, Bitcoin replacement, EVM nonce consumption and a separate network remaining usable. An isolated WebKit component fixture covered locked and canceled setup, verified Receive, stale and ambiguous receipts, retry visibility, settled activity, phone layout and incompatible address data. These checks used synthetic data. This first pass used simulated settlement. The follow-up above records local network settlement and read-only public network checks.

## Original release blockers at audit time

### 1. Verify receive addresses against the selected wallet

[Addresses::load](src/chains/mod.rs#L102) accepts a syntactically valid Bitcoin and EVM cache record under the selected owner's file name. The [receive QR](frontend/src/features/home/Portfolio.svelte#L71) and [copy action](frontend/src/features/home/Portfolio.svelte#L454) use that record. The [send-time comparison](src/chains/mod.rs#L407) happens too late to protect an incoming payment.

In a disposable two-account fixture, malformed cache data triggered setup. Supplying the other account's valid public cache record under the first account returned the second account's addresses in the first account's catalog. This required deliberately mismatched data. The normal upgrade test preserved the correct addresses. The desktop and phone Solana cache readers also check address format. Include them in the ownership check.

**Exit check** Before showing or copying an address, establish that it belongs to the selected wallet. Regenerate unverified records from the unlocked wallet. Test a cold start, a canceled unlock, a wallet switch during setup, valid but mismatched records, missing records and a rolled-back profile. A failure must never leave another wallet's address or QR visible.

### 2. Resolve missing transactions without allowing duplicate payments

[Receipt lookup and send gating](src/chains/mod.rs#L204) require the last transaction to report Confirmed or Failed before the next quote. [Bitcoin](src/chains/btc.rs#L205) checks the original transaction ID. [EVM](src/chains/evm.rs#L270) checks the original hash. The [retry](src/chains/mod.rs#L291) submits the same signed transaction.

In an isolated copy with the transport replaced by local fixtures, an unacknowledged BTC or USDC broadcast persisted the original payment. Reusing the review failed and resubmission was byte-identical. When the original remained missing, new quotes stayed blocked. On Ethereum this affected ETH, USDC and USDT together, even when the fixture advanced the account nonce. A lookup outage after an observed confirmation also changed the local status back to Unknown. Confirmation and an explicit EVM failure both allowed subsequent quotes.

**Exit check** Distinguish a lookup outage from a resolved conflict. Reconcile the original transaction with evidence of a confirmed replacement or conflicting spend. Preserve the original ID and previously observed state with freshness information. Never unlock spending solely because time passed or one service returned no result. Verify restart, same-payment retry, delayed confirmation, conflicting spend, replacement, provider outage and recovery. Confirm other networks remain usable. Relevant interfaces include [Ethereum JSON-RPC](https://ethereum.org/en/developers/apis/json-rpc/) and [Esplora transaction and output status](https://github.com/Blockstream/esplora/blob/master/API.md).

## Other findings at audit time

- **Portfolio** — [Valuation](frontend/src/services/portfolio.ts#L72) counts a priced zero balance as known. A fixture with 275 unpriced ORN and zero BTC returned a partial total of zero. The UI says “Priced assets” but the large dollar figure can still imply the wallet is empty. Prefer an unavailable value when every funded asset lacks a price. Keep a genuine, fully known zero visible.
- **Recovery scope** — [Desktop recovery](frontend/src-tauri/src/wallets.rs#L349) and [phone recovery](src/lib.rs#L1017) use account 1. Pairing preserves the account number. A second account derived different addresses. Check the recovery instructions and provide a verified route for any supported non-first accounts before promising complete restoration.
- **Activity** — The [history reader](src/chains/history.rs#L225) covers direct EVM payments and configured token transfers. Internal contract payouts are outside this coverage. Base, Arbitrum and Polygon can fall back to bounded block ranges. Show the covered dates, keep errors distinct from an empty history and check provider capacity before rollout. Review the public-address disclosures for each balance and history service.
- **Network labels** — The shared [receive warning](frontend/src/features/home/Portfolio.svelte#L417) and [review screen](frontend/src/features/home/Portfolio.svelte#L464) name the network. The QR encodes the address alone. Verify the visible chain and unit for the same token on different networks in the packaged apps.

## Evidence and remaining checks

| Area | Evidence |
| --- | --- |
| Recovery and upgrade | Compiled the wallet file implementation from 2.0.7 commit `553780ec` with local dependencies. Its encrypted fixture reopened with current code, retained ORN and Solana identity, and still opened with the old reader. Creating the BTC/EVM cache left the original file byte-identical. A clean account-1 restore reproduced BTC and EVM addresses. A separate restore test compared all four address families. |
| Payments | Offline quotes covered every configured EVM chain and asset. Wrong chain, pending nonce, missing gas funds, insufficient token balance, Bitcoin dust and insufficient confirmed BTC were rejected. The interruption fixture exercised BTC and Ethereum USDC. |
| Token registry | The seven USDC entries and two USDT entries matched the issuer lists from [Circle](https://developers.circle.com/stablecoins/usdc-contract-addresses) and [Tether](https://tether.to/en/supported-protocols/). |
| Regression checks | Seven native tests passed against the unmodified chain engine in an isolated Rust test harness. Ten frontend payment and portfolio tests passed. The four new portfolio tests passed a focused TypeScript check. The additional historical-reader and transport simulations were temporary audit fixtures. |

Before shipping, rerun the focused tests on the candidate. From `apps/wallet/frontend` use `node --experimental-strip-types --test tests/portfolio.test.ts tests/payments.test.ts`. From `apps/wallet/frontend/src-tauri` use `cargo test --release --lib --locked chains::`.

- [x] Implement both fixes and cover the core decisions with automated regression cases.
- [ ] Exercise signed upgrades, rollback, returning-user authentication and canceled approvals on disposable desktop and phone profiles. Include legacy 1.x and 2.0.7. Follow the [desktop release checks](frontend/README.md).
- [x] Exercise local settlement, sender fees, recipient amounts and restored balances on Bitcoin regtest, a Solana validator and an EVM development node.
- [x] Check public fee and recovery methods and the initial native history request for all seven EVM networks without sending funds.
- [ ] Compare Base and OP fees to settled receipts and check paginated activity and token history in packaged builds.
- [ ] Confirm Apple credential permission denial and retry on disposable signed installs. Verify pending exchange approvals survive an upgrade.
- [ ] Verify history bounds, incomplete data, partial pricing and network labels on the release builds. Record the exact commit, build numbers and platforms checked.
