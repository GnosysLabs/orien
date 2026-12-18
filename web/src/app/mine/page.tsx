import type { Metadata } from 'next'
import Link from 'next/link'
import { ArrowRight, Container, Download, ShieldCheck, Sunrise, Zap } from 'lucide-react'
import { CopyText } from '@/components/CopyText'
import { MineLive } from '@/components/MineLive'
import { WalletDownload } from '@/components/WalletDownload'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Mine ORN on any CPU, paid every hour',
  description:
    'Mine Orien (ORN) on any computer. Each hour’s new coins are shared among every miner by the work they did, so even a laptop is paid every hour, with no pool to join.',
  path: '/mine/',
})

const STEPS = [
  { title: 'Download Orien Wallet', body: 'For Mac, Windows, Linux, iPhone or Android, from the button above.' },
  { title: 'Make a wallet', body: 'It takes a few seconds. Write down the 24 words it shows you: they are your wallet.' },
  { title: 'Press Mine', body: 'Then Start mining. Your share of each hour’s coins arrives in your wallet at the hourly payout.' },
]

/** Where ads and posts about mining land: the promise, live proof, and the download. */
export default function MinePage() {
  return (
    <div className="mx-auto mb-8 max-w-[760px]">
      <header className="pb-10 pt-5 text-center sm:pt-7">
        <p className="mb-4 text-xs font-semibold uppercase tracking-[0.2em] text-muted">Mine ORN</p>
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-6xl">
          <span>Mine on any CPU,</span> <span className="pearl-text">paid every hour</span>
        </h1>
        <p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted">
          Each hour’s new ORN is shared among every miner by the work they did. No pool to join, no luck needed: even a
          laptop is paid every hour.
        </p>
        <a
          href="#download"
          className="pearl-fill pearl-sheen mt-8 inline-flex h-12 items-center gap-2 rounded-xl px-7 font-bold transition hover:brightness-105"
        >
          <Download className="h-4 w-4" strokeWidth={2.25} aria-hidden /> Start mining
        </a>
      </header>

      <MineLive />

      <div id="download" className="mt-10 scroll-mt-24">
        <WalletDownload />
      </div>

      <ol className="mt-10 divide-y divide-line rounded-2xl border border-line bg-surface">
        {STEPS.map(({ title, body }, index) => (
          <li key={title} className="flex gap-5 p-6 sm:px-8">
            <span className="pearl-fill flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-sm font-bold">
              {index + 1}
            </span>
            <div className="min-w-0 flex-1 pt-1">
              <h2 className="text-lg font-bold tracking-tight text-ink">{title}</h2>
              <p className="mt-1 leading-relaxed text-muted">{body}</p>
            </div>
          </li>
        ))}
      </ol>

      <section className="mt-10 rounded-2xl border border-line bg-surface">
        <div className="flex items-center gap-4 p-6 sm:px-8">
          <Container className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="text-lg font-bold text-ink">On a Linux server?</h2>
            <p className="text-sm text-muted">One command, on x86 or ARM.</p>
          </div>
        </div>
        <div className="space-y-4 border-t border-line p-6 sm:p-8">
          <CopyText label="Command" text="docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS" />
          <CopyText
            label="Mine and show in Orien Wallet's Your rigs (the code is under Mining, Your rigs, Add a rig)"
            text="docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS --pair YOUR_CODE"
          />
        </div>
      </section>

      <div className="mt-10 grid gap-4 sm:grid-cols-3">
        {[
          { icon: Sunrise, title: 'Zero premine', body: 'The network started with no coins. Every ORN was mined.' },
          { icon: ShieldCheck, title: 'Quantum-proof', body: 'Every payment is signed with hash-based keys. No elliptic curves.' },
          { icon: Zap, title: 'Final in a blink', body: 'Payments settle in a fraction of a second. No blocks to wait for.' },
        ].map(({ icon: Icon, title, body }) => (
          <div key={title} className="rounded-2xl border border-line bg-surface p-6 transition hover:border-pearl/60">
            <span className="pearl-fill flex h-10 w-10 items-center justify-center rounded-xl">
              <Icon className="h-5 w-5" strokeWidth={2} aria-hidden />
            </span>
            <h2 className="mt-4 font-bold text-ink">{title}</h2>
            <p className="mt-2 text-sm leading-relaxed text-muted">{body}</p>
          </div>
        ))}
      </div>

      <div className="mt-10 flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-line bg-surface p-6">
        <p className="font-semibold text-ink">Mining rigs, HiveOS or the command line?</p>
        <Link
          href="/advanced/"
          className="flex h-11 items-center gap-2 rounded-xl border border-line bg-bg px-5 text-sm font-semibold text-ink transition hover:border-pearl"
        >
          Advanced <ArrowRight className="h-4 w-4" aria-hidden />
        </Link>
      </div>
    </div>
  )
}
