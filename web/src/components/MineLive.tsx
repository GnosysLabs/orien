'use client'

import { useEffect, useState } from 'react'
import { type Overview, explore } from '@/lib/explorer'

/** The proof under the ad's promise, live: this hour's coins counting up
 * second by second, the bar to the payout that shares them out, and how
 * many miners the last one paid. */
export function MineLive() {
  const [overview, setOverview] = useState<Overview | null>(null)
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => {
    let live = true
    const load = () => explore<Overview>('/overview').then((found) => live && setOverview(found)).catch(() => {})
    load()
    const fetching = setInterval(load, 30_000)
    const ticking = setInterval(() => setNow(Date.now() / 1000), 1000)
    return () => {
      live = false
      clearInterval(fetching)
      clearInterval(ticking)
    }
  }, [])

  const length = overview?.epoch_seconds ?? 3600
  const started = overview?.epoch_started ?? now
  const gone = Math.min(length, Math.max(0, now - started))
  const left = length - gone
  // ORN units (nine decimals) a whole hour releases, shown as ORN.
  const perHour = overview?.supply ? Number(overview.supply.per_hour) / 1e9 : null
  const soFar = perHour === null ? null : (perHour * gone) / length
  const minutes = Math.floor(left / 60)
  const next = !overview ? '—' : left <= 0 ? 'Any moment' : minutes >= 1 ? `In ${minutes} min` : `In ${Math.ceil(left)} s`

  return (
    <section className="overflow-hidden rounded-2xl border border-line bg-surface">
      <div className="grid gap-px bg-line sm:grid-cols-[1.4fr_1fr]">
        <div className="bg-surface p-6 sm:p-8">
          <p className="text-xs font-semibold uppercase tracking-[0.18em] text-muted">Mined so far this hour</p>
          <p className="mt-3 font-mono text-4xl font-bold tabular-nums tracking-tight sm:text-5xl">
            <span className="pearl-text">
              {soFar === null ? '—' : soFar.toLocaleString('en', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
            </span>{' '}
            <span className="text-lg font-semibold text-muted">ORN</span>
          </p>
          <p className="mt-2 text-sm text-muted">
            {`Of ${perHour === null ? '—' : Math.round(perHour).toLocaleString('en')} ORN this hour, shared among all miners`}
          </p>
        </div>
        <div className="flex flex-col justify-center bg-surface p-6 sm:p-8">
          <p className="text-xs font-semibold uppercase tracking-[0.18em] text-muted">Miners paid last hour</p>
          <p className="mt-3 text-4xl font-bold tabular-nums tracking-tight text-ink sm:text-5xl">
            {overview?.miners ? overview.miners.last_hour.toLocaleString('en') : '—'}
          </p>
          <p className="mt-2 text-sm text-muted">Each by the shares they found</p>
        </div>
      </div>
      <div className="border-t border-line px-6 py-5 sm:px-8">
        <div className="flex items-baseline justify-between gap-4 text-sm">
          <span className="font-semibold text-ink">Next payout</span>
          <span className="tabular-nums text-muted">{next}</span>
        </div>
        <div className="mt-3 h-2 overflow-hidden rounded-full bg-raised">
          <div className="pearl-fill h-full rounded-full transition-[width] duration-1000 ease-linear" style={{ width: `${(gone / length) * 100}%` }} />
        </div>
      </div>
    </section>
  )
}
