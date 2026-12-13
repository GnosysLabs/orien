'use client'

import Link from 'next/link'
import { CopyText } from '@/components/CopyText'
import { usePoll } from '../admin-client'

type Week = { week: number; starts: number; rays: number; paid: string; people: number; scale: number }
type Unpaid = { id: number; name: string; wallet: string; orn: string; created: number; outcome: 'sent' | 'failed' | null }
type Rays = {
  wallet: string | null
  balance: string | null
  week: number
  next_payout: number
  pending: number
  pending_orn: string
  earners: number
  budget: string
  top: { name: string; rays: number }[]
  weeks: Week[]
  unpaid: Unpaid[]
}

const when = (seconds: number) => new Date(seconds * 1000).toLocaleString('en', { dateStyle: 'medium', timeStyle: 'short' })
const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString('en', { dateStyle: 'medium', timeZone: 'UTC' })

/** Rays: this week so far, past weeks, payouts still on their way, and the wallet paying them. */
export default function AdminRays() {
  const { data, error } = usePoll<Rays>('/rays', 30_000)
  const short = data && data.balance !== null && Number(data.balance) < Math.min(Number(data.pending_orn), Number(data.budget))

  return (
    <div className="mx-auto flex max-w-[1000px] flex-col gap-5 pb-16 pt-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight text-ink">Rays</h1>
        <Link href="/admin/" className="text-sm font-semibold text-pearl hover:underline">Back to Admin</Link>
      </header>

      {error && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{error}</p>}
      {!data && !error && <p className="text-sm text-muted">Loading Rays…</p>}

      {data && (
        <section className="grid gap-4 rounded-2xl border border-line bg-surface p-5">
          <div className="grid gap-3 sm:grid-cols-4">
            <div><p className="text-sm text-muted">This week so far</p><b>{`${data.pending.toLocaleString('en')} Rays`}</b></div>
            <div><p className="text-sm text-muted">Worth</p><b>{`${data.pending_orn} ORN`}</b></div>
            <div><p className="text-sm text-muted">People earning</p><b>{data.earners}</b></div>
            <div><p className="text-sm text-muted">Next payout</p><b>{when(data.next_payout)}</b></div>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <div><p className="text-sm text-muted">Wallet holds</p><b>{data.balance === null ? '…' : `${data.balance} ORN`}</b></div>
            <div><p className="text-sm text-muted">Weekly budget</p><b>{`${data.budget} ORN`}</b></div>
          </div>
          {data.wallet ? <CopyText text={data.wallet} label="Orien Rays wallet" /> : <p className="text-sm text-stop">The Rays wallet isn’t set up on the server.</p>}
          {short && <p className="text-sm text-warn">The wallet holds less than this week will pay out. Payouts past that wait until it is topped up.</p>}
          {data.top.length > 0 && (
            <div>
              <p className="text-sm text-muted">Top this week</p>
              <p className="text-ink" data-no-i18n>{data.top.map((t) => `${t.name} (${t.rays})`).join(', ')}</p>
            </div>
          )}
        </section>
      )}

      {data && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">Past weeks</h2>
          {data.weeks.length === 0 && <p className="text-sm text-muted">No week has been settled yet.</p>}
          {data.weeks.map((w) => (
            <article key={w.week} className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-line bg-surface p-4 text-sm">
              <span className="font-semibold text-ink">{`Week of ${day(w.starts)}`}</span>
              <span className="text-muted">{`${w.rays.toLocaleString('en')} Rays · ${w.paid} ORN paid to ${w.people} people${w.scale < 1_000_000 ? ` · scaled to ${(w.scale / 10_000).toFixed(1)}%` : ''}`}</span>
            </article>
          ))}
        </section>
      )}

      {data && data.unpaid.length > 0 && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">Payouts on their way</h2>
          {data.unpaid.map((p) => (
            <article key={p.id} className="grid gap-2 rounded-2xl border border-line bg-surface p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="font-semibold text-ink"><span data-no-i18n>{p.name}</span>{` · ${p.orn} ORN`}</p>
                <span className={`text-sm font-semibold ${p.outcome === 'failed' ? 'text-stop' : 'text-warn'}`}>
                  {p.outcome === 'failed' ? 'Payment failed, trying again' : p.outcome === 'sent' ? 'Sent, waiting for the network to show it' : 'Paying'}
                </span>
              </div>
              <p className="text-xs text-muted">{when(p.created)}</p>
              <CopyText text={p.wallet} label="Paid to" />
            </article>
          ))}
        </section>
      )}
    </div>
  )
}
