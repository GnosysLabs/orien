# Multichain release audit

## 16 December 2026 UTC · Wallet 2.0.12 and TestFlight 1.8.11.35

All five builds came from `8b6129c1f44ca06f49a786c33385673da1a788c6`. Both wallet hosts enable `native-walletconnect` by default. Release builds fail if the feature is missing. The signed Mac app registers the `orienwallet` URL scheme.

- The live account page requests `orien_linkProfile` on `orien:mainnet`. All five release builds included the native feature and profile verification code. All seven focused WalletConnect checks passed. No live account was linked during release verification.
- The four public update feeds served 2.0.12. Signatures verified against the previous updater key and all ten public downloads matched the build hashes.
- Apple notarized the Mac app and disk image. The Windows installer, app and uninstaller passed Authenticode checks. The Linux AppImage unpacked successfully. Direct Android build 2000012 retained the previous signing certificate.
- App Store Connect reported build 1.8.11.35 as VALID and IN_BETA_TESTING with the external Beta Testers group assigned.

## 16 December 2026 UTC · Wallet 2.0.11 and TestFlight 1.8.11.34

All five builds came from `2867864314d03d82bcdb92d45c0cc37057b852c3`. This release includes Nexus, the two-page phone Home screen and chat search updates. Correction: the release builds omitted the native-walletconnect feature, so ORIEN verification through WalletConnect was unavailable. WalletConnect stays in the desktop sidebar and on phone Home. Its Settings shortcut was removed.

- The Mac, Windows, Linux and direct Android public feeds served 2.0.11. All four update signatures verified against the 2.0.10 key. All ten public download checks matched the build hashes.
- Apple notarized the Mac app and disk image. The Windows installer, application and uninstaller had valid signatures. The Linux AppImage unpacked successfully.
- The direct APK uses `network.orien.wallet`, version code 2000011 and the previous release certificate. The phone preview showed one Mine shortcut with a single label that changed with mining status. The signed release upgrade was not tested on a device.
- App Store Connect reported 1.8.11 build 1.8.11.34 as VALID and IN_BETA_TESTING with the external Beta Testers group assigned.
- The live Nexus endpoint returned fresh Xendris, weather, price and news data. No live payment was made during release verification.

## 16 December 2026 UTC · Wallet 2.0.10 and TestFlight 1.8.11.33

All five builds came from `1bc32b7d95108730e54706e1c0da66e363666336`. This release adds WalletConnect on seven EVM networks, connected app icons and WalletConnect Pay. Market stayed on its existing deployment.

- The desktop and direct Android feeds served 2.0.10. All four update signatures verified with the 2.0.9 public key. All five versioned downloads and five current links matched the [desktop checksums](https://orien.network/wallet/2.0.10/SHA256SUMS) and [Android checksum](https://orien.network/wallet/android/2.0.10/SHA256SUMS).
- Apple notarized the Mac release. The app and disk image passed ticket validation. Windows verified the installer, app and uninstaller signatures. The Linux AppImage unpacked with 1,058 files on both hosts. Android version code 2000010 matched the previous release certificate.
- App Store Connect reported iOS 1.8.11 build 1.8.11.33 as VALID and IN_BETA_TESTING with the external Beta Testers group assigned.
- WalletConnect Pay passed a simulated checkout. Live merchant payments and on-device upgrades of these release builds remain unverified.

## 16 December 2026 UTC · Wallet 2.0.9 and TestFlight 1.8.11.32

All five builds came from `9552aa23ebf23b0266964ffebaebbc006c05157c`. Market deployed `dffcf17c1f77a1f13047a74fdbec3bec5651baaf` on top of the previous live server before client distribution. The deployment suite passed 333 tests with seven ignored. Public profile search returned HTTP 200 with private, no-store caching. The validators endpoint also returned HTTP 200.

- macOS, Windows and Linux ship through the desktop feed. Android ships through its separate direct APK feed as 2.0.9, version code 2000009. The [release checksums](https://orien.network/wallet/SHA256SUMS) matched all five versioned downloads and five current links. All four update signatures verified with the previous release’s public key.
- Apple notarized the Mac build. Both the disk image and application passed ticket validation. Windows verified the installer, application and uninstaller signatures. The Linux AppImage unpacked with 1,058 files on both hosts. Android passed release certificate and package checks.
- Apple reported iOS 1.8.11 build 1.8.11.32 as IN_BETA_TESTING. The external Beta Testers group had 33 members at assignment. This is a TestFlight release.
- Ten focused tests passed for portfolio, username payments and idle updates. Live transfers, on-device upgrades and the full linking flow remain unverified for these builds.

## 15 December 2026 · Desktop 2.0.8 published

Desktop 2.0.8 shipped from `0dbcf8ca4983ca156811da11bbfcdcf594125514`. The earlier hold recommendation was overridden for desktop. Mobile releases were unchanged.

- Apple accepted the Developer ID build. Both the app and disk image passed notarization ticket validation.
- Windows verified the Authenticode signatures of the installer, packaged application and uninstaller. The Linux AppImage unpacked on the build and release hosts, with 1,058 files on the release host.
- All three update signatures verified against the public key from 2.0.7. The desktop feeds served 2.0.8 and the Android feed was unchanged. All four versioned files and the four current download links matched the [release checksums](https://orien.network/wallet/2.0.8/SHA256SUMS).
- Real device launch, signed upgrades and rollback, authentication prompts, recovery and packaged payment review remain unverified. The open checks at the end of this audit still apply.

## Receiving addresses in 2.0.9

One wallet unlock derives the public receiving addresses together. The [local cache](src/chains/address_book.rs) authenticates the addresses, profile and ORN owner with a device-local key. A missing key or invalid record requires verification again. Legacy records and linked profile addresses remain excluded. If storage is unavailable the wallet retains the verified addresses in memory and retries persistence on the next derivation. Spending still requires the existing transaction review and approval.

### Username payments

**Link wallet** publishes the selected wallet’s ORN, Solana, Bitcoin and shared EVM addresses together. A legacy verified wallet can use **Finish linking** without another ORN payment. The app asks for approval before publishing the additional addresses. Other local wallets remain separate. Removing the ORN link removes all of its destinations.

The challenge is requested before any proof payment. The client signs while the wallet is open, then releases the signer while it waits for ORN verification. Market checks all three signatures and saves the destinations in one transaction. A failed or interrupted confirmation can be resumed from the same wallet card. The public directory is only a source of recipient suggestions. It never supplies this wallet’s own Receive addresses.

Remaining device checks include using disposable accounts to check a fresh link, a legacy link, and a canceled link on each platform. Compare each suggested address against the recipient’s Receive screen. Unlink during review and confirm that a named Bitcoin or EVM transfer stops before signing.

## Original assessment

The review covered the shared multichain engine and the desktop and mobile wallet paths at `44088078`. The relevant chain engine and portfolio sources were unchanged at `e16a5e54`. This was a source and fixture audit. No installed wallet, user profile, device keychain, real funds or live broadcasts were used. The working checkout also contained separate authentication and packaging edits. Repeat the signed upgrade checks on the exact candidate that will ship.

## Release readiness follow-up

The numbered recovery changes are in `1b05e646`. The Apple credential changes are in `1b5149b1`. The Arbitrum recovery fix and regenerated mobile assets are in `de0afb4b`. The checks below used disposable data. These initial checks preceded the signed desktop build.

| Area | What passed locally | Remaining evidence |
| --- | --- | --- |
| Recovery | Restoring accounts 1 and 2 from a single backup reproduced the expected ORN, SOL, BTC and EVM identities. The desktop form and phone handlers rejected invalid account numbers. Phone backup and import preserved account 2. Pairing preserved numbered accounts and rolled back an incomplete import. | Restore on fresh devices using the packaged apps. Confirm account numbers and network addresses side by side. Check the recovery text in each supported language. |
| Upgrade and rollback | Temporary Rust harnesses compiled wallet readers from 1.12.27 (`90b69efe`) and 2.0.7 (`553780ec`) with local dependencies. Both test accounts rejected incorrect passwords, retained identical file contents after address verification, and opened with the old reader after the current writer rotated their fixture passwords. | Exercise signed installers, the updater, a failed update, rollback and a second update with active and stopped mining. Include device pairing and returning-user unlock. |
| Bitcoin | Bitcoin Core 30.2 regtest accepted a signed transfer of 12,345,678 sats. The quoted 282-sat fee, received amount and restored sender change matched. The harness used regtest address encoding, a local explorer adapter and a fixed fee rate. | The public three-block fee estimate was readable. Verify fee and change presentation in the signed app. |
| Solana | A local validator finalized SOL, USDC and two USDT transfers with synthetic SPL balances. The first USDT transfer created a recipient account for 2,039,280 lamports. The second required no deposit. All four fees were 5,000 lamports each. Restored balances matched. | Verify packaged transaction history and fee disclosures. |
| EVM | Anvil settled all 14 configured combinations of seven chain IDs and supported assets. The harness verified restored balances, recipient amounts and fees against the review. It used stand-in token contracts and fixed Base and OP fee oracles. | Verify fee reviews in the packaged wallet. Synthetic contracts cannot establish live issuer behavior. |
| Authentication | Local tests covered canceled prompts, late answers, wallet-specific approvals, password selection and locking. A temporary in-memory Keychain substitute exercised denied saves, denied reads, missing items, recovery and deletion with and without background prompt suppression. | Verify real Keychain permissions and biometrics on signed device builds. Some legacy exchange callers ignore approval storage errors. Check reapproval after a storage failure without repeating an order. |

### Provider and build checks

The shared network client queried read-only endpoints with synthetic or zero addresses on 15 December 2026. PublicNode returned HTTP 403 for the Arbitrum One finalized nonce. The wallet now verifies chain 42161 at [Arbitrum’s documented RPC](https://docs.arbitrum.io/chain-info) for that lookup. This first change affected only that lookup. The portfolio discloses this address lookup. All seven EVM chain ID, gas price, finalized nonce and first-page native history checks subsequently succeeded. Base and OP returned numeric L1 fee upper bounds and operator fees. These checks establish availability at the time of the test. They do not establish historical completeness or service capacity.

Desktop and phone frontend builds and the mobile add-ons completed. The frontend type check reported zero errors and six warnings. The macOS, iOS and Android Rust library checks passed through the Apple credential changes. The final Arbitrum logic compiled and ran in the shared Rust harness. The follow-up desktop builds are recorded below.

### Transaction lookup and activity checks

In a second pass, PublicNode rejected some recent, older or absent transaction hashes with HTTP 403 on BNB Smart Chain, Base, Arbitrum One, Polygon and OP Mainnet. This could keep a payment unresolved. In `625b68e1`, only a 403 on a receipt or transaction-by-hash read can trigger a fallback. The wallet checks the alternate endpoint’s chain ID first. Failed requests still return errors. Broadcasts never use this path. The shared portfolio discloses the additional lookups.

In a temporary Rust harness, the wallet retrieved a mined transaction and receipt on each of the seven EVM networks and received explicit null results for an absent hash. The three focused EVM regression cases passed. Repeat with both recent and older public transactions before release, including an absent hash. Confirm that a provider error cannot be mistaken for a missing transaction.

Ethereum’s history index also returned HTTP 500 for valid requests. In `bc2f0fa8`, its fallback uses Routescan with the same token and inclusive block limit. A public burn address exercised two pages for all 14 EVM network and asset combinations. Some time ranges had no matching transfers. Binplorer repeated a boundary transaction as expected. The UI merges records by hash. These checks covered network reads and parsing only.

### Fee comparison with public receipts

These figures are in wei. Each reconstruction uses the receipt’s effective gas price and gas used as inputs, applies the wallet’s execution margin and uses the unsigned legacy payload size for the [OP fee oracle](https://github.com/ethereum-optimism/optimism/blob/develop/packages/contracts-bedrock/src/L2/GasPriceOracle.sol) at that block. The operator fee was zero in each sample. Only the Base USDC transaction used legacy encoding. The other three were type 2. This checks the calculation after settlement. It does not measure how well a pre-send gas estimate predicts the final price.

| Network and asset | Block | Reconstructed estimate | Paid |
| --- | ---: | ---: | ---: |
| [Base ETH](https://basescan.org/tx/0x07b8e914f1023a650987311490638c7a75ee12a412041a6d4ea3afb5062753dc) | 70799211 | 154974732676 | 154974732676 |
| [Base USDC](https://basescan.org/tx/0x66b80333c299844dd79b12c0237199dfb2cf833600be6e575971acc0df4a6677) | 70799211 | 904671970898 | 754026732676 |
| [OP ETH](https://optimistic.etherscan.io/tx/0x9f29c04855f3e5053b615a5d8fcb333ce05e7d9b24c58695629943712463c14a) | 160875730 | 14071790765 | 14071790765 |
| [OP USDC](https://optimistic.etherscan.io/tx/0xf83c9ae0603fbb2cb60b19b97d5004a57db64b5786018f6a4331e2061cca36d0) | 160875732 | 984631456784 | 820819481765 |

### Desktop build evidence

The local 2.0.7 preflight used an archive of `02fca18e` plus the changes in `625b68e1` and `bc2f0fa8`, excluding the concurrent Orienverse changes in `ba5d3139`. All four patched source and generated files matched Git. Builds used Rust 1.96.1, locked dependencies and Tauri CLI 2.11.0 on Apple Silicon. No application or installer was launched. Repeat on the final merged candidate.

| Target | Verified locally | Still needed |
| --- | --- | --- |
| Windows x64 GNU | LLVM-MinGW release build with the C++ and unwind runtimes linked statically. Extracted the unsigned NSIS installer and verified the WebView2 loader and executable, accounting for Tauri’s NSIS marker. | Signed production build and native install, launch, update and rollback. |
| Linux x64 GNU | Release executable linked against Debian 12. All direct dependencies were present in the sysroot. | Build the shipping AppImage on Linux and check it on target distributions. |
| macOS arm64 | Test bundle identifier `network.orien.wallet.test`, version, icon, architecture and library paths. Signing skipped. | Signed upgrade, rollback and real permission flows on a separate account. |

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
- [x] Compare the Base and OP fee calculation with settled public receipts and exercise paginated EVM history in the shared engine.
- [ ] Check fee reviews, paginated activity and token history in the final packaged builds.
- [ ] Confirm Apple credential permission denial and retry on disposable signed installs. Verify pending exchange approvals survive an upgrade.
- [ ] Verify history bounds, incomplete data, partial pricing and network labels on the release builds. Record the exact commit, build numbers and platforms checked.
