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
  goals_total?: number
  founder: string | null
  created: number
}
type Health = { start: number; large: boolean; crews: number; participation: number; coverage: number | null; concentration: number | null; retention: number | null }
const percent = (n: number | null) => n === null ? '—' : n + '%'
type Crews = { health?: Health[]; crews: Crew[]; recruits: Record<string, number>; rays_this_week: number }

const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString('en', { dateStyle: 'medium', timeZone: 'UTC' })

/** Crews, their new members, and the crew Rays given this week. Crews pay Rays only, never ORN. */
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
            <div><p className="text-sm text-muted">Newcomers qualified</p><b>{counted}</b></div>
            <div><p className="text-sm text-muted">Still qualifying</p><b>{mining}</b></div>
            <div><p className="text-sm text-muted">Crew Rays this week</p><b>{data.rays_this_week.toLocaleString('en')}</b></div>
          </div>
          <p className="text-sm text-muted">{`${missed} invites expired, shared a connection or left the crew.`}</p>
        </section>
      )}

      {!!data?.health?.length && (
        <section className="grid min-w-0 gap-3 rounded-2xl border border-line bg-surface p-5">
          <h2 className="font-semibold text-ink">Network health by crew size</h2>
          <div className="overflow-x-auto">
            <table className="w-full whitespace-nowrap text-right text-sm tabular-nums">
              <thead className="text-muted"><tr>{['Week of', 'Members', 'Crews', 'Active', 'Quiet hours covered', 'Largest stake share', 'Back after 4 weeks'].map(h => <th className="p-2 first:text-left" key={h}>{h}</th>)}</tr></thead>
              <tbody>{data.health.map(h => (
                <tr key={h.start + String(h.large)} className="border-t border-line">
                  <td className="p-2 text-left">{day(h.start)}</td><td>{h.large ? '11–50' : '1–10'}</td><td>{h.crews}</td>
                  <td>{percent(h.participation)}</td><td>{percent(h.coverage)}</td><td>{percent(h.concentration)}</td><td>{percent(h.retention)}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
          <p className="text-sm text-muted">Quiet hours are the quarter of recorded hours with the fewest paid mining wallets. Largest share averages each staking crew’s top validator. Retention counts newcomers active in the same crew four weeks later. A dash means no data yet.</p>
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
                {`${c.members} of ${c.seats} seats · ${c.hours} h and ${c.mined} ORN this week · ${c.mining} mining now · ${c.goals_total ?? 0} goals completed · ${c.recruits} returning newcomers · started ${day(c.created)}`}
                {c.founder && <> by <span data-no-i18n>{c.founder}</span></>}
              </span>
            </article>
          ))}
        </section>
      )}
    </div>
  )
}
