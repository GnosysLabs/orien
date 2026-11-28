'use client'

import { useEffect, useState } from 'react'
import { type Overview, explore, orn } from '@/lib/explorer'
import { Fact, Facts } from '@/components/explorer/Parts'

/** "23 min" until the next payout, ticking. */
function useNext(overview: Overview | null) {
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now() / 1000), 1000)
    return () => clearInterval(timer)
  }, [])
  if (!overview) return '—'
  const left = overview.epoch_started + overview.epoch_seconds - now
  if (left <= 0) return 'Any moment'
  const minutes = Math.floor(left / 60)
  return minutes >= 1 ? `In ${minutes} min` : `In ${Math.ceil(left)} s`
}

/** The proof under the ad's promise: what the network pays, live. */
export function MineLive() {
  const [overview, setOverview] = useState<Overview | null>(null)
  useEffect(() => {
    let live = true
    const load = () => explore<Overview>('/overview').then((found) => live && setOverview(found)).catch(() => {})
    load()
    const timer = setInterval(load, 30_000)
    return () => {
      live = false
      clearInterval(timer)
    }
  }, [])
  const next = useNext(overview)
  return (
    <Facts className="grid-cols-1 sm:grid-cols-3">
      <Fact
        label="New ORN every hour"
        value={overview?.supply ? orn(overview.supply.per_hour, 0) : '—'}
        note="Shared among all miners"
      />
      <Fact
        label="Miners paid last hour"
        value={overview?.miners ? overview.miners.last_hour.toLocaleString('en') : '—'}
        note="Each by the shares they found"
      />
      <Fact label="Next payout" value={next} note="Straight to each miner's wallet" />
    </Facts>
  )
}
