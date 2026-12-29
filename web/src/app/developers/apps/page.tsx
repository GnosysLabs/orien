import type { Metadata } from 'next'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = {
  ...pageMeta({
    title: 'Orien Mini Apps: apps and games inside Orien Wallet',
    description:
      'Build apps and games that open inside Orien Wallet on computers: take payments in ORN and Rays, keep leaderboards, and reach everyone with the wallet. Every version is reviewed.',
    path: '/developers/apps/',
  }),
}

const FEATURES: { title: string; text: string }[] = [
  { title: 'Edge to edge', text: 'Your app fills the Orien Wallet window under a slim bar with its name, on Mac, Windows and Linux.' },
  { title: 'Paid in ORN or Rays', text: 'Rays for tiny purchases, ORN for bigger ones, or both in one app. The wallet asks each time, and all of it goes to you.' },
  { title: 'Saves that follow people', text: 'What your app keeps in localStorage follows the person to every computer signed in to their account.' },
  { title: 'Made for games', text: 'Full window, no scroll bars, and Bluetooth or USB controllers through the standard Gamepad API.' },
  { title: 'Leaderboards', text: 'Post scores and show the top players, with their Orien Network names and pictures. No server of your own.' },
  { title: 'Their own Orien', text: 'Bring a player’s Orien into your app or game, just as it looks, with its name and outfit. One line draws it, moving.' },
  { title: 'Your own files', text: 'A player or viewer can keep a folder the person chooses, read-only, and open straight to it next time.' },
  { title: 'Its own window', text: 'People can pop an app out into a window of its own and keep it playing while they use the wallet.' },
  { title: 'Reviewed and walled off', text: 'Every version is reviewed. Apps reach only the servers they list and never touch the wallet itself.' },
]

const STEPS: { title: string; text: string }[] = [
  { title: 'Build it', text: 'Any web app or game engine that builds to plain files: an index.html and an orien-app.json beside it.' },
  { title: 'Try it in the wallet', text: 'Turn on Developer Mode in Settings, load your folder in the In development tab of Apps, and press Store page to see your Discover page.' },
  { title: 'Send it', text: 'Apply once to become an Orien developer, then upload one zip on the Submit an app page. Orien reviews it in depth, code included.' },
  { title: 'In Discover', text: 'Once approved, people find it in Apps › Discover under its category and add it in a click.' },
]

export default function AppsForDevelopersPage() {
  return (
    <main className="mx-auto max-w-[860px] px-5 pb-24 pt-14">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="text-3xl font-bold tracking-tight text-ink sm:text-4xl">Orien Mini Apps</h1>
        <a
          href="/developers/apps/submit/"
          className="inline-flex h-11 items-center rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
        >
          Submit an app
        </a>
      </div>
      <p className="mt-4 max-w-[640px] text-base leading-relaxed text-muted">
        Apps and games that open inside Orien Wallet on computers, edge to edge. They can ask people to pay
        in ORN, Rays or both, always through the wallet’s own prompt, and all of it goes to the app’s developer. Every
        version is reviewed before anyone can add it.
      </p>

      <ul className="mt-10 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {FEATURES.map((f) => (
          <li key={f.title} className="rounded-2xl border border-line bg-surface p-5">
            <h2 className="text-base font-semibold text-ink">{f.title}</h2>
            <p className="mt-2 text-sm leading-relaxed text-muted">{f.text}</p>
          </li>
        ))}
      </ul>

      <section className="mt-12">
        <h2 className="text-xl font-semibold text-ink">From your folder to Discover</h2>
        <ol className="mt-5 grid gap-4 sm:grid-cols-2">
          {STEPS.map((step, i) => (
            <li key={step.title} className="flex gap-4 rounded-2xl border border-line p-5">
              <span className="flex h-8 w-8 flex-none items-center justify-center rounded-full bg-surface text-sm font-semibold text-ink">
                {i + 1}
              </span>
              <div>
                <h3 className="text-base font-semibold text-ink">{step.title}</h3>
                <p className="mt-1.5 text-sm leading-relaxed text-muted">{step.text}</p>
              </div>
            </li>
          ))}
        </ol>
      </section>

      <section className="mt-12 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Build it with AI</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          The Orien mini apps skill teaches an AI coding agent (Claude Code, Codex and others) everything here: the
          manifest, sign-in and payments, checking payments on your server, controllers, testing and review. Unzip it and
          copy the <code>orien-mini-apps</code> folder into <code>~/.claude/skills/</code> for Claude Code or{' '}
          <code>~/.codex/skills/</code> for Codex, then ask it to build an Orien mini app.
        </p>
        <a
          href="/developers/apps/orien-mini-apps-skill.zip"
          download
          className="inline-flex h-11 items-center rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
        >
          Download the AI skill
        </a>
      </section>

      <section className="mt-12 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Start from a working app</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          The starter is a small app that sells the same thing for Rays or ORN. Unzip it, load its folder in
          Orien Wallet, and change it into yours. The same app is built into the wallet: in Developer Mode, the{' '}
          <b className="text-ink">In development</b> tab of Apps has <b className="text-ink">Try the demo app</b>.
        </p>
        <a
          href="/developers/apps/orien-mini-app-starter.zip"
          download
          className="inline-flex h-11 items-center rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
        >
          Download the starter app
        </a>
      </section>

      <section className="mt-12 space-y-4">
        <h2 className="text-xl font-semibold text-ink">What to send</h2>
        <ul className="space-y-3 text-sm leading-relaxed text-ink">
          <li>
            <b>One zip</b> of your app’s built files: <code>index.html</code> at the top, with <code>orien-app.json</code>{' '}
            beside it.
          </li>
          <li>
            <b>A square icon</b> of at least 512 × 512 pixels (PNG, JPEG or WebP), and <b>1 to 8 screenshots</b>, both inside
            the zip. The first screenshot is your app&apos;s card in Discover, so make it your best screen.
          </li>
          <li>
            <b>Its source code</b>, only if those files are built from other code (a bundler, a game engine): put that
            code in a folder named <code>source</code> at the top of the same zip. Orien takes it out before publishing:
            it stays private and is only used to review the app. An app written as plain HTML, CSS and JavaScript is its
            own source and needs none.
          </li>
        </ul>
        <pre className="overflow-x-auto rounded-xl border border-line bg-surface p-4 text-xs leading-relaxed text-ink">{`{
  "id": "my-app",
  "name": "My App",
  "version": "1.0.0",
  "description": "One line, up to 80 characters.",
  "category": "games",
  "about": "A few paragraphs people read before adding it.",
  "icon": "icon.png",
  "screenshots": ["shot-1.png", "shot-2.png"],
  "servers": ["https://api.my-app.com"],
  "permissions": ["pay", "leaderboard"]
}`}</pre>
        <p className="text-sm leading-relaxed text-muted">
          <b className="text-ink">servers</b> are the only addresses your app can reach (https:// or wss://, nothing after the
          name); the wallet blocks every other one. <b className="text-ink">permissions</b> say what your app may ask the
          wallet for: <code>signIn</code>, <code>pay</code>, <code>leaderboard</code>, <code>folder</code>, <code>pet</code>, any of
          them or none. Your servers must let the app’s pages read them
          (CORS). <b className="text-ink">category</b> is where Discover lists it: <code>games</code>,{' '}
          <code>entertainment</code>, <code>tools</code>, <code>finance</code>, <code>social</code> or{' '}
          <code>education</code>. Orien may move it to a better fit. For a game that plays best with a controller, add{' '}
          <code>&quot;bestWithController&quot;: true</code>: its page says so, and the wallet asks for a controller as it
          opens. A game whose best score is the lowest (a time) adds{' '}
          <code>&quot;leaderboard&quot;: {'{'} &quot;lowerIsBetter&quot;: true {'}'}</code>, and{' '}
          <code>&quot;most&quot;</code> there caps what a score can be. An app that needs a recent Orien Wallet (to take
          payments, say) adds <code>&quot;minWallet&quot;: &quot;2.9.7&quot;</code>: an older wallet offers to update
          itself instead of adding or opening the app.
        </p>
        <p className="text-sm leading-relaxed text-muted">
          To see your store page before you send it, turn on Developer Mode in Orien Wallet’s Settings, load your app’s
          folder in the <b className="text-ink">In development</b> tab of Apps, and press{' '}
          <b className="text-ink">Store page</b> under it. It shows the page as Discover will,
          and lists anything Discover would refuse.
        </p>
      </section>

      <section className="mt-10 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Take ORN, Rays or both</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          In Orien Wallet 2.9.7 and later your app can take either, or let people choose.{' '}
          <b className="text-ink">Rays</b> are a tiny unit, made for small things: a hint, an extra life, 50 gems.{' '}
          <b className="text-ink">ORN</b> is the coin, for bigger things: a full game, a month of a service. The wallet
          asks the person each time. Check <code>window.orien.currencies</code> and offer only what it lists.
        </p>
        <pre className="overflow-x-auto rounded-xl border border-line bg-surface p-4 text-xs leading-relaxed text-ink">{`const takes = (currency) => Boolean(window.orien?.currencies?.includes(currency))
raysButton.hidden = !takes("RAYS") // "25 Rays"
ornButton.hidden = !takes("ORN")   // "2.5 ORN"`}</pre>
      </section>

      <section className="mt-10 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Take ORN</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          ORN goes straight from the person’s wallet to the Orien address you choose, final within seconds. It is yours
          to keep, send or sell. ORN paid while you test is real, in Developer Mode too: use small amounts, and receive
          into another wallet of yours.
        </p>
        <pre className="overflow-x-auto rounded-xl border border-line bg-surface p-4 text-xs leading-relaxed text-ink">{`const paid = await window.orien.pay({ to: "64-character address", amount: "12.5", memo: "10 messages", order: "order-1182" })
// paid = { currency, from, to, amount, fee, seq, order, receipt }: from + seq name this payment exactly.
// Your server asks orien.network/api/market/apps/<your-app-id>/payments/<from>/<seq>
// for its receipt: your app's, for that order, final. Serve it once.

// With a nonce from your server, the same approval also signs the person in:
// paid then has { address, proof } too (permissions: "signIn" and "pay").`}</pre>
      </section>

      <section className="mt-10 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Take Rays</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          People earn Rays on Orien Network by taking part. In Orien Wallet 2.9.7 and later they can spend them in your
          app, up to 1,000 a payment and 2,000 a day. All of it goes to the account that owns the app, to spend as your
          own. Rays can’t be cashed out for ORN, and payments are final. Payments you make in your own app, or in one that
          isn’t published yet, are a test: nothing moves.
        </p>
        <pre className="overflow-x-auto rounded-xl border border-line bg-surface p-4 text-xs leading-relaxed text-ink">{`if (window.orien?.currencies?.includes("RAYS")) {
  const paid = await window.orien.pay({ currency: "RAYS", amount: "25", memo: "50 gems", order: "order-1182" })
  // paid = { currency, id, amount, memo, order, test }
  // Your server asks orien.network/api/market/apps/<your-app-id>/rays/<id>
  // for { id, app, rays, item, order, test, at }. Serve it once, and only when test is false.
}

// What this person bought in your app before, on any computer.
const payments = await window.orien.raysPayments()`}</pre>
      </section>

      <section className="mt-10 space-y-4">
        <h2 className="text-xl font-semibold text-ink">Inside the wallet</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          Everything else your app can ask the wallet for. <code>signIn</code> on its own, and payments in SOL or USDC,
          work only in Orien Wallet 1.x for now.
        </p>
        <pre className="overflow-x-auto rounded-xl border border-line bg-surface p-4 text-xs leading-relaxed text-ink">{`if (window.orien?.inWallet) {
  // The language the person picked in the wallet, such as "en", "de" or "zh-TW"
  // (Orien Wallet 2.9.7 and later). When they pick another, "orien#languagechange" fires on window.
  document.documentElement.lang = window.orien.language || "en"

  // Leaderboards: each player keeps their best score, under their Orien Network name.
  const posted = await window.orien.leaderboard.post(18450)
  // posted = { posted, signedIn, best, rank, improved }. Signed out, posted is false:
  // offer a button that calls window.orien.leaderboard.signIn(), then post again.
  const { top, you } = await window.orien.leaderboard.top({ limit: 10 })
  // top = [{ rank, name, picture, score, you }], best first. Boards: post(score, { board: "speedrun" }).

  // A folder the person chooses once, kept for your app, read-only.
  const kept = (await window.orien.folder.get()) || (await window.orien.folder.choose())
  const { files } = await window.orien.folder.list({ extensions: ["mp3", "flac"] })
  audio.src = window.orien.folder.url(files[0].path) // streams in parts, so it can seek

  // The person's own Oriens (Orien Wallet 2.9.7 and later): cosmetic, for games and pages.
  const { pet, pets } = await window.orien.pet.get() // pet is null when they have none
  if (pet) window.orien.pet.show(element, pet, { size: 160 }) // alive: it bobs and blinks
  // pet = { id, name, seed, stage, evo, outfit }. For a game engine:
  const sprite = await window.orien.pet.canvas(pet, { size: 256 })
}`}</pre>
      </section>

      <section className="mt-12 space-y-4 rounded-2xl border border-line bg-surface p-7">
        <h2 className="text-xl font-semibold text-ink">Ready to send it?</h2>
        <p className="max-w-[640px] text-sm leading-relaxed text-muted">
          Read the rules for apps, upload your zip, and follow its review. Your apps and every decision are on one page.
        </p>
        <a
          href="/developers/apps/submit/"
          className="inline-flex h-11 items-center rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
        >
          Submit an app
        </a>
      </section>
    </main>
  )
}
