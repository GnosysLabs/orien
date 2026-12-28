---
name: orien-mini-apps
description: Build, test and submit mini apps for Orien Wallet: small web apps (HTML/CSS/JS, any framework or game engine) that open full-window inside the Orien Wallet desktop app, ask people to pay in ORN, Rays or both through the wallet's own prompt, keep leaderboards on Orien Network, and show the person's own Orien pet. Use when the user wants to make an Orien mini app, write or fix an orien-app.json manifest, use window.orien (inWallet, signIn, pay, raysPayments, leaderboard, pet, language), check a Rays, ORN, SOL or USDC payment or a sign-in proof on their server, package an app for review, test it with Developer Mode, or submit it on orien.network.
---

# Orien mini apps

A mini app is a small web app that runs **inside Orien Wallet on computers** (Mac, Windows, Linux). It is never in the phone app. It opens edge to edge in the wallet's window, under a thin Orien bar (about 52 px tall) that shows the app's icon and name, and **Close**. There is no Back button: if your app has pages, give it its own way back. Everything below the bar is the app's.

Orien is a quantum-safe cryptocurrency; its coin is **ORN**, with nine decimals (1 ORN = 1,000,000,000 units). Payments are final within seconds.

Build the app as plain web files. Any framework or engine works (React, Svelte, Vue, Phaser, three.js, PixiJS, WebAssembly), as long as the **built output** is static files that run from the app's own folder.

## The rules the wallet enforces

Apps run sealed off from the wallet. Plan for these from the start; they are not configurable:

- **Files**: served from the app's own package only, at `orienapp://localhost/<id>/` (on Windows `http://orienapp.localhost/<id>/`). Use **relative paths** for everything (`./assets/app.js`, not `/assets/app.js`). In Vite set `base: './'`; in Create React App set `"homepage": "."`; in Next.js use a static export with relative asset paths.
- **Network**: the app can reach **only the servers listed in its manifest** (`https://` or `wss://` origins). Everything else is blocked by the wallet's content policy: fetch, XHR, WebSocket, images, media, fonts. Images and fonts from the app's own files, `data:` and `blob:` always work.
- **CORS**: your servers must let the app's pages read them. Answer with `Access-Control-Allow-Origin` set to the request's `Origin` (it is `orienapp://localhost` on Mac/Linux and `http://orienapp.localhost` on Windows) or `*`. Without it, calls fail even to a listed server.
- **Scripts**: inline scripts, `eval`, WebAssembly and blob workers are allowed. Frames (`<iframe>`), plugins and form posts are not.
- **Navigation**: the app can't leave its own pages, open new windows or pop-ups. `window.open` and external links do nothing. Single-page apps can use `history.pushState`, but the wallet adds no Back button: draw your own navigation (a back arrow, tabs, a home button) where your design needs it.
- **No wallet access**: the app can't read keys, balances or files, and can't call the wallet's internals. The only way to the wallet is `window.orien` (below). Anything else is refused.
- **Storage**: `localStorage`, `sessionStorage`, IndexedDB and cookies are the app's own, kept between launches, separate from the wallet and from other apps. Removing the app deletes them.
- **No downloads, camera, microphone or location**: an app can't save files to the computer, and requests for the camera, microphone, location and similar are refused without asking.
- **Synced with the account**: when the person is signed in to Orien Network, `localStorage` (up to 1 MB) follows them to every computer: the wallet starts the app from the account's copy and saves changes back about 1.5 seconds after each one. The latest copy wins, so keep each record under its own key (`"save.slot1"`, `"reading.<id>"`) rather than one big value. IndexedDB, cookies and `sessionStorage` stay on the computer. It's private to the person's account but not end-to-end encrypted: never keep secrets, keys or tokens in `localStorage`. Apps loaded in Developer Mode don't sync.
- **Avoid** `alert`, `confirm` and `prompt`: build your own dialogs.
- **Window size**: an app always opens in the wallet's wide window, at least 860 points wide (if the wallet is in its small size it widens for the app, and goes back when the app closes). The window can't be resized while the app is open, so the size holds for the whole visit, but it differs between people and computers: from about 860 × 600 points up to full screen. Make the layout fill whatever it gets; there is no phone layout to design.

## window.orien

Present only inside Orien Wallet. Detect it rather than assume it:

```js
const inOrien = Boolean(window.orien?.inWallet)
// window.orien.app → { id, name } of this app
// The wallet sets window.orien before your scripts run; "orien#initialized" also fires on window.
```

A payment (and a sign-in, where the wallet has it) shows the **wallet's own prompt**: the person answers there, then comes back to your app. Each promise rejects with an `Error` whose `message` is a plain sentence you can show (for example, the person chose not to pay). An app may only use the calls its manifest lists in `permissions`; others are refused.

### What works in current wallets

**In Orien Wallet 2.9.7 and later, apps can take ORN and Rays**, either one or both in the same app.

`window.orien.currencies` lists what `pay` can take in the wallet the app is running in. Always check it, and hide any way to pay that isn't on it:

```js
const takes = (currency) => Boolean(window.orien?.currencies?.includes(currency))
if (takes("RAYS")) showRaysButton()
if (takes("ORN")) showOrnButton()
```

| Orien Wallet | `currencies` | `signIn` |
|---|---|---|
| 2.9.7 and later | `["ORN", "RAYS"]` | refused, except with an ORN payment (`nonce`) |
| 2.0 to 2.9.6 | `[]`: every payment is refused | refused |
| 1.11 to 1.x | `["ORN", "SOL", "USDC"]` | works |
| before 1.11 | not there: pays only in ORN | works |

So `signIn` on its own, and `pay` in SOL or USDC, are refused with a message in today's wallets. An app that can't do without payments sets `"minWallet": "2.9.7"` in `orien-app.json`, and older wallets offer to update.

### Rays or ORN?

| | Rays | ORN |
|---|---|---|
| What it is | Orien Network's points, a tiny unit people earn by taking part | Orien's coin, with a real market price |
| Good for | Microtransactions: a hint, an extra life, 50 gems | Bigger things: a full game, a month of a service, a credit pack |
| Amount | Whole numbers, 1 to 1,000 | Up to 9 decimals, any size |
| Goes to | The app's own developer, always | Any Orien address you choose |
| You can | Spend them on Orien Network; they can't be cashed out | Keep, send or sell it |
| Fee | None | The network's small fee, which the payer pays on top |
| The person needs | To be signed in to Orien Network | A wallet with enough ORN |

Both are asked for in the wallet every time, and both are final. You can offer one thing for either, and let the person choose:

```js
const GEMS = { memo: "50 gems", rays: "25", orn: "2.5" }      // the same thing, two prices of your choosing
const PAY_TO = "your 64-character Orien address"

async function buyGems(currency) {                            // from a button: "25 Rays" or "2.5 ORN"
  const order = crypto.randomUUID()                           // with a server, use its own order id
  const paid = currency === "RAYS"
    ? await window.orien.pay({ currency: "RAYS", amount: GEMS.rays, memo: GEMS.memo, order })
    : await window.orien.pay({ currency: "ORN", to: PAY_TO, amount: GEMS.orn, memo: GEMS.memo, order })
  // Rays: paid.id names the payment. ORN: paid.from and paid.seq do. Your server looks it up and serves it once.
  return currency === "RAYS" ? { currency, id: paid.id, order } : { currency, from: paid.from, seq: paid.seq, order }
}

raysButton.hidden = !takes("RAYS")
ornButton.hidden = !takes("ORN")
```

### The person's language: `orien.language`

In Orien Wallet 2.9.7 and later, `window.orien.language` is the language the person has picked in the wallet, which can differ from the computer's. Show your app in it when you have it, and in English when you don't. It needs no permission.

```js
const mine = ["en", "de", "ja"]                                      // the languages your app has
const pick = () => {
  const code = window.orien?.language || navigator.language || "en"  // older wallets have no orien.language
  return mine.find((l) => l === code) || mine.find((l) => l === code.split("-")[0]) || "en"
}
draw(pick())
window.addEventListener("orien#languagechange", () => draw(pick()))  // they picked another while the app is open
```

It is one of `en`, `de`, `es`, `fr`, `hi`, `id`, `ja`, `ko`, `nl`, `pt`, `ru`, `tr`, `vi`, `zh` (Simplified Chinese) or `zh-TW` (Traditional Chinese); more may come. The codes work as they are in `<html lang>` and in `Intl` (`new Intl.NumberFormat(window.orien.language)`).

### Sign in: `orien.signIn({ nonce })`

Refused in Orien Wallet 2.0 and later. To know who paid there, [pay and sign in at once](#pay-and-sign-in-at-once-orienpay-to-amount-memo-nonce-).

```js
// 1. Your server makes a one-time nonce (up to 200 characters) and remembers it.
const { nonce } = await fetch("https://api.example.com/sign-in/nonce").then((r) => r.json())
// 2. The wallet asks "Sign in to <id>.apps.orien.network?"; no ORN moves.
const { address, proof } = await window.orien.signIn({ nonce })
// 3. Send both to your server, which checks the proof.
await fetch("https://api.example.com/sign-in", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ address, proof }) })
```

On the server, check the proof offline with Orien's checker (download `https://orien.network/orien-sign-in.js`, no dependencies, MIT):

```js
const { verifySignIn, newNonce } = require("./orien-sign-in.js")
const address = verifySignIn(proof, { origin: "https://<your-app-id>.apps.orien.network", nonce })
// Throws with a plain reason if the proof isn't good. Accept each nonce once, then forget it.
```

The **origin is always `https://<id>.apps.orien.network`**, where `<id>` is your manifest's `id`. A proof is good for five minutes.

### ORN: `orien.pay({ to, amount, memo, order })`

Works in Orien Wallet 2.9.7 and later, and in 1.x.

```js
const paid = await window.orien.pay({
  to: "64-character Orien address",   // 64 hex characters
  amount: "12.5",                     // ORN, as a string, up to 9 decimals
  memo: "10 message credits",         // optional, up to 120 characters, shown to the person
  order: "order-1182",                // optional, up to 120 characters: your server's id for what's bought
})
// paid → { currency: "ORN", from, to, amount, fee, seq, order, receipt }
// amount and fee are plain numbers as text ("1250.5") from Orien Wallet 2.9.7; 1.x wrote "1,250.5".
```

The wallet shows the app's name, the amount, the recipient and the memo, and sends only if the person presses **Pay** (with their password or Touch ID when needed). `pay` resolves once the payment is **final**. The memo is shown in the prompt; it is **not** written to the network.

- `currency` is `"ORN"` when left out.
- If the person doesn't have enough ORN, the wallet tells them how much more they need and `pay` rejects. Your app is never told how much someone has.
- If the payment was sent but the network didn't confirm it in time, `pay` rejects with a sentence telling them to finish it from Send in Orien Wallet. It may still go through: show the sentence, and don't ask for the payment again by yourself. Until it's finished, another ORN payment is refused before anything is shown. The wallet records its receipt when it can, so support can look it up by the payer's address and the payment's number.

**Every ORN payment has its own name: `from` and `seq`** (the payer's address and the payment's number in their account). No other payment has both. In Orien Wallet 1.12 and later, the wallet also records a **receipt** on Orien Network as it pays, signed by the paying wallet: this payment was for this app, for this `order`. `receipt` is `true` once it's recorded (rarely `false`, if Orien Network couldn't be reached; the payment still went through). See [Confirm a payment on your server](#confirm-an-orn-payment-on-your-server).

### Pay and sign in at once: `orien.pay({ to, amount, memo, nonce })`

For a paid service that also needs to know who paid (a reading, a credit pack), pass a `nonce` from your server. The person sees **one** prompt, "Pay 1 ORN to My App?", which says it also signs them in; pressing Pay signs them in first, then pays. The app needs both `signIn` and `pay` in its manifest's `permissions`.

```js
const { nonce, payTo, price } = await fetch("https://api.example.com/challenge", { method: "POST" }).then((r) => r.json())
const paid = await window.orien.pay({ to: payTo, amount: price, memo: "One reading", nonce })
// paid → { from, to, amount, fee, seq, address, proof }
await fetch("https://api.example.com/reading", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ nonce, proof: paid.proof, from: paid.from, seq: paid.seq }) })
```

On the server: check the proof with `verifySignIn` (it gives the wallet's address, which must equal `paid.from`), then confirm that exact payment (`from`, `seq`) as below, and use it once. Have the server hand the app its receiving address, price and an order id, rather than writing them into the app.

A wallet can't pay its own address: while developing, receive into a separate wallet (in Orien Wallet: Wallets → Add) and pay from your main one.

### SOL and USDC: `orien.pay({ currency, to, amount, memo })`

Refused in Orien Wallet 2.0 and later: take ORN or Rays there. Orien Wallet 1.11 to the last 1.x can also pay in **SOL** or **USDC** (Circle's, on Solana), from the wallet's own Solana account to your Solana wallet address. Check `window.orien.currencies`, and always offer ORN or Rays as well.

```js
if (window.orien.currencies?.includes("USDC")) {
  const paid = await window.orien.pay({
    currency: "USDC",                   // "ORN" (the default), "SOL" or "USDC"
    to: "Solana wallet address",        // your own wallet's address, not a token account
    amount: "4.99",                     // as a string: up to 6 decimals for USDC, 9 for SOL
    memo: "order-1182",                 // optional, up to 120 characters: shown to the person AND written on Solana
  })
  // paid → { currency, from, to, amount, fee, memo, signature, state }
}
```

The prompt shows the amount, Solana's network fee (paid in SOL, about 0.000005) and, for USDC sent to an address that has never held USDC, the SOL that opens its USDC account (about 0.002). The wallet waits up to a minute for Solana to confirm: `state` is `"confirmed"` or `"finalized"`, rarely `"pending"` (check again later). A failed payment rejects, and nothing is paid. `nonce` works as with ORN: one prompt pays and signs in.

On the server, look the payment up by its `signature` with Solana's `getTransaction` (`{"encoding": "jsonParsed", "maxSupportedTransactionVersion": 0, "commitment": "confirmed"}`) and check: no error (`meta.err` is null); for SOL, your address's balance rose by the amount (`meta.postBalances` minus `meta.preBalances` at its index in `transaction.message.accountKeys`); for USDC, `meta.postTokenBalances` minus `meta.preTokenBalances` for mint `EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v` and owner your address rose by the amount; the memo is the order's; and the signature hasn't been used before. Put a unique order id in the memo to match payments to orders.

### Rays: `orien.pay({ currency: "RAYS", amount, memo, order })`

Rays are Orien Network's points: people earn them by taking part (posts, replies, the lucky wheel, battles) and spend them in the Rays shop. In Orien Wallet 2.9.7 and later they can spend them in your app too, and **all of it goes to you**: to the Orien Network account that owns the app. Rays aren't a coin. You can spend the ones you get as your own, but they can't be cashed out for ORN.

```js
if (window.orien?.currencies?.includes("RAYS")) {
  const paid = await window.orien.pay({
    currency: "RAYS",
    amount: "25",             // whole Rays, 1 to 1,000, as a string
    memo: "50 gems",          // required, up to 120 characters: what it's for, shown to the person
    order: "order-1182",      // optional, up to 120 characters: your own id for what's bought
  })
  // paid → { currency: "RAYS", id, amount, memo, order, test }
}
```

- It needs `"pay"` in `permissions`. There is no `to`, and no `nonce`: Rays only ever go to the app's own developer.
- The wallet shows the app, the amount, what it's for and who gets it, and pays only if the person presses **Pay**. Every payment is asked for. Call `pay` from a button, one at a time.
- The person must be signed in to Orien Network in their wallet. If they aren't, `pay` rejects with a sentence saying so: show it.
- If they don't have enough Rays, the wallet tells them how many more they need and `pay` rejects. Your app is never told how many Rays someone has.
- One person can pay up to 2,000 Rays a day across all apps.
- A payment is final. There are no refunds, so give what was bought as soon as `pay` resolves.
- People earn at most about 30 Rays a day from posts and replies, and shop items cost 60 to 1,000. Price with that in mind.
- If the app takes only Rays, set `"minWallet": "2.9.7"` in `orien-app.json`.

**Check it on your server.** If a server of yours gives what was bought, never trust the app's word. Send it `paid.id` and look the payment up:

```
GET https://orien.network/api/market/apps/<your-app-id>/rays/<payment id>
→ { "id": "<payment id>", "app": "my-app", "rays": 25, "item": "50 gems", "order": "order-1182", "test": false, "at": 1798500000 }
```

Serve the order only when the answer is `200` (a `404` means your app has no such payment), `test` is `false`, `rays` is at least the price, `order` is the order you're serving, and you haven't used this `id` before (keep the ones you've served). An app with no server can go by `paid` itself.

**What someone bought before: `orien.raysPayments()`**

```js
const payments = await window.orien.raysPayments()
// → [{ id, amount, memo, order, test, at }]: this person's Rays payments in your app, newest first
```

Use it to give back what they bought on another computer, and as the app opens, for a payment whose answer never reached the app (it was closed, or the network dropped). If `pay` rejects saying the payment couldn't be confirmed, look here for its `order` before asking again.

**Test payments.** Nothing moves, and `test` is `true`, when you pay in your own app, and in Developer Mode when the app has never been published. The wallet's prompt says it's a test. The lookup answers for these too, with `"test": true`: **never serve a test payment as a real one**, except to yourself.

### Leaderboards: `orien.leaderboard`

Orien Network keeps leaderboards for apps: no server of your own. Add `"leaderboard"` to `permissions`. Each player keeps their **best** score per board; anyone can look.

**Posting is automatic.** A player whose Orien Wallet is signed in to Orien Network is on the boards under their Orien Network username and picture the moment you call `post`: there is no prompt, no approval and nothing to choose, in the wallet or in your app. Don't add a "share your score?" step or an opt-in; just post when a run ends. The only time a player sees anything is when their wallet isn't signed in to Orien Network: then `post` returns `signedIn: false`, and you offer the sign-in button below.

```js
const lb = window.orien?.leaderboard            // undefined outside the wallet: hide your leaderboard UI
const posted = await lb.post(18450)              // a whole number, 0 or more
// posted → { posted: true, signedIn: true, best, rank, improved }
// Signed out → { posted: false, signedIn: false }: show "Sign in to put 18,450 on the leaderboard"
// with a button that calls:
const { signedIn } = await lb.signIn()           // the wallet's own Orien Network sign-in, over the app
if (signedIn) await lb.post(18450)               // then post the score that was waiting

const { top, you, signedIn: viewerSignedIn } = await lb.top({ limit: 10 })   // up to 100
// top → [{ rank, name, picture, score, you }], best first; picture is an https address or null.
// you → the player's own entry when they're further down than the limit, else null.
```

- Boards: `post(score, { board: "endless" })` and `top({ board: "endless" })`. `"main"` is the default; names are 1–24 lowercase letters, digits and dashes; up to 10 boards per app.
- Higher wins. For a time or a move count, set `"leaderboard": { "lowerIsBetter": true }` in `orien-app.json`; add `"most": 3600` there to refuse scores above what's possible (a score above `most` is rejected).
- A time: post milliseconds and add `"format": "time"`, and the app's page in Discover shows `2:21.022`.
- Several boards: name them in order, `"boards": [{ "id": "easy", "name": "Easy" }, { "id": "hard", "name": "Hard" }]`; the app's page shows the first, with a button for each. Example for a fighting game's fastest wins:

```json
"leaderboard": { "lowerIsBetter": true, "format": "time", "most": 3600000,
  "boards": [{ "id": "polite", "name": "Polite" }, { "id": "spicy", "name": "Spicy" }] }
```
- Post when a run ends (each call keeps only the best, so posting every run is fine). Scores come from the player's computer, so nothing proves them: keep `most` honest, and Orien can take a cheating score down.
- Boards exist once the app is in Discover. In Developer Mode, an app whose `id` is already published posts to its real board; a new app's calls are refused until it's approved.
- Signing in is the reason to: say what it gets them (their name on the board, their saves on every computer) next to the button, at the moment it matters (the end of a good run).

### A folder of the person's files: `orien.folder`

For a music player, a photo viewer, a reader: add `"folder"` to `permissions`. The person chooses a folder once in the wallet's own folder picker; the wallet keeps it for the app, **read-only**, so next time the app opens straight to it. The app can read only that folder (and the folders inside it), never change anything, never anything outside it.

```js
const folder = window.orien?.folder              // undefined outside the wallet: fall back to <input type="file">
let kept = await folder.get()                    // { name } of the folder chosen before, or null
if (!kept) kept = await folder.choose()          // the wallet's folder picker; null if they cancel. Call it from a button.
const { name, files } = await folder.list({ extensions: ["mp3", "m4a", "flac"] })
// files → [{ path: "Album/01 Song.mp3", size, modified }], every file in it and its folders (hidden files left out)
audio.src = folder.url(files[0].path)            // an address in the app's own origin: <audio>, <video>, <img>, fetch()
const head = await fetch(folder.url(path), { headers: { Range: "bytes=0-1048575" } })   // read part of a file
await folder.forget()                            // the app no longer keeps it
```

- Files are served in parts (`Range`), so audio and video seek without loading the whole file; one answer gives up to 16 MB. A file over 64 MB can only be read in parts: `fetch` without a `Range` header gets status 413 for it.
- To read tags or thumbnails, fetch the first megabyte with `Range` rather than whole files.
- `list` gives up to 100,000 files. Keep what you work out (tags, covers) in IndexedDB keyed by `path`, `size` and `modified`, so the next open is quick.
- Removing the app forgets the folder. Nothing in it is uploaded or synced; only the app's `localStorage` follows the account.

### The person's own Orien: `orien.pet`

An **Orien** is the pet people adopt in Orien Wallet: a small creature drawn from its own number, so no two look alike, that grows and wears outfits. Add `"pet"` to `permissions` and your app can show the person's own Orien just as it looks in the wallet: a sidekick in a game, a mascot on a page, a player's piece on a board. In Orien Wallet 2.9.7 and later.

```js
const orienPet = window.orien?.pet               // undefined in older wallets, outside the wallet, or without "pet" in permissions
const { signedIn, pet, pets } = await orienPet.get()
// pet  → the Orien they keep in Messages, or null when they have none
// pets → every Orien they have (up to 12), that one first: let them pick a sidekick
// Each → { id: 412, name: "Nova", seed: 90210, stage: "Local", evo: 0, outfit: { hat: "hat-crown" } }
```

- `id` stays the same for good: keep what an Orien earns in your app under it. `name` can be shown as it is, with `textContent`.
- `stage` is its level by days fed: `"Visitor"`, `"Local"` (7), `"Regular"` (30) or `"Legend"` (100). `evo` is how far it has evolved by battling: 0, 1 or 2. `outfit` has any of `hat`, `face`, `neck`, `back` and `aura`, or is null.
- There's no prompt. The app's page in Discover says **See your Oriens and their names**, so say in `about` what you do with it.
- Signed out, `signedIn` is `false` and `pet` is null: ask them to sign in to Orien Network in Orien Wallet. With no Orien, use a character of your own, and keep the app playable without one.
- Ask again when your app opens, not every frame: names, outfits and levels change, though rarely while someone plays.

**On a page**, `show` puts it in an element, alive: it bobs, blinks and breathes, and what it wears moves with it.

```js
const shown = orienPet.show(document.getElementById("sidekick"), pet, { size: 160 })
shown.hop()                                      // one hop: a point scored, a tap
shown.eat()                                      // eats for two seconds
shown.update({ mood: "asleep" })                 // any option, or { pet: another }
shown.remove()
```

**In a game engine or on a canvas**, `canvas` gives a still picture: a square, see-through `<canvas>` with the Orien standing on its bottom edge. Move it with your engine.

```js
const sprite = await orienPet.canvas(pet, { size: 256 })
const asleep = await orienPet.canvas(pet, { size: 256, mood: "asleep" })
ctx.drawImage(sprite, x, y, 96, 96)              // 2D canvas
this.textures.addCanvas("sidekick", sprite)      // Phaser
new THREE.CanvasTexture(sprite)                  // three.js
```

Options for both: `size`, its width and height in pixels (160 for `show`, 256 for `canvas`; make a canvas at least twice the size it's seen at); `mood`, `"happy"` (the usual), `"hungry"` or `"asleep"`; `view`, `"whole"` (the usual) or `"face"`, a close-up for small round pictures. `show` also takes `label`, the words a screen reader says (its name otherwise).

- **Other players' Oriens**: to draw someone else's in a multiplayer game, send the object from `get` through your server and draw it there. Only `seed` is needed; anything unknown in the rest is ignored, so it's safe to draw what another app sent.
- **For looks only**: it comes from the person's computer, so nothing proves it to your server. Don't give anything of value for a level or an outfit.
- **Never the private side**: what an Orien remembers and what its owner says to it are not in there and can't be asked for. An app can't talk as the Orien, feed it, dress it or change it.
- Drawing works without `get`, so you can build with a made-up one: `orienPet.show(element, { seed: 13, stage: "Legend", outfit: { hat: "hat-crown", back: "back-cape" } })`.

### Confirm an ORN payment on your server

**Never trust the app's word that a payment happened.** Send `paid.from` and `paid.seq` to your server and look up that exact payment there. Its receipt says which app and order it was for:

```
GET https://orien.network/api/market/apps/<your-app-id>/payments/<from>/<seq>
→ { "app": "my-app", "from": "<payer>", "seq": 41, "to": "<your-receiving-address>",
    "amount": "12500000000", "order": "order-1182", "memo": "10 message credits",
    "final": true, "recorded": 1764720000 }
```

Serve the order only when: the answer is `200` (a `404` means no receipt for **your** app: another app's payment, or none), `final` is `true` (the network shows the payment, and `amount` and `to` are what the network shows), `to` is your receiving address, `amount` (in units: 12.5 ORN = `"12500000000"`) is at least the price, `order` is the order you're serving, and you haven't used this `from` + `seq` before (keep the pairs you've served). That's all: an old payment can't be counted again, and apps that share a receiving address never count each other's payments.

`final` is `false` only for a moment if Orien Network hasn't caught up yet: ask again a few seconds later.

**Wallets before 1.12, or `receipt: false`:** there's no receipt (the lookup answers `404`), but `from` + `seq` still name the payment exactly. Find it in your receiving address's activity on the explorer, and give that address to your app alone:

```
GET https://explorer.orien.network/api/explorer/address/<your-receiving-address>
→ { "balance": "...", "activity": [ { "kind": "received", "amount": "12500000000", "counterparty": "<payer>", "seq": 41, "epoch": 141, "time": null }, ... ] }
```

Serve it when an entry has `kind` `"received"`, `counterparty` equal to `from`, `seq` equal to `seq`, and the amount you expect, and you haven't used that `from` + `seq` before. Without a receipt nothing ties a payment to an order, so a payment made earlier and never served could be put forward for a new one; where that matters, set `"minWallet": "1.12.0"`. `time` stays `null` until the hour's checkpoint even though the payment is already final. Full details: https://explorer.orien.network/api/ and https://orien.network/developers/

## The package

A zip with `index.html` and `orien-app.json` **at the top level** (not inside a folder), plus the icon, screenshots and everything the app loads.

```json
{
  "id": "my-app",
  "name": "My App",
  "version": "1.0.0",
  "description": "One line, up to 80 characters.",
  "category": "games",
  "about": "What it does, in a few paragraphs. Say plainly if and why it asks for Rays or ORN.",
  "icon": "icon.png",
  "screenshots": ["shot-1.jpg", "shot-2.jpg"],
  "servers": ["https://api.my-app.com", "wss://live.my-app.com"],
  "permissions": ["signIn", "pay"]
}
```

| Field | Rule |
|---|---|
| `id` | 3–40 characters: lowercase letters, digits, dashes; not starting or ending with a dash. Yours once your first version is approved. |
| `name` | 1–30 characters. |
| `version` | `major.minor.patch`, numbers only. Every new submission needs a higher version; a published version never changes. |
| `description` | One line, 1–80 characters. |
| `category` | Where Discover lists it: `games`, `entertainment`, `tools`, `finance`, `social` or `education`. Optional, but an app without one shows under All only. Orien may move it to a better fit. |
| `bestWithController` | Optional, `true` for a game that plays best with a controller. Its page in Discover shows **Best with controller**, and as the app opens the wallet shows a card asking the player to press a button on their controller, with **Play without one**. The card goes the moment a controller answers, so don't draw your own. Keyboard controls must still work. |
| `about` | Up to 4,000 characters. |
| `icon` | Required. **Square, at least 512 × 512 px**, PNG, JPEG or WebP, up to 1 MB. Full-bleed artwork; the wallet rounds the corners itself. |
| `screenshots` | Required: **1 to 8** pictures of the running app, inside the zip. Landscape, around 1280 × 800 or larger. **The first one is your card in Discover**, shown 16:9 across the top: pick your best-looking screen, with the action near the middle. |
| `servers` | Up to 20 origins, `https://` or `wss://`, with nothing after the host name or port (no path, no trailing slash). List every server the app talks to. |
| `permissions` | Any of `signIn`, `pay`, `leaderboard`, `folder`, `pet`. List only what the app uses. `pay` covers ORN and Rays (and SOL and USDC in 1.x). |
| `minWallet` | Optional: the oldest Orien Wallet the app runs in, such as `"1.11.0"`. Set it when the app uses something a recent wallet added (payments, in ORN or Rays, `orien.pet` and `orien.language` need 2.9.7). An older wallet shows **Update Orien Wallet to Add** (or **to Open**, for a copy already added) and never installs or updates into a version it can't run; wallets before 1.11 don't see such an app in Discover at all. |
| `leaderboard` | Optional: `"lowerIsBetter": true` when the lowest score wins, `"most"`: the highest score that can be real, `"format": "time"` for milliseconds, `"boards"`: up to 10 `{ id, name }`. See Leaderboards. |

Package limits (the app, without `source/`): 50 MB zipped, 150 MB unzipped, 4,000 files. The whole upload, source included, is up to 100 MB. No hidden files (names starting with `.`), no symlinks, no `..` in paths. macOS `__MACOSX/` folders are ignored.

An app written as plain HTML, CSS and JavaScript (no build step) is its own source: zip its folder as it is, with nothing else.

```bash
(cd my-app && zip -r -X ../my-app-1.0.0.zip . -x "*/.*" -x ".*" -x "__MACOSX/*")
```

An app **built** from other code (a bundler, TypeScript, a game engine export) adds that code in a `source/` folder. Make the one zip from the project folder, with the build in `dist/`:

```bash
rm -rf upload && mkdir -p upload/source && cp -R dist/. upload/ && rsync -a --exclude node_modules --exclude dist --exclude upload --exclude '.*' ./ upload/source/ && (cd upload && zip -r -X ../my-app-1.0.0.zip . -x "*/.*" -x ".*" -x "__MACOSX/*") && rm -rf upload
```

## Design so it feels at home

- People can **pop an app out** into a window of its own (the button beside Close), keep it running (music keeps playing) and use the wallet or other apps meanwhile. That window keeps the size the app had in the wallet and can't be resized. Keep working when it's in the background.

- Full-bleed: give the page its own background edge to edge; don't draw a phone-sized column in the middle of a big window.
- Dark-first works best beside the wallet. Generous spacing: nothing cramped against edges or other elements.
- Don't draw your own top bar with a close button: the Orien bar already has your name and Close.
- Actions are buttons, not underlined text.
- Show clearly what something costs before calling `pay`, and show the result after.

## Games and controllers

Apps get the standard web Gamepad API, so Bluetooth and USB controllers (Xbox, PlayStation, Switch Pro, most others) work with no setup or permission.

- Read them with `navigator.getGamepads()` once per frame inside `requestAnimationFrame`, and listen for `gamepadconnected` / `gamepaddisconnected`.
- A controller appears only after the player presses a button on it while your app is open: show "Press any button on your controller" until then.
- For a game that's best with a controller, set `"bestWithController": true` in `orien-app.json`: the wallet shows the "press any button on your controller" card for you as the app opens, and the badge on its page.
- Prefer `gamepad.mapping === "standard"` (button 0 is the bottom face button, axes 0/1 the left stick); offer keyboard controls too, since many players have no controller.
- Input arrives only while Orien Wallet is the active window, so pause the game on `blur`.
- Engines that use the Gamepad API (Phaser, Babylon.js, Three.js add-ons, Godot's web export, Unity WebGL) work as they are.

## Test it in Orien Wallet: Developer Mode

This skill itself is at https://orien.network/developers/apps/orien-mini-apps-skill.zip, for anyone you work with.

A working example to start from: the **demo app**, a small app that sells the same thing for Rays or ORN. In Developer Mode, **Apps → In development → Try the demo app** loads it; its files are the starter at https://orien.network/developers/apps/orien-mini-app-starter.zip (unzip, load the folder, change it into yours).

1. In Orien Wallet on a computer: **Settings → Developers → Developer Mode** on.
2. **Apps → In development** (the tab Developer Mode adds) **→ Load an app from a folder**, and choose the folder that holds `index.html` and `orien-app.json` (your build output).
3. The app appears in the In development tab, apart from the apps added from Discover: if your app is already published, the published copy stays in My Apps beside it, and the two keep separate storage. Leaderboards, sign-in and payments from the dev copy act as your app's own id. Open it as people will. After a rebuild, close and open it again to load the new files; press and hold it (or right-click) and press the red bin on its corner to remove it, which takes it off without touching the folder.
4. Press **Store page** under it to see its Discover page as people will (icon, screenshots, description, category, permissions, servers), with a list of anything the submission would refuse. Fix those before you submit.

Keep the project folder outside iCloud Drive (not on a synced Desktop or Documents): the wallet reads the app's files straight from the folder, and iCloud can hold a file back or swap it out mid-test. A folder under your home, such as `~/Dev/my-app`, is best.

Developer Mode applies the same walls as a published app (only listed servers, `window.orien` only for the listed permissions, real payment prompts), so what works there works after review. It is relaxed only on the icon and screenshots, which the submission checks. Rays you pay in your own app, or in one not published yet, are a test and nothing moves. **ORN paid while testing is real**, in Developer Mode too: test with small amounts, and receive into another wallet of yours.

## Submit it

1. Go to **https://orien.network/developers/apps/** and sign in with Orien Network.
2. Upload **one zip** with your app at its top (`index.html`, `orien-app.json` and everything they load). If those files are built from other code, put that code in a folder named **`source/`** beside them; Orien takes it out before publishing: it stays private and is used only for review. Hidden files and `node_modules` inside it are left out. Plain HTML, CSS and JavaScript need no `source/`.
3. The package is checked at once (manifest, icon, screenshots, files); fix anything it names and upload again.
4. Then Orien reviews every file in depth, source included, and approves or rejects. The page shows the decision and, when not approved, why.
5. Approved versions appear in **Discover** in Orien Wallet exactly as submitted. People add it from its page, which shows its screenshots, what it can ask for and which servers it talks to.

Reviews look for, and reject: hidden or obfuscated code (packed scripts, encoded code that is decoded and run), data sent anywhere the description doesn't explain, payments the description and about text don't make clear, repeated or surprising payment prompts, fake wallet prompts or forms asking for a recovery phrase or password, attempts to reach the wallet's internals or unlisted servers, and anything harmful, deceptive, illegal or adult. Minified builds of well-known libraries are fine; for a built app, the source lets reviewers check the rest.

Each update is a new version and is reviewed again. Once approved it reaches everyone who added the app by itself: wallets fetch new versions in the background and when the app opens, never while it's open, and people never press an Update button. Orien can pull an app from Discover at once if it's reported and found harmful.

## A minimal app

`index.html`:

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Tip Jar</title>
  <style>
    body { margin: 0; min-height: 100vh; display: grid; place-items: center; background: #0b0d0a; color: #eef2e8; font: 16px/1.5 system-ui, sans-serif; }
    button { padding: 12px 22px; border: 0; border-radius: 999px; background: #c8f26b; color: #0d1a05; font: 600 15px system-ui, sans-serif; cursor: pointer; }
  </style>
</head>
<body>
  <main>
    <h1>Tip Jar</h1>
    <p id="state">Send a small tip in ORN.</p>
    <button id="tip">Tip 1 ORN</button>
  </main>
  <script>
    const TO = "PUT-YOUR-64-CHARACTER-ADDRESS-HERE"
    const state = document.getElementById("state")
    document.getElementById("tip").onclick = async () => {
      if (!window.orien?.inWallet) return (state.textContent = "Open this in Orien Wallet to tip.")
      try {
        const paid = await window.orien.pay({ to: TO, amount: "1", memo: "A tip, thank you!" })
        state.textContent = `Thank you! Payment ${paid.seq} from ${paid.from.slice(0, 6)}… is on its way.`
      } catch (error) {
        state.textContent = error.message
      }
    }
  </script>
</body>
</html>
```

`orien-app.json`:

```json
{
  "id": "tip-jar",
  "name": "Tip Jar",
  "version": "1.0.0",
  "description": "Send a tip in ORN.",
  "category": "tools",
  "about": "A one-button tip jar. Each tip is 1 ORN, shown in Orien Wallet before it's sent.",
  "icon": "icon.png",
  "screenshots": ["shot-1.png"],
  "servers": [],
  "permissions": ["pay"],
  "minWallet": "2.9.7"
}
```

## Checklist before submitting

- [ ] `index.html` and `orien-app.json` at the top of the zip; every path relative.
- [ ] Icon square, at least 512 px; 1–8 screenshots; all inside the zip and named in the manifest.
- [ ] Every server the app calls is in `servers`, and each answers with CORS for the app's origin.
- [ ] `permissions` lists exactly what the app uses.
- [ ] With `leaderboard`: the UI hides when `window.orien?.leaderboard` is missing, and a signed-out player gets a Sign in button where their score is shown.
- [ ] Description and about say plainly what the app does and what it charges for.
- [ ] Only currencies in `window.orien.currencies` are offered.
- [ ] Payments confirmed on your server from the network (by `id` for Rays, with `test` false; by `from` and `seq` for ORN), never from the app's word.
- [ ] Sign-in proofs checked on your server with origin `https://<id>.apps.orien.network`.
- [ ] Tested in Orien Wallet with Developer Mode, at a small and a large wide-window size (resize the wallet before opening the app: it can't be resized while the app is open).
- [ ] With more than one language: the app opens in `window.orien.language`, and in English when it doesn't have that one.
- [ ] A `category` set, and **Store page** in Developer Mode shows nothing Discover would refuse.
- [ ] Version higher than the one already published.
