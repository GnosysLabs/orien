import type { Metadata } from 'next'
import Link from 'next/link'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Earn ORN with Rays',
  description:
    'The Earn 10 free ORN campaign has ended. Earn ORN with Rays instead: points for what you do in the Orien Wallet Community, paid every Sunday.',
  path: '/xpromo/',
  image: { url: '/og-earn-coins.jpg', width: 1200, height: 630, alt: 'Earn ORN with Rays' },
})

/** The X campaign has ended; Rays took its place. */
export default function EarnPage() {
  return (
    <div className="mx-auto grid max-w-[760px] gap-5 pb-16 pt-10">
      <h1 className="text-3xl font-bold tracking-tight text-ink">The Earn 10 free ORN campaign has ended</h1>
      <p className="text-muted">Thank you to everyone who posted about Orien on X. Everyone who claimed has been paid.</p>
      <section className="grid gap-3 rounded-2xl border border-line bg-surface p-5">
        <h2 className="text-xl font-semibold text-ink">Earn ORN with Rays instead</h2>
        <p className="text-muted">
          Rays are points for what you do in the Community and the group chat in Orien Wallet. People reposting, replying to and
          reacting to your posts earn you Rays, and so do new followers. 10 Rays are 1 ORN, paid to your linked wallet every Sunday
          at 00:00 UTC once you have 50 or more.
        </p>
        <p className="text-muted">To earn or give Rays, link a wallet to your Orien Network account and mine at least 3 of the last 24 hours.</p>
        <Link href="/mine/" className="inline-flex h-11 w-fit items-center rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90">Get Orien Wallet</Link>
      </section>
    </div>
  )
}
