'use client'

import Link from 'next/link'
import { usePoll } from '../admin-client'

type Crew = {
  id: number
  name: string
  slug: string
  public: boolean
  level: number
  members: number
  seats: number
  hours: number
  mined: string
  mining: number
  recruits: number
  founder: string | null
  created: number
}
type Crews = { crews: Crew[]; recruits: Record<string, number>; rays_this_week: number }

const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString('en', { dateStyle: 'medium', timeZone: 'UTC' })

/** Mining crews: every crew, its new miners, and the crew Rays given this week. Crews pay Rays only, never ORN. */
export default function AdminCrews() {
  const { data, error } = usePoll<Crews>('/crews', 30_000)
  const counted = data?.recruits.counted ?? 0
  const mining = data?.recruits.mining ?? 0
  const missed = (data?.recruits.expired ?? 0) + (data?.recruits.shared ?? 0) + (data?.recruits.left ?? 0)

  return (
    <div className="mx-auto flex max-w-[1000px] flex-col gap-5 pb-16 pt-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight text-ink">Crews</h1>
        <Link href="/admin/" className="text-sm font-semibold text-pearl hover:underline">Back to Admin</Link>
      </header>

      {error && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{error}</p>}
      {!data && !error && <p className="text-sm text-muted">Loading crews…</p>}

      {data && (
        <section className="grid gap-4 rounded-2xl border border-line bg-surface p-5">
          <div className="grid gap-3 sm:grid-cols-4">
            <div><p className="text-sm text-muted">Crews</p><b>{data.crews.length}</b></div>
            <div><p className="text-sm text-muted">New miners counted</p><b>{counted}</b></div>
            <div><p className="text-sm text-muted">Still mining their 10 hours</p><b>{mining}</b></div>
            <div><p className="text-sm text-muted">Crew Rays this week</p><b>{data.rays_this_week.toLocaleString('en')}</b></div>
          </div>
          <p className="text-sm text-muted">{`${missed} invites didn’t count: not 10 fair hours in 7 days, a shared connection, or left the crew. Crews pay Rays only.`}</p>
        </section>
      )}

      {data && (
        <section className="grid gap-3">
          <h2 className="font-semibold text-ink">All crews</h2>
          {data.crews.length === 0 && <p className="text-sm text-muted">No one has started a crew yet.</p>}
          {data.crews.map((c) => (
            <article key={c.id} className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-line bg-surface p-4 text-sm">
              <span className="font-semibold text-ink">
                <span data-no-i18n>{c.name}</span>
                {` · Level ${c.level} · ${c.public ? 'public' : 'private'}`}
              </span>
              <span className="text-muted">
                {`${c.members} of ${c.seats} seats · ${c.hours} h and ${c.mined} ORN this week · ${c.mining} mining now · ${c.recruits} new miners · started ${day(c.created)}`}
                {c.founder && <> by <span data-no-i18n>{c.founder}</span></>}
              </span>
            </article>
          ))}
        </section>
      )}
    </div>
  )
}
