'use client'

import { useMemo, useState } from 'react'
import { count, countryName, DailyChart, Frame, NoTrack, usePoll, type Overview, type TrafficDay } from '../parts'

// The dashboard's analytics: where visitors come from, what they do, and how
// many become miners. Counted on our own server without cookies (see
// crates/market/src/traffic.rs); nothing here comes from an outside script.

type Source = { visitors: number; pageviews: number; downloads: number; landings: Record<string, number> }
type Day = TrafficDay & { sources?: Record<string, Source> }
type WalletsNow = { total: number; versions: Record<string, number>; systems: Record<string, number> }
type Answer = { active_now: number; days: Day[]; new_miners: Record<string, number>; miners_since: string | null; wallets_now?: WalletsNow }

/** The ranges to pick from, in days. Each loads twice as many, for the comparison. */
const RANGES: { days: number; label: string }[] = [
  { days: 1, label: 'Today' },
  { days: 7, label: '7 days' },
  { days: 30, label: '30 days' },
  { days: 60, label: '60 days' },
]

// The day sources started being recorded with their downloads and landing pages.
const SOURCES_FROM = '2026-11-29'

const BAR = '#8b74ee'
const BAR_SOFT = '#8b74ee55'

/** A referring site's name as a source, for days before sources were recorded
 * (the server's classify() in traffic.rs does the same from 29 Nov). */
function sourceOf(host: string): string {
  const h = host.replace(/^www\./, '').toLowerCase()
  const is = (d: string) => h === d || h.endsWith(`.${d}`)
  if (!h || host === 'Direct') return 'Direct'
  if (is('x.com') || is('t.co') || is('twitter.com')) return 'X'
  if (h.startsWith('google.') || h.includes('.google.')) return 'Google'
  if (is('bing.com')) return 'Bing'
  if (is('duckduckgo.com')) return 'DuckDuckGo'
  if (is('a-ads.com')) return 'A-ADS'
  if (is('bitcointalk.org')) return 'Bitcointalk'
  if (is('discord.com') || is('discordapp.com') || is('discord.gg')) return 'Discord'
  if (is('reddit.com')) return 'Reddit'
  if (is('t.me') || is('telegram.org')) return 'Telegram'
  if (is('youtube.com') || is('youtu.be')) return 'YouTube'
  if (is('github.com')) return 'GitHub'
  if (is('orien.network')) return 'Orien (explorer and apps)'
  return h
}

const dayLabel = (date: string, long = false) =>
  new Date(`${date}T00:00:00Z`).toLocaleDateString(undefined, { month: 'short', day: 'numeric', timeZone: 'UTC', ...(long ? { weekday: 'short' } : {}) })

const percent = (part: number, whole: number) =>
  whole > 0 ? (part === 0 ? '0%' : `${((100 * part) / whole).toFixed(part * 100 < whole ? 1 : 0)}%`) : '–'

const flag = (code: string) =>
  /^[A-Z]{2}$/.test(code) ? String.fromCodePoint(...[...code].map((c) => 0x1f1e6 + c.charCodeAt(0) - 65)) : '🌐'

/** Adds each day's counts in `key` together, biggest first. */
function merged(days: Day[], key: 'paths' | 'countries' | 'devices' | 'files' | 'plays'): [string, number][] {
  const out: Record<string, number> = {}
  for (const d of days) for (const [k, n] of Object.entries(d[key] ?? {})) out[k] = (out[k] ?? 0) + n
  return Object.entries(out).sort((a, b) => b[1] - a[1])
}

type SourceRow = { name: string; visitors: number; pageviews: number; downloads: number | null; landings: Record<string, number> }

/** Each source's totals over `days`: recorded sources where there are any,
 * else the day's referring sites (visitors only). */
function sources(days: Day[]): SourceRow[] {
  const rows: Record<string, SourceRow> = {}
  const row = (name: string) => (rows[name] ??= { name, visitors: 0, pageviews: 0, downloads: 0, landings: {} })
  for (const d of days) {
    // A day counts by its recorded sources when they cover all its visitors;
    // else (before SOURCES_FROM, or the part of 29 Nov before they were
    // recorded) by its referring sites, which always do.
    const recorded = Object.values(d.sources ?? {}).reduce((n, s) => n + s.visitors, 0)
    if (recorded > 0 && recorded >= d.visitors) {
      for (const [name, s] of Object.entries(d.sources ?? {})) {
        const r = row(name)
        r.visitors += s.visitors
        r.pageviews += s.pageviews
        if (r.downloads !== null) r.downloads += s.downloads
        for (const [p, n] of Object.entries(s.landings)) r.landings[p] = (r.landings[p] ?? 0) + n
      }
    } else {
      for (const [host, n] of Object.entries(d.referrers)) {
        const r = row(sourceOf(host))
        r.visitors += n
        // Downloads by source weren't recorded before SOURCES_FROM.
        if (n > 0) r.downloads = null
      }
    }
  }
  return Object.values(rows)
    .filter((r) => r.visitors > 0)
    .sort((a, b) => b.visitors - a.visitors)
}

function Change({ now, before }: { now: number; before: number }) {
  if (before === 0 && now === 0) return <span className="text-xs text-muted">no change</span>
  if (before === 0) return <span className="text-xs font-semibold text-go">new</span>
  const change = (100 * (now - before)) / before
  const up = change >= 0
  return (
    <span className={`text-xs font-semibold ${Math.abs(change) < 1 ? 'text-muted' : up ? 'text-go' : 'text-stop'}`}>
      {up ? '▲' : '▼'} {Math.abs(change).toFixed(0)}%
    </span>
  )
}

function Kpi({ label, value, now, before, hint }: { label: string; value: string; now: number; before: number | null; hint: string }) {
  return (
    <div className="rounded-2xl border border-line bg-surface p-5">
      <p className="text-xs font-semibold uppercase tracking-[0.08em] text-muted">{label}</p>
      <p className="num mt-2 text-3xl font-bold tracking-tight text-ink">{value}</p>
      <p className="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted">
        {before !== null && <Change now={now} before={before} />} <span>{hint}</span>
      </p>
    </div>
  )
}

function Panel({ title, sub, children, right }: { title: string; sub?: string; children: React.ReactNode; right?: React.ReactNode }) {
  return (
    <section className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
      <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-base font-bold text-ink">{title}</h2>
          {sub && <p className="mt-1 text-xs leading-relaxed text-muted">{sub}</p>}
        </div>
        {right}
      </div>
      {children}
    </section>
  )
}

/** A list of names with counts and a share bar. */
function Bars({ rows, total, empty, label = (k: string) => k }: { rows: [string, number][]; total: number; empty: string; label?: (k: string) => React.ReactNode }) {
  if (rows.length === 0) return <p className="text-sm text-muted">{empty}</p>
  const top = Math.max(...rows.map(([, n]) => n))
  return (
    <ul className="space-y-3">
      {rows.map(([k, n]) => (
        <li key={k}>
          <div className="mb-1.5 flex items-baseline justify-between gap-3 text-sm">
            <span className="min-w-0 truncate text-ink">{label(k)}</span>
            <span className="num shrink-0 text-muted">
              {count(n)} <span className="text-xs">· {percent(n, total)}</span>
            </span>
          </div>
          <div className="h-1.5 rounded-full bg-raised">
            <div className="h-1.5 rounded-full" style={{ width: `${(n / top) * 100}%`, background: BAR }} />
          </div>
        </li>
      ))}
    </ul>
  )
}

/** Wallet versions, newest first, with "older" (copies before 1.9.42) last. */
function byVersion(counts: Record<string, number>): [string, number][] {
  const key = (v: string) => (v === 'older' ? [-1] : v.split('.').map(Number))
  return Object.entries(counts).sort(([a], [b]) => {
    const [x, y] = [key(a), key(b)]
    for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (y[i] ?? 0) - (x[i] ?? 0)
    return 0
  })
}

/** Visitors per day, clickable: a click picks that day for everything below. */
function DayChart({ days, newMiners, picked, onPick }: { days: Day[]; newMiners: Record<string, number>; picked: string | null; onPick: (date: string | null) => void }) {
  const [hover, setHover] = useState<number | null>(null)
  const top = Math.max(1, ...days.map((d) => d.visitors))
  const nice = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10000].find((n) => n >= top) ?? top
  return (
    <div>
      <div className="relative flex h-56 pl-10">
        {[0, 0.5, 1].map((f) => (
          <div key={f} className="pointer-events-none absolute left-10 right-0 border-t border-line/60" style={{ bottom: `${f * 100}%` }}>
            <span className="num absolute -left-10 -top-2 w-8 text-right text-[11px] text-muted">{count(Math.round(nice * f))}</span>
          </div>
        ))}
        <div className="relative flex flex-1 items-end gap-1">
          {days.map((d, i) => {
            const on = picked === d.date
            const dim = picked !== null && !on
            return (
              <button
                type="button"
                key={d.date}
                onClick={() => onPick(on ? null : d.date)}
                onMouseEnter={() => setHover(i)}
                onMouseLeave={() => setHover(null)}
                aria-label={`${dayLabel(d.date)}: ${d.visitors} visitors`}
                aria-pressed={on}
                className="relative flex h-full flex-1 cursor-pointer items-end justify-center rounded-md transition hover:bg-raised/40"
              >
                <div
                  className={`w-full max-w-9 rounded-t-[5px] transition ${on ? 'ring-2 ring-pearl ring-offset-2 ring-offset-surface' : ''}`}
                  style={{ height: `${(d.visitors / nice) * 100}%`, minHeight: d.visitors > 0 ? 3 : 0, background: dim ? BAR_SOFT : BAR }}
                />
                {hover === i && (
                  <div
                    className={`pointer-events-none absolute top-0 z-10 w-max rounded-xl border border-line bg-bg px-3 py-2 text-left text-xs shadow-2xl ${
                      i > (days.length * 2) / 3 ? 'right-0' : i < days.length / 3 ? 'left-0' : 'left-1/2 -translate-x-1/2'
                    }`}
                  >
                    <p className="mb-1 font-semibold text-ink">{dayLabel(d.date, true)}</p>
                    <p className="num text-muted">
                      {count(d.visitors)} visitors · {count(d.downloads)} downloads · {count(newMiners[d.date] ?? 0)} new miners
                    </p>
                  </div>
                )}
              </button>
            )
          })}
        </div>
      </div>
      <div className="num mt-2 flex justify-between pl-10 text-[11px] text-muted">
        <span>{dayLabel(days[0].date)}</span>
        <span>{dayLabel(days[days.length - 1].date)}</span>
      </div>
    </div>
  )
}

/** Where visitors came from, and what each source led to. */
function Sources({ rows, total }: { rows: SourceRow[]; total: number }) {
  const [open, setOpen] = useState<string | null>(null)
  if (rows.length === 0) return <p className="text-sm text-muted">No visits in this period.</p>
  const anyUnknown = rows.some((r) => r.downloads === null)
  return (
    <>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="text-left text-xs text-muted">
              <th className="pb-3 font-semibold">Source</th>
              <th className="pb-3 text-right font-semibold">Visitors</th>
              <th className="w-[22%] pb-3 pl-4 font-semibold">Share</th>
              <th className="pb-3 text-right font-semibold">Downloads</th>
              <th className="pb-3 text-right font-semibold">Download rate</th>
              <th className="pb-3 pl-6 font-semibold">Landed on</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const landings = Object.entries(r.landings).sort((a, b) => b[1] - a[1])
              const isOpen = open === r.name
              return [
                <tr
                  key={r.name}
                  onClick={() => setOpen(isOpen ? null : r.name)}
                  className={`cursor-pointer border-t border-line/60 transition hover:bg-raised/40 ${isOpen ? 'bg-raised/40' : ''}`}
                >
                  <td className="py-3 pr-3 font-semibold text-ink">
                    <span className={`mr-2 inline-block text-muted transition ${isOpen ? 'rotate-90' : ''}`} aria-hidden>
                      ›
                    </span>
                    {r.name}
                  </td>
                  <td className="num py-3 text-right text-ink">{count(r.visitors)}</td>
                  <td className="py-3 pl-4">
                    <div className="flex items-center gap-2">
                      <div className="h-1.5 flex-1 rounded-full bg-raised">
                        <div className="h-1.5 rounded-full" style={{ width: `${(r.visitors / (rows[0].visitors || 1)) * 100}%`, background: BAR }} />
                      </div>
                      <span className="num w-10 text-right text-xs text-muted">{percent(r.visitors, total)}</span>
                    </div>
                  </td>
                  <td className="num py-3 text-right text-ink">{r.downloads === null ? '–' : count(r.downloads)}</td>
                  <td className="num py-3 text-right text-muted">{r.downloads === null ? '–' : percent(r.downloads, r.visitors)}</td>
                  <td className="max-w-[220px] truncate py-3 pl-6 text-muted">{landings[0]?.[0] ?? '–'}</td>
                </tr>,
                isOpen && (
                  <tr key={`${r.name}-open`} className="bg-raised/20">
                    <td colSpan={6} className="px-6 pb-5 pt-2">
                      {landings.length === 0 ? (
                        <p className="text-xs text-muted">Landing pages are recorded from 29 November on.</p>
                      ) : (
                        <div className="max-w-xl">
                          <p className="mb-3 text-xs font-semibold text-muted">Pages {r.name} visitors landed on</p>
                          <Bars rows={landings.slice(0, 10)} total={r.visitors} empty="" />
                        </div>
                      )}
                    </td>
                  </tr>
                ),
              ]
            })}
          </tbody>
        </table>
      </div>
      {anyUnknown && (
        <p className="mt-4 text-xs leading-relaxed text-muted">
          – Downloads and landing pages by source are recorded from 29 November on; before that, only where visitors came from.
        </p>
      )}
    </>
  )
}

/** From a visit to a wallet that mines, for the period. */
function Funnel({ visitors, downloads, miners, since }: { visitors: number; downloads: number; miners: number; since: string | null }) {
  const steps = [
    { label: 'Visitors', value: visitors, note: 'people on the website' },
    { label: 'Wallet downloads', value: downloads, note: `${percent(downloads, visitors)} of visitors` },
    { label: 'New miners', value: miners, note: `${percent(miners, downloads)} of downloads` },
  ]
  const top = Math.max(1, visitors)
  return (
    <>
      <div className="grid gap-4 sm:grid-cols-3">
        {steps.map((s) => (
          <div key={s.label} className="rounded-xl border border-line bg-bg/40 p-4">
            <p className="text-xs font-semibold text-muted">{s.label}</p>
            <p className="num mt-1.5 text-2xl font-bold text-ink">{count(s.value)}</p>
            <div className="mt-3 h-1.5 rounded-full bg-raised">
              <div className="h-1.5 rounded-full" style={{ width: `${Math.min(100, (s.value / top) * 100)}%`, background: BAR }} />
            </div>
            <p className="mt-2 text-xs text-muted">{s.note}</p>
          </div>
        ))}
      </div>
      <p className="mt-4 text-xs leading-relaxed text-muted">
        New miners are wallets paid for mining for the first time
        {since ? ` (the explorer's records start ${dayLabel(since)})` : ''}. A download can&apos;t be matched to the wallet that
        later mines, so this compares the period&apos;s totals: the nearest honest measure of how many visitors become miners.
      </p>
    </>
  )
}

/** Traffic: the website's analytics, and sign-ups, messages and swaps by day. */
export default function AdminTraffic() {
  const overview = usePoll<Overview>('/overview', 30_000)
  const [range, setRange] = useState(30)
  const [picked, setPicked] = useState<string | null>(null)
  const traffic = usePoll<Answer>(`/traffic?days=${Math.min(120, range * 2)}`, 20_000)
  const data = traffic.data

  const view = useMemo(() => {
    if (!data) return null
    const all = data.days
    const current = all.slice(-range)
    const previous = all.slice(-range * 2, -range)
    const days = picked ? current.filter((d) => d.date === picked) : current
    const sum = (list: Day[], key: 'visitors' | 'pageviews' | 'downloads') => list.reduce((n, d) => n + d[key], 0)
    const miners = (list: Day[]) => list.reduce((n, d) => n + (data.new_miners[d.date] ?? 0), 0)
    return { current, previous, days, sum, miners }
  }, [data, range, picked])

  return (
    <Frame title="Traffic" overview={overview}>
      {(o) => {
        if (!data || !view) {
          return traffic.error ? <p className="text-sm text-muted">{traffic.error}</p> : <div className="h-96 animate-pulse rounded-2xl bg-surface" />
        }
        const { current, previous, days, sum, miners } = view
        const visitors = sum(days, 'visitors')
        const downloads = sum(days, 'downloads')
        const newMiners = miners(days)
        const compare = !picked && previous.length === current.length
        const before = (n: number) => (compare ? n : null)
        const period = picked ? dayLabel(picked, true) : range === 1 ? 'today' : `the last ${range} days`
        const vsHint = compare ? (range === 1 ? 'vs yesterday' : `vs the ${range} days before`) : picked ? 'that day' : ''
        const landing: Record<string, number> = {}
        for (const d of days) for (const s of Object.values(d.sources ?? {})) for (const [p, n] of Object.entries(s.landings)) landing[p] = (landing[p] ?? 0) + n
        const landings = Object.entries(landing).sort((a, b) => b[1] - a[1])
        const m = o.market
        const market = m.daily
        return (
          <>
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div role="tablist" aria-label="Period" className="flex rounded-xl border border-line bg-surface p-1">
                {RANGES.map((r) => (
                  <button
                    key={r.days}
                    type="button"
                    role="tab"
                    aria-selected={range === r.days}
                    onClick={() => {
                      setRange(r.days)
                      setPicked(null)
                    }}
                    className={`h-9 rounded-lg px-4 text-sm font-semibold transition ${range === r.days ? 'bg-raised text-ink' : 'text-muted hover:text-ink'}`}
                  >
                    {r.label}
                  </button>
                ))}
              </div>
              <div className="flex items-center gap-2.5 rounded-full border border-line bg-surface px-4 py-2 text-sm">
                <span className="relative flex h-2.5 w-2.5">
                  <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-go opacity-60" />
                  <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-go" />
                </span>
                <span className="num font-semibold text-ink">{count(data.active_now)}</span>
                <span className="text-muted">on the site now</span>
              </div>
            </div>

            <section className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <Kpi label="Visitors" value={count(visitors)} now={visitors} before={before(sum(previous, 'visitors'))} hint={vsHint} />
              <Kpi label="Page views" value={count(sum(days, 'pageviews'))} now={sum(days, 'pageviews')} before={before(sum(previous, 'pageviews'))} hint={vsHint} />
              <Kpi label="Wallet downloads" value={count(downloads)} now={downloads} before={before(sum(previous, 'downloads'))} hint={`${percent(downloads, visitors)} of visitors`} />
              <Kpi label="New miners" value={count(newMiners)} now={newMiners} before={before(miners(previous))} hint={vsHint} />
            </section>

            <Panel
              title="Visitors per day"
              sub={picked ? `Showing ${dayLabel(picked, true)}. Click it again, or Show all, to see the whole period.` : 'Click a day to see where its visitors came from and what they did.'}
              right={
                picked && (
                  <button type="button" onClick={() => setPicked(null)} className="h-9 rounded-lg border border-line px-3 text-sm font-semibold text-ink transition hover:bg-raised">
                    Show all
                  </button>
                )
              }
            >
              {current.length > 1 ? (
                <DayChart days={current} newMiners={data.new_miners} picked={picked} onPick={setPicked} />
              ) : (
                <p className="text-sm text-muted">Pick 7 days or more to see the days side by side.</p>
              )}
            </Panel>

            <Panel title="Where visitors came from" sub={`${count(visitors)} visitors, ${period}. Click a source to see the pages its visitors landed on.`}>
              <Sources rows={sources(days)} total={visitors} />
            </Panel>

            <Panel title="From visit to miner" sub={`Visitors, wallet downloads and new miners, ${period}.`}>
              <Funnel visitors={visitors} downloads={downloads} miners={newMiners} since={data.miners_since} />
            </Panel>

            {(() => {
              const live = data.wallets_now ?? { total: 0, versions: {}, systems: {} }
              const versions = byVersion(live.versions)
              const systems = Object.entries(live.systems).sort((a, b) => b[1] - a[1])
              const none = 'No wallets open in the last hour.'
              return (
                <Panel
                  title="Wallets open in the last hour"
                  sub="Wallet apps heard from in the last hour, each counted once; updates every 20 seconds. Wallets check in as they open and then once an hour. Copies before 1.9.42 check in only once an hour and don't say their version, so they show as older and may be undercounted. Phones aren't counted yet."
                  right={
                    <div className="flex items-center gap-2.5 rounded-full border border-line bg-raised px-4 py-2 text-sm">
                      <span className="relative flex h-2.5 w-2.5">
                        <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-go opacity-60" />
                        <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-go" />
                      </span>
                      <span className="num font-semibold text-ink">{count(live.total)}</span>
                      <span className="text-muted">in the last hour</span>
                    </div>
                  }
                >
                  <div className="grid gap-8 lg:grid-cols-2">
                    <div>
                      <h3 className="mb-4 text-sm font-semibold text-ink">By version</h3>
                      <Bars rows={versions} total={live.total} empty={none} label={(v) => (v === 'older' ? 'Older than 1.9.42' : v)} />
                    </div>
                    <div>
                      <h3 className="mb-4 text-sm font-semibold text-ink">By system</h3>
                      <Bars rows={systems} total={live.total} empty={none} />
                    </div>
                  </div>
                </Panel>
              )
            })()}

            <section className="grid gap-4 lg:grid-cols-2">
              <Panel title="Top pages" sub={`Page views, ${period}.`}>
                <Bars rows={merged(days, 'paths').slice(0, 10)} total={sum(days, 'pageviews')} empty="No page views in this period." />
              </Panel>
              <Panel title="Landing pages" sub={`Where visitors arrived, ${period}. Recorded from 29 November on.`}>
                <Bars rows={landings.slice(0, 10)} total={landings.reduce((n, [, c]) => n + c, 0)} empty="None recorded in this period yet." />
              </Panel>
              <Panel title="Countries" sub={`Visitors, ${period}.`}>
                <Bars rows={merged(days, 'countries').slice(0, 10)} total={visitors} empty="No visits in this period." label={(c) => `${flag(c)}  ${countryName(c)}`} />
              </Panel>
              <Panel title="Devices" sub={`Visitors, ${period}.`}>
                <Bars rows={merged(days, 'devices')} total={visitors} empty="No visits in this period." />
              </Panel>
              <Panel title="Downloads by file" sub={`Wallet and program downloads, ${period}.`}>
                <Bars rows={merged(days, 'files').slice(0, 10)} total={downloads} empty="No downloads in this period." />
              </Panel>
              <Panel title="Video plays" sub={`Times play was pressed, ${period}.`}>
                <Bars rows={merged(days, 'plays').slice(0, 10)} total={merged(days, 'plays').reduce((n, [, c]) => n + c, 0)} empty="No video plays in this period." />
              </Panel>
            </section>

            <h2 className="-mb-1 mt-2 text-base font-bold text-ink">Accounts, messages and swaps</h2>
            <section className="grid gap-4 lg:grid-cols-3">
              <DailyChart title="Sign-ups per day" data={market.map((d) => ({ date: d.date, value: d.signups }))} />
              <DailyChart title="Messages per day" data={market.map((d) => ({ date: d.date, value: d.messages }))} />
              <DailyChart title="Swaps done per day" data={market.map((d) => ({ date: d.date, value: d.swaps }))} />
            </section>

            <div className="flex flex-wrap items-center justify-between gap-4 text-xs leading-relaxed text-muted">
              <p className="max-w-3xl">
                Counted on our own server, without cookies: a visitor is recognised for one day only (UTC), so a period&apos;s visitors are
                its days&apos; visitors added up. Bots that don&apos;t run JavaScript aren&apos;t counted, and neither are dashboard or tailnet
                visits. Stop counting your own browser, once in each browser you use:
              </p>
              <NoTrack site="https://orien.network" />
            </div>
          </>
        )
      }}
    </Frame>
  )
}
