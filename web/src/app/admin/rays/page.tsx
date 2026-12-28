'use client'

import Link from 'next/link'
import { CopyText } from '@/components/CopyText'
import { usePoll } from '../admin-client'
import { TradesGoal } from './trades-goal'

type Week = { week: number; starts: number; rays: number; paid: string; people: number; scale: number }
type Unpaid = { id: number; name: string; wallet: string; orn: string; created: number; outcome: 'sent' | 'failed' | null }
type Paid = { count: number; people: number; rays: number }
type InApps = { week: Paid; all: Paid; top: { app: string; name: string; count: number; rays: number; week: number }[] }
type Rays = {
  wallet: string | null
  balance: string | null
  week: number
  week_ends: number
  earned?: number
  pending: number
  earners: number
  top: { name: string; rays: number }[]
  weeks: Week[]
  unpaid: Unpaid[]
  /** Rays paid in mini apps, to their developers. */
  apps?: InApps
}

const when = (seconds: number) => new Date(seconds * 1000).toLocaleString('en', { dateStyle: 'medium', timeStyle: 'short' })
const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString('en', { dateStyle: 'medium', timeZone: 'UTC' })

/** Rays: the Exchange's daily goal, this week so far, past weeks, old cash outs still on their way, Rays paid in apps, and the Rays wallet. */
export default function AdminRays() {
  const { data, error } = usePoll<Rays>('/rays', 30_000)

  return (
    <div className="mx-auto flex max-w-[1000px] flex-col gap-5 pb-16 pt-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight text-ink">Rays</h1>
        <Link href="/admin/" className="text-sm font-semibold text-pearl hover:underline">Back to Admin</Link>
      </header>

      <TradesGoal />

      {error && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{error}</p>}
      {!data && !error && <p className="text-sm text-muted">Loading Rays…</p>}

      {data && (
        <section className="grid grid-cols-1 gap-4 rounded-2xl border border-line bg-surface p-5">
          <h2 className="font-semibold text-ink">Rays this week</h2>
          <div className="grid gap-3 sm:grid-cols-4">
            <div><p className="text-sm text-muted">This week so far</p><b>{`${(data.earned ?? data.pending).toLocaleString('en')} Rays`}</b></div>
            <div><p className="text-sm text-muted">People earning</p><b>{data.earners}</b></div>
            <div><p className="text-sm text-muted">Week ends</p><b>{when(data.week_ends)}</b></div>
            <div><p className="text-sm text-muted">Wallet holds</p><b>{data.balance === null ? '…' : `${data.balance} ORN`}</b></div>
          </div>
          <p className="text-sm text-muted">Rays are spent in Orien and in apps. They no longer cash out to ORN.</p>
          {data.wallet ? <CopyText text={data.wallet} label="Orien Rays wallet" /> : <p className="text-sm text-stop">The Rays wallet isn’t set up on the server.</p>}
          {data.top.length > 0 && (
            <div>
              <p className="text-sm text-muted">Top this week</p>
              <p className="text-ink" data-no-i18n>{data.top.map((t) => `${t.name} (${t.rays})`).join(', ')}</p>
            </div>
          )}
        </section>
      )}

      {data?.apps && (
        <section className="grid gap-4 rounded-2xl border border-line bg-surface p-5">
          <h2 className="font-semibold text-ink">Paid in apps</h2>
          <div className="grid gap-3 sm:grid-cols-2">
            {([['This week', data.apps.week], ['All time', data.apps.all]] as const).map(([label, paid]) => (
              <div key={label}>
                <p className="text-sm text-muted">{label}</p>
                <b>{`${paid.rays.toLocaleString('en')} Rays`}</b>
                <p className="text-sm text-muted">{`${paid.count.toLocaleString('en')} payments · ${paid.people.toLocaleString('en')} people`}</p>
              </div>
            ))}
          </div>
          {data.apps.top.map((a) => (
            <div key={a.app} className="flex flex-wrap items-center justify-between gap-2 text-sm">
              <span className="font-semibold text-ink" data-no-i18n>{a.name}</span>
              <span className="text-muted">{`${a.rays.toLocaleString('en')} Rays · ${a.week.toLocaleString('en')} this week · ${a.count.toLocaleString('en')} payments`}</span>
            </div>
          ))}
        </section>
      )}

      {data && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">Past weeks</h2>
          {data.weeks.length === 0 && <p className="text-sm text-muted">No week has been settled yet.</p>}
          {data.weeks.map((w) => (
            <article key={w.week} className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-line bg-surface p-4 text-sm">
              <span className="font-semibold text-ink">{`Week of ${day(w.starts)}`}</span>
              <span className="text-muted">{`${w.rays.toLocaleString('en')} Rays · ${w.people} people${Number(w.paid) > 0 ? ` · ${w.paid} ORN paid` : ''}${w.scale < 1_000_000 ? ` · scaled to ${(w.scale / 10_000).toFixed(1)}%` : ''}`}</span>
            </article>
          ))}
        </section>
      )}

      {data && data.unpaid.length > 0 && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">Old cash outs on their way</h2>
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
