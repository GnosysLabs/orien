import Link from 'next/link'
import { ArrowRight } from 'lucide-react'
import type { Metadata } from 'next'
import { SupplyCurve } from '@/components/SupplyCurve'
import { WalletDownload } from '@/components/WalletDownload'
import { IPhoneApp } from '@/components/IPhoneApp'
import { AndroidApp } from '@/components/AndroidApp'
import { Phone, Shot } from '@/components/home/Shot'
import { Themes } from '@/components/home/Themes'
import { VillageVideo } from '@/components/home/VillageVideo'
import { WalletTour } from '@/components/home/WalletTour'
import { SiteYouTube } from '@/components/SiteYouTube'
import { DiscordIcon } from '@/components/Header'
import { DISCORD, INTRODUCTION_VIDEO_ID } from '@/lib/brand'

export const metadata: Metadata = {
  title: { absolute: 'Orien: the quantum-proof cryptocurrency, final in a blink' },
  alternates: { canonical: '/' },
}

const BENEFITS = [
  {
    title: 'Final in a blink',
    body: 'A payment is final in about a sixth of a second across the internet. No blocks to wait for, no "confirmations", and never stuck behind anyone else’s payment.',
  },
  {
    title: 'Ready for quantum computers',
    body: 'Quantum computers will break the signatures most cryptocurrencies rely on today. Orien’s signatures rest on one well-studied building block, the BLAKE3 hash, which they cannot break that way.',
  },
  {
    title: 'A fair launch from nothing',
    body: 'No pre-mine, no sale, no founder’s share. The network started with zero coins, and every coin is earned. Its start was tied to a Bitcoin block announced in advance, so nobody could mine before everyone else.',
  },
  {
    title: 'A small, fair fee',
    body: '0.1% of each payment, never more than 1 coin. The same share whatever a coin is worth. Fees go to the validators who keep the network running.',
  },
]

/** What else is in the wallet, for the list near the end. */
const ALSO = [
  ['Ten networks, one wallet', 'Orien, Solana, Bitcoin, Ethereum, Base, BNB, Arbitrum, Polygon, Avalanche and Optimism.'],
  ['Payments to people', 'Save contacts and pay by name. Every payment comes with a receipt anyone can check.'],
  ['Crews', 'Mine and stake as a team, meet weekly goals, and climb the leaderboard.'],
  ['Your own explorer', 'Every checkpoint, wallet and validator on the network, without leaving the app.'],
  ['WalletConnect', 'Sign in and pay on other apps, and approve each request yourself.'],
  ['Open source', 'Read every line of it. Your keys stay on your device.'],
] as const

/** The phone app's pages, left to right. */
const PHONES = [
  ['orientube', 'OrienTube on a phone'],
  ['messages', 'Orien Group Chat on a phone, with a red envelope of ORN'],
  ['wallet', 'Orien Wallet’s home screen on a phone'],
  ['orienverse', 'The Orienverse on a phone, during the lantern festival'],
  ['collectables', 'Collectables on a phone'],
] as const

const H2 = 'text-balance text-3xl font-bold leading-[1.08] tracking-tight text-ink sm:text-5xl'
const BODY = 'mt-5 text-base leading-relaxed text-muted sm:text-lg'
/** Out of the site's column, to the edges of the window. */
const WIDE = 'relative left-1/2 w-screen -translate-x-1/2'

export default function HomePage() {
  return (
    <div className="mx-auto max-w-[1040px]">
      {/* Hero: the wallet itself */}
      <section className="pt-5 text-center sm:pt-4">
        <h1 className="mx-auto max-w-5xl text-balance text-[2.6rem] font-bold leading-[1.02] tracking-[-0.035em] text-ink sm:text-6xl">
          No other coin <span className="pearl-text bg-clip-text text-transparent">comes with this.</span>
        </h1>
        <p className="mx-auto mt-5 max-w-2xl text-balance text-base leading-relaxed text-muted sm:text-lg">
          Orien is a quantum-proof cryptocurrency that settles in a blink. Its wallet is where you mine it, trade it,
          send it, and meet everyone else who does.
        </p>
        <div className="mt-7 flex flex-wrap items-center justify-center gap-x-5 gap-y-3">
          <Link href="/try/" className="pearl-fill flex h-12 items-center gap-2 rounded-xl px-6 font-bold transition hover:brightness-105">
            Get Orien Wallet <ArrowRight className="h-4 w-4" aria-hidden />
          </Link>
          <p className="text-sm text-muted">Free for Mac, Windows, Linux, iPhone and Android</p>
        </div>
        <IPhoneApp />
        <AndroidApp />
      </section>
      <section aria-label="Look around Orien Wallet" className={`${WIDE} mt-12 px-4 md:mt-8`}>
        <div className="mx-auto max-w-[897px]"><WalletTour /></div>
      </section>

      {/* Mine */}
      <section className="grid items-center gap-10 pt-28 sm:pt-40 lg:grid-cols-[0.8fr_1.2fr] lg:gap-14">
        <div>
          <h2 className={H2}>Press one button. Earn ORN.</h2>
          <p className={BODY}>
            Mining runs on the computer you already have. The wallet tests your processor, finds its sweet spot, and
            every hour the new ORN is shared among everyone who worked for it.
          </p>
          <p className={BODY}>
            Rather let your ORN do the work? Stakers share a quarter of every hour’s new coins.
          </p>
        </div>
        <Shot name="mining" crop={[224, 98, 1136, 590]} small={[224, 98, 640, 560]} className="rounded-xl ring-1 ring-white/15 xl:-mr-24"
          alt="Mining in Orien Wallet: speed, share of the network and the processor’s sweet spot" />
      </section>

      {/* Trade */}
      <section className="pt-28 sm:pt-40">
        <div className="grid gap-x-14 lg:grid-cols-[1.1fr_0.9fr] lg:items-end">
          <h2 className={H2}>A full exchange, with nobody in the middle.</h2>
          <p className={BODY}>
            Live charts, an order book, and trades straight between two wallets. Either both of you get paid, or both
            get your coins back.
          </p>
        </div>
        <Shot name="exchange" crop={[224, 48, 1136, 580]} small={[224, 48, 545, 580]} className="mt-10 rounded-xl ring-1 ring-white/15 sm:mt-14 xl:-mx-16"
          alt="ORN and SOL on Orien Wallet’s exchange: price chart, order book and buy form" />
      </section>

      {/* The Orienverse, moving, from edge to edge */}
      <section className={`${WIDE} mt-28 sm:mt-40`}>
        <div className="relative overflow-hidden">
          <VillageVideo className="block h-[68vh] min-h-[440px] w-full object-cover sm:h-[92vh]" />
          <div className="absolute inset-x-0 top-0 h-28 bg-gradient-to-b from-black to-transparent" aria-hidden />
          <div className="absolute inset-x-0 bottom-0 h-3/5 bg-gradient-to-t from-black via-black/70 to-transparent" aria-hidden />
          <div className="absolute inset-x-0 bottom-0 px-4 pb-2">
            <div className="mx-auto max-w-[1040px]">
              <h2 className="text-balance text-4xl font-bold leading-[1.02] tracking-[-0.03em] text-white sm:text-7xl">It has its own world.</h2>
              <p className="mt-4 max-w-xl text-base leading-relaxed text-white/80 sm:text-lg">
                Adopt an Orien. Feed it, dress it up, give it a house. The village has weather, festivals and a
                newspaper, and life goes on there while you’re away.
              </p>
            </div>
          </div>
        </div>
      </section>
      <section className="grid items-center gap-10 pt-16 sm:pt-24 lg:grid-cols-[1.25fr_0.75fr] lg:gap-14">
        <Shot name="battle" crop={[224, 50, 1136, 800]} small={[224, 112, 600, 690]} className="rounded-xl ring-1 ring-white/15 xl:-ml-24"
          alt="A battle in the Orienverse between Moss and Echo" />
        <div>
          <h2 className="text-balance text-2xl font-bold tracking-tight text-ink sm:text-4xl">Then take it into battle.</h2>
          <p className={BODY}>
            Pick your moves, read the skies, and bring a friend’s Orien along. It’s a proper game, and it lives next to
            your balance.
          </p>
        </div>
      </section>

      {/* People */}
      <section className="pt-28 sm:pt-40">
        <h2 className={`${H2} max-w-3xl`}>You won’t be holding it alone.</h2>
        <p className={`${BODY} max-w-2xl`}>
          Chat with everyone, message a friend, tip a good post, or drop a red envelope and watch people race to open
          it. Messages arrive in your language, whichever of fifteen that is.
        </p>
        <div className="relative mt-10 sm:mt-14">
          <Shot name="messages" crop={[224, 0, 1136, 850]} small={[552, 0, 640, 850]} className="rounded-xl ring-1 ring-white/15 sm:mr-[16%] xl:-ml-16"
            alt="Orien Group Chat, with members, OrienBot and someone’s Orien joining in" />
          <Phone name="messages" className="absolute -bottom-14 right-0 hidden w-[25%] sm:block xl:-right-10"
            alt="The same chat on a phone, with a red envelope of ORN" />
        </div>
      </section>

      {/* Watch and collect */}
      <section className="grid gap-x-10 gap-y-16 pt-32 sm:pt-52 lg:grid-cols-12">
        <div className="lg:col-span-7 xl:-ml-16">
          <Shot name="orientube" crop={[224, 50, 1136, 800]} small={[240, 130, 580, 580]} className="rounded-xl ring-1 ring-white/15" alt="OrienTube: a featured video and the latest from members" />
          <h2 className="mt-6 text-2xl font-bold tracking-tight text-ink sm:text-3xl">OrienTube</h2>
          <p className="mt-2 max-w-md leading-relaxed text-muted">
            Videos from members, right inside the wallet, with subtitles in your language.
          </p>
        </div>
        <div className="lg:col-span-5 xl:-mr-16 lg:pt-40">
          <Shot name="collectables" crop={[249, 292, 814, 552]} small={[249, 292, 545, 552]} className="rounded-xl ring-1 ring-white/15" alt="Pieces of the collection Genesis At The End" />
          <h2 className="mt-6 text-2xl font-bold tracking-tight text-ink sm:text-3xl">Collectables</h2>
          <p className="mt-2 max-w-md leading-relaxed text-muted">
            Moving art with one owner each. Buy a piece with ORN, show it on your profile, sell it whenever you like.
          </p>
        </div>
      </section>

      {/* Mini apps */}
      <section className="grid items-center gap-10 pt-28 sm:pt-40 lg:grid-cols-[0.75fr_1.25fr] lg:gap-14">
        <div>
          <h2 className={H2}>It even has its own apps.</h2>
          <p className={BODY}>
            Sixty thousand books with a librarian. Tarot, shooters, a paper theatre, homepages like it’s 1999. Add one
            and it opens right inside the wallet on your computer.
          </p>
          <Link href="/developers/apps/" className="mt-5 inline-flex items-center gap-1.5 font-semibold text-pearl hover:underline">
            Make your own <ArrowRight className="h-4 w-4" aria-hidden />
          </Link>
        </div>
        <Shot name="apps" crop={[250, 170, 730, 640]} className="rounded-xl ring-1 ring-white/15 xl:-mr-24"
          alt="Mini apps in Orien Wallet: Alexandria, Arcanum Nexus, Curiouser and Cyberscape" />
      </section>

      {/* The phone app */}
      <section className={`${WIDE} pt-28 sm:pt-40`}>
        <div className="mx-auto max-w-[1040px] px-4 text-center">
          <h2 className={`${H2} mx-auto`}>It fits in your pocket, too.</h2>
          <p className={`${BODY} mx-auto max-w-xl`}>
            The same wallet, the same people and the same Orien, on iPhone and Android.
          </p>
        </div>
        <div className="mt-10 flex snap-x snap-mandatory items-start gap-5 overflow-x-auto px-[14vw] pb-16 sm:mt-14 sm:gap-6 lg:justify-center lg:overflow-visible lg:px-6">
          {PHONES.map(([name, alt], i) => (
            <Phone key={name} name={name} alt={alt}
              className={`w-[72vw] max-w-[270px] shrink-0 snap-center lg:w-[17.5vw] ${['lg:mt-20', 'lg:mt-8', 'max-lg:order-first', 'lg:mt-8', 'lg:mt-20'][i]}`} />
          ))}
        </div>
      </section>

      {/* Themes */}
      <section className="pt-28 sm:pt-40">
        <h2 className={`${H2} mb-10 sm:mb-14`}>Make it look like yours.</h2>
        <div className="xl:-mx-16"><Themes /></div>
      </section>

      {/* Everything else */}
      <section className="pt-28 sm:pt-40">
        <h2 className={H2}>And that’s still not all of it.</h2>
        <dl className="mt-10 grid gap-x-14 sm:mt-14 sm:grid-cols-2">
          {ALSO.map(([title, body]) => (
            <div key={title} className="border-t border-line py-6">
              <dt className="text-lg font-semibold text-ink">{title}</dt>
              <dd className="mt-1.5 leading-relaxed text-muted">{body}</dd>
            </div>
          ))}
        </dl>
      </section>

      {/* The coin itself */}
      <section className="pt-28 sm:pt-40">
        <div className="grid items-center gap-10 lg:grid-cols-2 lg:gap-14">
          <div>
            <h2 className={H2}>The coin underneath is just as good.</h2>
            <p className={BODY}>No blocks. No waiting in line. Validators sign off on each payment as it arrives.</p>
            <Link href="/how-it-works/" className="mt-5 inline-flex items-center gap-1.5 font-semibold text-pearl hover:underline">
              Read how it works <ArrowRight className="h-4 w-4" aria-hidden />
            </Link>
          </div>
          <SiteYouTube id={INTRODUCTION_VIDEO_ID} poster="/intro-video-poster.jpg" label="A quantum-proof cryptocurrency you mine on your own computer" />
        </div>
        <dl className="mb-16 mt-14 grid gap-x-14 sm:grid-cols-2">
          {BENEFITS.map(({ title, body }) => (
            <div key={title} className="border-t border-line py-6">
              <dt className="text-lg font-semibold text-ink">{title}</dt>
              <dd className="mt-1.5 leading-relaxed text-muted">{body}</dd>
            </div>
          ))}
        </dl>
      </section>

      {/* The coin */}
      <section className="grid items-center gap-10 rounded-3xl border border-line bg-surface p-6 sm:p-10 md:grid-cols-[1fr_1.1fr]">
        <div>
          <p className="mb-3 text-xs font-semibold uppercase tracking-wider text-muted">The coin</p>
          <h2 className="text-2xl font-bold tracking-tight text-ink sm:text-3xl">100 million coins. Ever.</h2>
          <ul className="mt-5 space-y-3 text-sm leading-relaxed text-muted">
            <li>
              <span className="font-semibold text-ink">Zero at launch.</span> Nothing is set aside for anyone, the
              founders included.
            </li>
            <li>
              <span className="font-semibold text-ink">Half in the first four years.</span> Then half of what remains
              every four years after: about 1,977 coins in the very first hour.
            </li>
            <li>
              <span className="font-semibold text-ink">Earned by work.</span> Each hour’s new coins go to everyone who
              mined in that hour, in proportion to the work they did. Work only creates coins; it never decides payments.
            </li>
            <li>
              <span className="font-semibold text-ink">Nine decimal places.</span> Small payments stay easy however
              valuable a coin becomes.
            </li>
          </ul>
        </div>
        <SupplyCurve />
      </section>

      {/* The community */}
      <section className="mt-20 flex flex-col items-center gap-6 rounded-3xl border border-line bg-surface p-6 text-center sm:flex-row sm:p-8 sm:text-left">
        <span className="pearl-fill grid h-14 w-14 shrink-0 place-items-center rounded-2xl" aria-hidden>
          <DiscordIcon className="h-7 w-7" />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="text-xl font-bold tracking-tight text-ink sm:text-2xl">Join the Orien community</h2>
          <p className="mt-2 text-sm leading-relaxed text-muted">
            Ask questions, get help with mining, and hear about updates first.
          </p>
        </div>
        <a
          href={DISCORD}
          target="_blank"
          rel="noopener noreferrer"
          className="flex h-11 shrink-0 items-center gap-2 rounded-xl border border-line bg-bg px-5 text-sm font-semibold text-ink transition hover:border-pearl"
        >
          Join on Discord <ArrowRight className="h-4 w-4" aria-hidden />
        </a>
      </section>

      {/* Closing invitation */}
      <section className="pb-24 pt-28 text-center sm:pb-36 sm:pt-44">
        <h2 className="text-balance text-4xl font-bold leading-[1.02] tracking-[-0.03em] text-ink sm:text-7xl">
          Come and see for yourself.
        </h2>
        <WalletDownload bare />
      </section>

      <p className="pb-6 text-center text-xs text-muted">Screens show sample accounts, balances and prices.</p>
    </div>
  )
}
