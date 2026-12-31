# Orien Wallet 2.0 frontend

Orien Wallet 2.0 uses the Minimal layout. Desktop builds read an existing Orien profile after local authentication. The offline browser preview uses synthetic data. The released 1.x app still builds from `../ui`.

## Why Svelte

[Tauri serves static assets](https://v2.tauri.app/start/frontend/). The wallet already has its own navigation, CSS, offline dictionaries and native backend. [Svelte components](https://svelte.dev/docs/svelte/overview) let us keep familiar markup, scope styles to each component and replace manual redraws with [reactive state](https://svelte.dev/docs/svelte/$state). Vite builds the assets. SvelteKit would introduce routing and application conventions the current shell already handles.

[Vue single-file components](https://vuejs.org/guide/introduction.html#single-file-components) also fit. React would be attractive if the wallet and website shared a component library. The deciding factors here are how directly we can port existing screens and how little infrastructure is needed to maintain them. We haven't measured a performance advantage.

The 2.0 target starts at Safari 15.2, the [Svelte baseline](https://svelte.dev/docs/svelte/browser-support). [Vite's defaults](https://vite.dev/guide/build.html#browser-compatibility) target a newer Safari, so the build sets explicit targets. Keep the existing iOS 16 floor. Check the [actual WebView](https://v2.tauri.app/reference/webview-versions/) on the oldest supported machines before switching releases. A transpilation target alone cannot supply missing DOM APIs.

## Development

Use Node 22.13+ on the 22 line or Node 24+ and pnpm 10.30.3 from this directory.

```sh
pnpm install --frozen-lockfile
pnpm dev
```

| Command | Result |
| --- | --- |
| `pnpm build:live` | Local Mac app with Vite hot updates for the native desktop UI |
| `pnpm build:mac` | Local macOS app with the 1.x icon and an ad hoc signature |
| `pnpm build:desktop` | The desktop webview assets in `dist-desktop/` |
| `pnpm build:preview` | Self-contained `dist/Orien Wallet 2.0 Preview.html` for offline review |
| `pnpm build` | Static sample app in `dist/` for serving over HTTP |
| `pnpm build:host` | ESM entry `dist-host/wallet.js`, stylesheet `dist-host/assets/host.css` and local assets |
| `pnpm check` | Strict TypeScript and Svelte diagnostics |
| `pnpm test` | Focused Node tests for activity, wallet lifecycle, payments, Messages, Community, mining and rigs |

## Live editing on Mac

Run `pnpm build:live` once, then open `src-tauri/target/release/bundle/macos/Orien Wallet 2.0 Live.app`. Leave it open while editing this checkout. The lock screen says “2.0 Live” when connected. This build uses the same native commands as the Mac preview, with its own wallet, Keychain items, window and display preferences. It starts with no wallet and never reads the installed one. `pnpm dev` still serves the sample app separately.

The Live bundle starts its own Vite server on `127.0.0.1:14202` in desktop mode. Quitting the app stops the server. If the port is busy or the checkout or Node executable is unavailable, the bundled interface opens with a notice. Keep the checkout and its installed dependencies in place. This app is local to the development Mac.

Saving a Svelte component or CSS updates the open window. Replacing a component can reset its own state. A full page reload clears in-memory drafts and returns to setup on an empty installation or to the lock screen for an existing profile. Rebuild Live after changes to Rust, Tauri settings or the launcher. The regular `pnpm build:mac` app always uses embedded assets.

## Local build storage

The Mac and iPhone build scripts trim old Cargo intermediate files when this checkout's compiler cache exceeds 6 GiB. Active Cargo profiles are skipped. App bundles, signed packages, source and wallet data stay in place. Local debug and test builds keep line numbers in backtraces while omitting full debugger symbols and incremental compilation caches.

To audit compiler caches in older checkouts, pass their directories to the script. Add `--apply` to remove the reported intermediates.

```sh
python3 scripts/trim-cargo-cache.py /path/to/old-checkout
```

## First wallet

A fresh installation opens Create wallet and Restore wallet directly. The native setup prompts collect the new wallet password and handle recovery words. The session stays closed until the encrypted wallet is saved. Existing profile data or a shared CLI wallet keeps the normal unlock path.

Windows uses embedded setup dialogs. Linux uses GTK for setup and the desktop authentication agent for unlock. Use the lock button or Ctrl+L to lock manually on either platform. Changing focus or hiding the window leaves the session open.

## Windows and Linux previews

Build the desktop assets with `pnpm build:desktop`, then run `cargo build --release --locked --features tauri/custom-protocol` from `src-tauri` on the target machine. Keep the test executable separate from 1.x. Both versions use the same local wallet profile. Quit 1.x before testing. The Windows and Linux builds support first-wallet setup and place window controls in the wallet header.

The bundled Windows preview can send **real ORN**. Each payment, including resuming a pending payment, requires a new Windows authentication prompt with the amount, fee and both addresses. Encrypted wallets can use system approval alone after enrollment. Windows SOL and USDC transfers and Linux payments remain disabled.

Linux ships only as an AppImage. Build it from `src-tauri` with `cargo tauri build --bundles appimage`. As on Windows, Linux never shows a system or administrator prompt: the wallet opens straight away, as 1.x did, and the wallet password is the only check for payments and other signing.

Before shipping, exercise creation, cancellation, restore and returning-user unlock on both platforms. Verify a signed upgrade from the released 1.x packages, including a rollback, and a follow-up 2.x update. Test an active miner, a stopped miner and a failed update with disposable profiles.

## Mac app

Run `pnpm build:mac` with Rust, Cargo Tauri 2 and the macOS developer tools installed. The script creates and verifies `src-tauri/target/release/bundle/macos/Orien Wallet 2.0.app` for the current Mac. Installation and launch are manual. The shipped app is Orien Wallet (`network.orien.wallet`), replacing 1.x in place. `pnpm build:mac` overrides the name and ID (`network.orien.wallet2.preview`) so local builds never replace the installed wallet. The first window opens at 1200 × 768, limited to the available desktop. Subsequent launches restore the saved window size and position.

- For an existing profile, click Unlock to authenticate with macOS by default. Turning off the startup prompt requires Mac authentication. Use the lock button or Cmd+L to lock manually. Switching apps or hiding the window leaves the session open. Unlocking grants no payment approval.
- Each unlock starts at the current 1.x account. Click the wallet name or its icon to choose another saved wallet. The switcher shows the saved names, icons and ORN balances. It requests other balances only when opened. With more than four wallets, search by name or address. Hidden balances conceal the switcher.
- The 2.0 selection lasts until lock. Rust accepts only a public address present in the local wallet list and uses the same `Wallet::peek` lookup as 1.x. For older unsealed wallets this may derive the address locally. No wallet file, path or signing key goes to the webview. Switching discards the previous view and invalidates pending results. No selection is written to 1.x.
- Select Receive to see the wallet, network, full address, QR and copy action. The QR is generated locally with `uqr` and contains only the plain address. ORN uses the selected Orien address. SOL and USDC use the selected wallet's cached Solana public address. If the latter is missing or invalid, the app withholds the QR and copy action.
- Local activity appears first. Cmd+R refreshes from validators. The app also refreshes once per minute while in use. Validator activity is merged in memory. The balance is unavailable when it cannot be retrieved. If the network is offline, the next launch can only show locally saved history.
- When Activity is visible, the app looks up the displayed counterparties’ public addresses on Orien Network in batches of up to 100. It uses the validator directory for staking, and profile photos or the same locally generated avatars as Messages for people. The lookup sends no amounts, dates or saved contact names.
- Explorer fills the space to the right of navigation. It reads public pages from `https://orien.network/api/explorer` on demand. The overview refreshes every minute while active. Opening a specific address sends that address to the public Explorer. Opening the overview sends no wallet address. Explorer looks up public wallet names and animal nicknames for displayed rows in batches of up to 100 addresses at `/api/market/wallets/lookup`, without an account cookie. Search matches loaded names, local ORN contacts when visible and named validators. The wallet search and Explorer search are separate.
- Opening SOL or USDC queries Solana mainnet with the public address cached by the wallet. If the address is missing, choose Send and Set up to approve saving the public address on this Mac.
- In Contacts, choose Add contact to save a name and address. The ORN tab uses Orien addresses. SOL and USDC share the Solana address book and preserve capitalization.
- Both Mac builds can send real ORN, SOL and USDC. Each Mac payment uses one approval. For encrypted wallets the app asks for the wallet password in a native secure field unless a saved password is enabled for that action. With a saved password, or for an unencrypted wallet, macOS handles approval.
- Mining submits shares to validators. Community, Messages and Your rigs can post to Orien Network. The browser extension still connects through Wallet 1.x.

### Settings on Mac

- Settings → Edit Profile supports email sign-in, profile photos, banners, contact details and message privacy. The Network account, mini-app sync and Developer Mode are shared with Wallet 1.x. Signing out affects both apps. The browser preview uses sample data.
- Link a new device copies the wallets with recovery words to a receiving device. Use only a code displayed by your own device. Compare the emoji on both screens before approving the copy with macOS. Wallet passwords are requested in a native secure field. Recovery words stay outside the webview.
- Mac notifications are opt-in. The running app checks for increases in unread counts and new activity for the selected wallet at roughly 30-second intervals. Activity between checks can be missed. Closing to the menu bar keeps the process running. Quit from the menu bar to end it.
- This computer controls login, background mode, automatic updates and idle sleep. Each bundle keeps its own choices. Automatic updates default to on, unless 1.x's `updates-by-hand` file exists. The bundled Mac app can install newer signed 2.x releases. Reopen it to use the installed version. Live only checks for releases and continues to run the checkout.
- For a release check, use disposable accounts and wallets. Exercise denied permissions, relaunch, login, closing to the menu bar and quitting, real notification delivery, a signed update, profile edits, referrals, reporting and pairing on two test devices. Never test device linking with a production wallet.

### Mining

- Select Mining in the sidebar. Check the payout wallet and processor count before starting. Benchmark also starts mining if needed, measures several core counts and keeps mining at the recommended setting. Cancel restores the previous count. Stop mining ends both operations. A stop requested during RandomX preparation may take a minute.
- Closing the window hides it in the tray or menu bar by default. Mining always keeps the wallet open, even if you turn off **Keep running when closed**. Open the shortcut again to show the same wallet. Use **Quit Orien Wallet** in the tray menu to exit.
- While mining, the wallet requests an idle sleep inhibitor. Windows also uses High process priority until the worker exits. The separate **Keep this computer awake** option applies even while idle. The display can turn off.
- Mining runs until you stop it or quit, including while locked. Switching wallets preserves the original payout address. Stop and start again to change it. Installing an update saves the same `resume_mining` flag in the shared `settings.json` that 1.x uses, relaunches the app, and the new copy starts mining again once, on the same threads, without unlocking.
- Tuning starts from the 1.x core count or percentage and hardware-matched benchmark. Changes, the checkpoint cache and the device ID live in the 2.0 app data directory. The speed graph keeps up to 30 minutes in memory during an unlocked wallet visit. The expanded sidebar shows combined machine speed and offers quick controls after setup. Mining rewards opens the selected wallet’s ORN activity filter.
- Your rigs uses the Network account signed in through 1.x. The native reporter sends the machine name and tag, system, version, public payout address, speed, core count, epoch and counted shares while mining, then reports the stop. While preparing a new dataset the miner keeps reporting every five seconds with zero speed. The list refreshes every five seconds while open. Add a rig reveals a pairing code and a command for the selected wallet. Changing the code preserves existing pairings.
- The Mac target uses the shared `mining.rs` engine, the repository’s patched RandomX and the 1.x JIT entitlement. Large-page setup is only shown where supported. An optional host can supply `WalletBridge.controls.miner` including Android charge and pause state. Without a miner bridge, reward history is still accessible.
- The browser preview simulates these actions locally and resets on reload. Try Empty wallet for first setup or Catching up for a failed start and signed-out rigs. No preview action starts a CPU miner or sends reports.

### ORN payments

- Select Send, a contact, an address in Explorer or the Send action on a payment. Type an address, choose a recent recipient or another saved wallet, paste, or select a QR image. On supported phones the image picker can open the camera. Scanning is local and ignores payment amounts supplied by QR links. Search Orien Network explicitly to find linked wallets by username. Local contact suggestions work offline.
- Check the recipient, amount, fee, total and remaining balance on Review. Click the shortened address to see it in full. Approval shows saved names or Orien Network names alongside the shortened addresses. Max leaves room for the fee. Rust uses the selected profile and bundled network rules. Each send or resume requires a fresh approval for the exact payment. On Mac, canceling device approval or failing to unlock with the saved password ends the attempt without a second prompt.
- On Mac, turn on **Use Touch ID** in **Settings → Privacy and security** for each wallet. Enter the wallet password once, then confirm with Touch ID. For older wallets with a general 1.x Keychain password, Touch ID confirms importing it. Old ORN-only and WalletConnect-only permissions do not enable this switch. Each payment, swap, staking action, profile link, sign-in or other signature needs a fresh approval. Turning the switch off removes this signing password and returns encrypted wallets to password entry. App lock, recovery and device transfers stay independent.
- On Windows, **Remember wallet password** saves the ORN payment password in the current user's local Credential Manager. Other apps running as that Windows user can read a saved generic credential. You can opt in while confirming a new or restored wallet password, or during a payment. In that last case the app saves the password only after the payment is final.
- Both Mac builds and the bundled Windows preview **can move real funds**. Quit 1.x and lock any command-line signing session first. Never run another signer for this wallet during a payment. Wallet 2.0 serializes writers with a directory lock on Mac and a shared lock file on Windows. Before signing it checks for 1.x (the Mac bundle or Windows single-instance mutex), a command-line unlock marker and changes to the wallet file. Independent CLI commands, older writers and other devices do not share that lock.
- If confirmation is interrupted, refresh and check Activity. Review the signed order under Pending. Resume requires its exact digest and order number. A changed, finished or conflicting order cannot authorize a fresh payment. Non-payment orders must be handled by their original app. A final receipt shows the fee, time and order ID and links to the corresponding history row. Save as contact writes the 1.x address book locally. Background vault sync remains in 1.x.
- Receive uses the same plain address for copy, QR and the system share sheet. When the system accepts files, sharing includes a locally drawn PNG with the address. Copy remains available if the browser lacks sharing or QR generation fails.

### SOL and USDC payments

- Choose Send in the SOL or USDC tab. Paste a Solana wallet address or pick a saved contact. Enter an amount or choose Max and review the recipient, fee in SOL and any USDC account deposit before approving.
- The wallet records the signature before broadcasting and shares the receipt with 1.x. If a transfer is interrupted, reopen Send to check its status. Both tabs wait for the previous transfer to resolve before sending again.

### Apps

- Choose an icon in My Apps to open a separate, resizable window. Opening the same app again brings it forward. Hover over an icon and choose the info button to see its page.
- Right-click or hold an icon to arrange apps. Drag icons or use the arrow keys to move them. The red bin asks for confirmation before removal. Choose Done, press Escape or click empty space to finish. The order is shared with 1.x.
- Discover lists published apps, details, permissions and updates. The native host checks the package hash and approval signature. Close an app before updating or removing it. Removing an app can delete its local data.
- If account sync is enabled, opening Apps, refreshing, adding, rearranging or removing reconciles the library with Orien Network. Apps use local storage when offline. A successful pull enables save sync for that window. Development copies stay local.
- With Developer Mode enabled, use In development → Load a folder. Select the directory containing `orien-app.json` and `index.html`. Removing a development copy leaves its source folder intact.
- Mini apps can use declared leaderboards, read a folder the user selects and show the user's own Oriens (`window.orien.pet`, drawn by `src/miniapps/pet.ts`: run `pnpm build:app-pet` after changing how an Orien looks). They can ask to be paid in Rays, which go to the app's developer, or in ORN, sent to the address the app gives and recorded on Orien Network as that app's; the wallet asks the person each time. They can read which language the wallet is shown in. They cannot invoke wallet commands, ask for SOL or USDC, or ask for a sign-in proof except with an ORN payment.

### Community

- Open Feed to read People, Following or Network. Choose a name to visit a profile, a time to open a thread, or a hashtag to filter the feed. Cmd+K searches people, tags and posts. Escape steps back. On narrow screens, Explore and About show the information from the desktop sidebar.
- Scrolling loads earlier pages. While Feed is active it checks for new posts every 30 seconds. Choose New posts or refresh manually to load the latest page. Drafts and the selected filter survive visits to other screens in the same unlocked workspace. A wallet switch, Network account change or lock clears them.
- Guests can read public posts. Use Settings → Edit Profile to sign in. Link a wallet in Settings → Wallets. Members with a linked wallet can post, reply, react, vote, quote, repost and share into the public room. Photos are limited to four per post and 8 MiB each. GIF search contacts KLIPY from the device. YouTube playback uses the Orien embed on demand.
- Notifications open the relevant post, profile or conversation. Opening the notification list marks notices seen on Orien Network. The app saves the translation preference, frequently used emoji, Rays sound setting and IDs of announced rewards locally. Signed-in translation preferences also sync with the Network account.
- Tips use the host’s optional Send service (`WalletControls.payments` and `Snapshot.payment`). When available, review the exact address, amount and fee before approving. Only a matching confirmed order is associated with the post. The app may retry that association but never retries a payment. Builds without Send show the address and direct you to Wallet 1.x.

### Messages

- Messages uses the shared Orien Network account. The session stays in native code. If signed out, read the public room or sign in through Settings → Edit Profile. Public posting requires a linked wallet. Switching the selected ORN wallet does not switch the Network account.
- Pick a conversation, start one from a member search, open an ORN contact or follow a message notification. Cmd+K focuses inbox search and Cmd+F searches the selected thread. In the group chat and private groups a search covers the whole history and a result opens where it was said. A Market without `/search` is read back page by page instead. Earlier pages are available in groups and the public room. Room changes and member presence refresh while a conversation is open. Inbox previews and preloaded direct chats leave server unread flags unchanged.
- Enter sends and Shift+Enter inserts a line break. The room accepts 500 characters and direct and group chats accept 2,000. Reply, react, edit or remove a message from the thread. Attach photos or search KLIPY for GIFs. Private chats send words before media. A partial send retains the unsent parts. Check an uncertain result in the conversation before retrying.
- Use the conversation header for member profiles, group membership and admin controls, public room presence, moderation or muting. Direct chat options include reporting, blocking and deleting your copy. Legacy payment records are informational. There is no payment request action.
- YouTube links play inline in public, group and direct chats, including shared posts. The bundled app uses the Orien embed page. Live uses the privacy-enhanced YouTube player directly because its local origin cannot frame that page. The offline preview loads neither player.
- Translation uses the display language and the Network translation preference. The native client sends message IDs for translation. It fetches Orien pictures and KLIPY images without session cookies. The local Bottts Neutral avatar remains the fallback.
- The sidebar and Notifications show unread messages between visits. Only the room read position, mute preference and last notified message ID persist locally per Network account. Drafts and attachments stay in the unlocked workspace and clear when it changes or locks.
- Red envelope claims and the lucky wheel use the Network account. Sending a new envelope requires a host-provided `Messenger.fundEnvelope` that reviews, authorizes and signs a transfer and returns its finalized sequence. Without a signer, complete the send in Wallet 1.x. A failed chat announcement can be retried separately from funding.
- Other workspace features can call `useMessages().open(target)` from `src/features/messages/mailbox.svelte.ts` with a person, address, conversation ID, group ID or room message ID. Check `enabled()` for hosts without a messaging service.
- The browser preview simulates conversations locally. Nothing typed there goes to Orien Network.

To check the native reader with temporary data after building desktop assets, run `cargo test --release --locked --features tauri/custom-protocol` in `src-tauri`. The profile test uses a temporary directory and no live wallet.

## Minimal desktop preview

The activity list fills the available width. The left sidebar remembers whether it was folded into a 60 px icon strip on desktop and starts in that state below 1100 px. Hover or focus an icon for its label. The right pane closes completely and its toolbar button restores the previous pane. Below 940 px the same details pane takes the place of the list until closed. The preview opens a sample payment on wider windows. The native entry starts with the list alone.

- Select a payment to inspect and copy the exact amount, address and available ORN order ID or Solana signature. ORN totals include the recorded fee. Unstake requests and commission changes show only the fee. Up and down arrows step through rows when the list has focus in split view.
- Choose a direction, ORN category or local calendar range. The date filter applies only to loaded activity. The Solana reader provides recent transactions only.
- Contacts lists saved addresses on the selected network and other recent addresses. SOL and USDC share the Solana address book. Select a contact to see the exact address’s activity in the current currency. ORN rows have a separate Send action. Choosing Message looks up that address on Orien Network. Open Feed to browse Network profiles.
- Select the ORN balance to change precision. Hiding the balance removes history and the active payment from the DOM.
- In the iPhone and Android release UI (`../ui/index.html`), swipe the Home shortcuts or tap the dots to switch between the main 12 shortcuts (including Staking) and a second page starting with Crew. Open My Passport from the account menu or the cover under Profile → About. Use the postage stamp beside Message to swap with a member. On iPhone, Your rigs opens remote rigs. In the direct Android APK, Mine opens both This phone and Your rigs. The Play build omits mining shortcuts and the mining tracker. The balance card keeps the same height across networks. On networks with multiple tokens, tap the symbol beside the balance to switch tokens. Obsidian and Daylight keep the ORIEN sunrise fixed across coin tabs. Activity follows the selected network. Orienverse opens directly from Home. Nexus uses a single scrolling column and the same saved board as desktop. Use Edit to move or remove trackers. My mining shows remote rigs only. On phones, price alerts run while Nexus is open in the foreground with privacy mode off.
- On desktop, Nexus sits below Wallet. Edit board lets you drag tiles, move them with the arrow buttons or remove them. ORN market stays first. Use Add tracker to add any remaining trackers and scroll down to see them. Each tracker can appear once. Weather supports two cities and Price alerts supports three one-shot USD alerts.
- The Nexus ORN market defaults to Xendris (ORN/USDT). Use the market selector on the board or detail page to switch to ORIEN Exchange (ORN/SOL). This choice belongs to the board and does not change the wallet’s pricing, trading or payments. Market caches Xendris public v1 summary and recent trades separately. An unavailable source is never replaced with a different market. Both show the Exchange’s candle chart (`features/exchange/Chart.svelte`), and every price is in the currency chosen on the Exchange or beside the balance, or in dollars when that is SOL. One USDT counts as one dollar.
- Choose Add tracker → Social → YouTube. The starter channel is ORIEN Network. Follow up to 12 public channels by @handle, channel link or ID. This follows channels on the Nexus board only. Signed-in boards sync channel IDs. The wallet reads public feeds directly from YouTube while the tracker is visible and loads thumbnails from i.ytimg.com. Playback uses the existing ORIEN YouTube embed on demand.
- Nexus saves the board on this device and syncs signed-in edits with Market at `me/nexus`. Public prices, headlines and forecasts come from Market at `nexus`. Deploy the matching Market version before releasing the desktop build. The webview never calls those providers directly. On desktop, price alerts check the top 100 while the wallet is unlocked with privacy mode off. An alert pauses when its quote is unavailable or stale.
- Choose a theme or language in Settings. Appearance shows the colors of each theme. The sidebar keeps its gradient and reserves the remaining space for navigation. Display preferences persist under `orien-v2-minimal-display`.
- Use the sample selector to try an incoming payment, an empty account, catch-up and a failed read. Choose ORN, SOL or USDC in the currency tabs to see example balances and activity. When a tab has focus, the left and right arrows switch currencies. Home and End select the first and last tabs. Names, hashrate, confirmation status and totals in the sample are synthetic.

The standalone page blocks network access with its own content security policy. The browser switcher and Receive panel use deliberately invalid sample destinations. Community uses in-memory sample data, local pictures and simulated tips. Choose Empty wallet to browse as a guest or Catching up to see an account without a linked wallet. Send simulates balance changes, receipts and saved recipients in memory. Try **Interrupted send** to pause after review, **Pending payment** to resume an existing fixture, or **Validators offline** to use Receive without a balance. Changing scenarios resets the simulation. The sidebar opens the Mining page and shows an activity summary for staking. Choose Explorer or the network connection in the sidebar for the full network view. Select a payment bar or row to inspect a checkpoint. Search by address or checkpoint number with Cmd+K. Escape steps back. Wallet returns to the previous asset and selection. The website and wallet share Explorer data types and numeric formatting in `web/src/lib/explorer-data.ts`.

## Separate host integration prototype

The Mac app above uses `src/desktop` and its own Rust commands. The separate `pnpm build:host` entry exports `mountHome(target, bridge, initial, onPreferences)`. It requires an explicitly provided bridge and the current display preferences. It has no preview fallback. The host must mount after unlock, call `refresh()` on its normal cadence and call `dispose()` when locking or leaving the view. It owns preference storage. The preview entry must stay out of the app bundle.

- `src/services/tauri.ts` maps the existing Rust commands. `overview_now` reconciles local history before `activity` reads it. `wallets` checks that the selected address is still the expected one. Those commands can touch real data, so the preview never loads that module.
- `src/services/wallet.ts` subscribes before the first read, clears the view on a switch and ignores late results. The existing extension emits `wallet-switched`. The in-app `use_wallet` path must also invalidate the view when ported. For production, prefer a single Rust snapshot that tags both results with the same account. Separate queries cannot detect a rapid switch away and back without an event.
- `src/services/amount.ts` formats the decimal strings supplied by Rust. Rust owns arithmetic and fees. A missing balance displays a dash. Validator quorum comes from the backend.
- `src/labels.ts` selects the strings to take from the 15 existing language packs at build time. Translate explicit labels only. The 1.x translation observer must stay outside the Svelte subtree. New copy is in `src/additions.ts`. All palettes share the same layout, system font and local Orien and asset marks.

## Next milestones

1. Extend validator resolution and add stable order identifiers. Check lock and resume behavior with disposable profiles.
2. Coordinate a shared writer across all releases and the CLI before allowing them to sign concurrently. The ORN payment controls are optional and the legacy host prototype has no signing capability.
3. Expand the Solana history, contacts, explorer and staking views. Keep signing, recovery and approvals behind the existing native controls as their screens move over.
4. Check parity across desktop and mobile, including cold start, long histories, memory use, language changes and offline behavior. Keep shipping 1.x until the native build and rollback path have been validated.

## The Portal

The website closed its Portal, and `orien.network/portal/` now sends people to the download page.
The code still builds: these pages in a browser, without the wallet, with `pnpm build:portal`
(Vite mode `portal`, `src/portal`). No page on the website shows them. Where the app asks Rust,
the Portal asks Orien Network itself (`src/portal/network.ts`): a route, limit or refusal
changed in `src-tauri/src/{community,messages,settings}.rs` changes there too. `portal` in
`src/platform.ts` leaves out what needs a wallet.
