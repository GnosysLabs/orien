'use client'

import Link from 'next/link'
import { CopyText } from '@/components/CopyText'
import { usePoll } from '../admin-client'

type Claim = {
  id: number
  name: string | null
  account: string
  x: string
  post: string
  wallet: string
  claimed: number
  sequence: number | null
  outcome: 'sent' | 'failed' | null
  suspended: boolean
}
type Earn = {
  wallet: string | null
  balance: number | null
  reward: number
  fee: number
  of: number
  claimed: number
  claims: Claim[]
}

const orn = (units: number) => (units / 1e9).toLocaleString('en', { maximumFractionDigits: 9 }) + ' ORN'
const when = (seconds: number) => new Date(seconds * 1000).toLocaleString('en', { dateStyle: 'medium', timeStyle: 'short' })

function state(claim: Claim): [string, string] {
  if (claim.sequence !== null) return [`Paid · payment #${claim.sequence}`, 'text-go']
  if (claim.outcome === 'sent') return ['Sent, waiting for the network to show it', 'text-warn']
  if (claim.outcome === 'failed') return ['Payment failed, trying again', 'text-stop']
  return ['Paying', 'text-muted']
}

/** The Earn 10 free ORN campaign: every claim, and the wallet paying them. */
export default function AdminEarn() {
  const { data, error } = usePoll<Earn>('/earn', 30_000)
  const needed = data ? (data.of - data.claimed) * (data.reward + data.fee) : 0

  return (
    <div className="mx-auto flex max-w-[1000px] flex-col gap-5 pb-16 pt-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight text-ink">Earn 10 free ORN</h1>
        <Link href="/admin/" className="text-sm font-semibold text-pearl hover:underline">Back to Admin</Link>
      </header>

      {error && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{error}</p>}
      {!data && !error && <p className="text-sm text-muted">Loading claims…</p>}

      {data && (
        <section className="grid gap-4 rounded-2xl border border-line bg-surface p-5">
          <div className="grid gap-3 sm:grid-cols-3">
            <div><p className="text-sm text-muted">Claimed</p><b>{`${data.claimed} of ${data.of}`}</b></div>
            <div><p className="text-sm text-muted">Wallet holds</p><b>{data.balance === null ? '…' : orn(data.balance)}</b></div>
            <div><p className="text-sm text-muted">Still needed for the rest</p><b>{orn(needed)}</b></div>
          </div>
          {data.wallet ? <CopyText text={data.wallet} label="Orien X Promo wallet" /> : <p className="text-sm text-stop">The paying wallet isn’t set up on the server.</p>}
          {data.balance !== null && data.balance < needed && (
            <p className="text-sm text-warn">The wallet holds less than the remaining rewards need. Claims past that wait until it is topped up.</p>
          )}
        </section>
      )}

      {data && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">Claims, newest first</h2>
          {data.claims.length === 0 && <p className="text-sm text-muted">No claims yet.</p>}
          {data.claims.map((claim) => {
            const [label, tone] = state(claim)
            return (
              <article key={claim.id} className="grid gap-3 rounded-2xl border border-line bg-surface p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-ink">
                      {claim.name ? <span data-no-i18n>{claim.name}</span> : 'Closed account'}{' '}
                      <span className="text-sm font-normal text-muted" data-no-i18n>@{claim.account}</span>
                    </p>
                    <p className="text-xs text-muted">{`Claim ${claim.id} · ${when(claim.claimed)} · X: @${claim.x}`}</p>
                  </div>
                  <span className={`text-sm font-semibold ${tone}`}>{label}</span>
                </div>
                {claim.suspended && <p className="text-sm text-stop">This member’s account is suspended.</p>}
                <a href={claim.post} target="_blank" rel="noreferrer" className="text-sm text-pearl underline underline-offset-4 break-all">{claim.post}</a>
                <CopyText text={claim.wallet} label="Paid to" />
              </article>
            )
          })}
        </section>
      )}
    </div>
  )
}
