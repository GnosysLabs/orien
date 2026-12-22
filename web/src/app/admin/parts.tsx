'use client'

import Link from 'next/link'
import { useEffect, useState } from 'react'
import { ago, formatOrn, pictureUrl } from '@/lib/market'
import { Avatar } from '@/components/market/Avatar'
import { Action, call, count, usePoll } from './admin-client'
export { Action, call, count, usePoll }

// The founder's dashboard. It only opens through `tailscale serve` on the
// server, which says who is signed in to Tailscale; the public site refuses
// /admin. Its numbers come from the marketplace server's /api/admin.

// Bar colour for the daily charts: a pearl violet that reads on the dark cards.
export const BAR = '#8b74ee'

export type Validator = {
  endpoint: string
  up: boolean
  name: string
  seat: number | null
  epoch: number
  closing: boolean
  accounts: number
  certificates: number
  keys_used: number
  keys_total: number
}

export type Network = {
  error?: string
  validators: Validator[]
  epoch: number
  epoch_started: number
  epoch_seconds: number
  target: number | null
  first_target: number
  math?: string
}

export type AdminAccount = {
  id: number
  name: string
  email: string | null
  picture: string | null
  banner: string | null
  wallet: string | null
  created: number
  suspended: string | null
  listings: number
  swaps_done: number
}

export type AdminListing = {
  id: number
  title: string
  seller: number
  seller_name: string
  price: number
  unit: string
  created: number
  open: boolean
  removed: boolean
}

export type Day = { date: string; signups: number; listings: number; messages: number; swaps: number }

export type Overview = {
  login: string
  generated: number
  network: Network
  market: {
    accounts: number
    accounts_day: number
    accounts_week: number
    with_wallet: number
    suspended: number
    listings_open: number
    listings_week: number
    listings_removed: number
    conversations: number
    messages_day: number
    messages_week: number
    offers_open: number
    swaps_under_way: number
    swaps_done: number
    swaps_done_week: number
    reports_open: number
    daily: Day[]
    recent_accounts: AdminAccount[]
    recent_listings: AdminListing[]
  }
  server: { disk: { total: number; free: number } | null; services: { name: string; state: string }[] }
  /** Each validator asked over the network, wherever it runs. */
  validators: { seat: number; name: string; up: boolean; epoch: number }[] | null
  /** Emails Resend says we've used, as of the last email sent. */
  email?: Email | null
  cloudflare_email?: CloudflareEmail | null
}

type CloudflareEmail = {
  accepted: number
  rejected: number
  failed: number
  problem: string | null
}

export type Email = {
  daily: number | null
  monthly: number | null
  /** When Resend last said, in seconds; 0 when it hasn't yet. */
  at: number
  daily_limit: number
  monthly_limit: number
  refused: { why: string; at: number } | null
}

/** Today's and this month's emails against the plan's limits. Today's
 * count starts again at midnight UTC, so an older count means none yet. */
export function emailUse(email: Email) {
  const now = Date.now() / 1000
  const midnight = Math.floor(now / 86400) * 86400
  const today = email.at >= midnight ? (email.daily ?? 0) : 0
  const month = email.monthly ?? 0
  const near = today >= email.daily_limit * 0.8 || month >= email.monthly_limit * 0.8
  // Refused for the quota today (daily), or since the month's count last grew.
  const refused =
    email.refused &&
    ((email.refused.why.startsWith('daily') && email.refused.at >= midnight) || (email.refused.why.startsWith('monthly') && email.refused.at >= email.at))
      ? email.refused
      : null
  return { today, month, near, refused }
}

export type Report = {
  report: { id: number; reporter: number | null; reporter_name: string | null; kind: string; target: number; about: string; reason: string; created: number }
  owner: AdminAccount | null
  removed: boolean
}

export const short = (address: string) => `${address.slice(0, 6)}…${address.slice(-6)}`
export const bytes = (n: number) => (n >= 1e12 ? `${(n / 1e12).toFixed(1)} TB` : `${Math.round(n / 1e9)} GB`)

export type TrafficDay = {
  date: string
  pageviews: number
  visitors: number
  downloads: number
  paths: Record<string, number>
  referrers: Record<string, number>
  countries: Record<string, number>
  devices: Record<string, number>
  files: Record<string, number>
  /** Times play was pressed on a video on the site, by video. */
  plays?: Record<string, number>
  /** Visits through ad and campaign links (?from=NAME), by name. */
  campaigns?: Record<string, { visitors: number; pageviews: number; downloads: number }>
}

/** How each ad or campaign link (?from=NAME) is doing: who came, and how
 * many of them downloaded the wallet. */
export function Ads({ days }: { days: TrafficDay[] }) {
  const total = (list: TrafficDay[]) => {
    const out: Record<string, { visitors: number; pageviews: number; downloads: number }> = {}
    for (const d of list)
      for (const [name, c] of Object.entries(d.campaigns ?? {})) {
        const t = (out[name] ??= { visitors: 0, pageviews: 0, downloads: 0 })
        t.visitors += c.visitors
        t.pageviews += c.pageviews
        t.downloads += c.downloads
      }
    return out
  }
  const today = total(days.slice(-1))
  const week = total(days.slice(-7))
  const month = total(days)
  const all = (t: typeof month, key: 'visitors' | 'downloads') => Object.values(t).reduce((n, c) => n + c[key], 0)
  const names = Object.keys(month).sort((a, b) => month[b].visitors - month[a].visitors)
  const rate = (visitors: number, downloads: number) => (visitors ? `${Math.round((100 * downloads) / visitors)}%` : '—')
  return (
    <>
      <h2 className="-mb-2 text-sm font-bold text-muted">Ad performance</h2>
      <section className="grid grid-cols-2 gap-3 lg:grid-cols-3">
        <Tile
          label="People who came from ads today"
          value={count(all(today, 'visitors'))}
          sub={`${count(all(week, 'visitors'))} this week · ${count(all(month, 'visitors'))} in 30 days`}
        />
        <Tile
          label="Wallet downloads from ads today"
          value={count(all(today, 'downloads'))}
          sub={`${count(all(week, 'downloads'))} this week · ${count(all(month, 'downloads'))} in 30 days`}
        />
        <div className="col-span-2 lg:col-span-1">
          <Tile
            label="Downloaded the wallet, 30 days"
            value={rate(all(month, 'visitors'), all(month, 'downloads'))}
            sub="of the people who came from ads"
          />
        </div>
      </section>
      <Card title="Each ad, by its link (?from=)">
        <Table
          head={['Ad', 'People today', 'People, 7 days', 'People, 30 days', 'Downloads, 30 days', 'Downloaded']}
          rows={names.map((name) => [
            name,
            count(today[name]?.visitors ?? 0),
            count(week[name]?.visitors ?? 0),
            count(month[name].visitors),
            count(month[name].downloads),
            rate(month[name].visitors, month[name].downloads),
          ])}
          empty="Nobody has come through an ad link yet. Links look like orien.network/mine/?from=aads."
        />
      </Card>
    </>
  )
}

export const COUNTRIES = typeof Intl.DisplayNames === 'function' ? new Intl.DisplayNames(['en'], { type: 'region' }) : null
export const countryName = (code: string) => {
  if (code === '??') return 'Unknown'
  try {
    return COUNTRIES?.of(code) ?? code
  } catch {
    return code
  }
}

/** Who visits orien.network, from the site's own cookie-free counts. */
export function Traffic() {
  const { data, error } = usePoll<{ active_now: number; days: TrafficDay[] }>('/traffic', 30_000)
  if (!data) {
    return (
      <>
        <h2 className="-mb-2 text-sm font-bold text-muted">Traffic</h2>
        {error ? <p className="text-sm text-muted">{error}</p> : <div className="h-40 animate-pulse rounded-2xl bg-surface" />}
      </>
    )
  }
  const days = data.days
  const today = days[days.length - 1]
  const week = days.slice(-7)
  const fortnight = days.slice(-14)
  const sum = (list: TrafficDay[], key: 'visitors' | 'pageviews' | 'downloads') => list.reduce((n, d) => n + d[key], 0)
  const merge = (key: 'paths' | 'referrers' | 'countries' | 'devices' | 'files') => {
    const out: Record<string, number> = {}
    for (const d of week) for (const [k, n] of Object.entries(d[key])) out[k] = (out[k] ?? 0) + n
    return Object.entries(out).sort((a, b) => b[1] - a[1])
  }
  const plays = (list: TrafficDay[]) => list.reduce((n, d) => n + Object.values(d.plays ?? {}).reduce((a, b) => a + b, 0), 0)
  const site = 'https://orien.network'
  return (
    <>
      <h2 className="-mb-2 text-sm font-bold text-muted">Traffic</h2>
      <section className="grid grid-cols-2 gap-3 lg:grid-cols-5">
        <Tile label="Visitors today" value={count(today.visitors)} sub={`${count(sum(week, 'visitors'))} this week`} />
        <Tile label="Page views today" value={count(today.pageviews)} sub={`${count(sum(week, 'pageviews'))} this week`} />
        <Tile label="Active now" value={count(data.active_now)} sub="visitors in the last 5 minutes" />
        <Tile label="Wallet downloads today" value={count(today.downloads)} sub={`${count(sum(week, 'downloads'))} this week · ${count(sum(days, 'downloads'))} in 30 days`} />
        <div className="col-span-2 lg:col-span-1">
          <Tile label="Video plays today" value={count(plays([today]))} sub={`${count(plays(week))} this week · ${count(plays(days))} in 30 days`} />
        </div>
      </section>
      <Ads days={days} />
      <section className="grid gap-3 lg:grid-cols-3">
        <DailyChart title="Visitors per day" data={fortnight.map((d) => ({ date: d.date, value: d.visitors }))} />
        <DailyChart title="Page views per day" data={fortnight.map((d) => ({ date: d.date, value: d.pageviews }))} />
        <DailyChart title="Wallet downloads per day" data={fortnight.map((d) => ({ date: d.date, value: d.downloads }))} />
      </section>
      <section className="grid gap-3 lg:grid-cols-3">
        <Card title="Top pages, 7 days">
          <Table head={['Page', 'Views']} rows={merge('paths').slice(0, 12).map(([p, n]) => [p, count(n)])} empty="No visits yet." />
        </Card>
        <Card title="Where visitors came from, 7 days">
          <Table head={['Source', 'Visitors']} rows={merge('referrers').slice(0, 12).map(([r, n]) => [r, count(n)])} empty="No visits yet." />
          <div className="mt-3">
            <Table head={['Download', 'Clicks']} rows={merge('files').map(([f, n]) => [f, count(n)])} empty="" />
          </div>
        </Card>
        <Card title="Countries and devices, 7 days">
          <Table head={['Country', 'Visitors']} rows={merge('countries').slice(0, 8).map(([c, n]) => [countryName(c), count(n)])} empty="No visits yet." />
          <div className="mt-3">
            <Table head={['Device', 'Visitors']} rows={merge('devices').map(([k, n]) => [k, count(n)])} empty="" />
          </div>
        </Card>
      </section>
      <div className="-mt-1 flex flex-wrap items-center justify-between gap-3 text-xs text-muted">
        <p className="max-w-3xl">
          Counted without cookies: a visitor is recognised for one day only (UTC), so weekly visitors are daily visitors
          added up. Bots that don&apos;t run JavaScript aren&apos;t counted, and neither are dashboard or tailnet visits. Your
          own visits to orien.network look like anyone else&apos;s: stop counting each browser you use, once.
        </p>
        <NoTrack site={site} />
      </div>
    </>
  )
}

// The choice lives in orien.network's own storage, which this tailnet page
// can't read; so the dashboard remembers which way you last set it here.
export const NO_TRACK = 'orien_dashboard_no_track'

/** Turns counting this browser off or on, showing which way it is set. */
export function NoTrack({ site }: { site: string }) {
  const [off, setOff] = useState(false)
  useEffect(() => {
    try {
      const saved = localStorage.getItem(NO_TRACK) === '1'
      setTimeout(() => setOff(saved), 0)
    } catch {}
  }, [])
  const choose = (value: boolean) => {
    setOff(value)
    try {
      if (value) localStorage.setItem(NO_TRACK, '1')
      else localStorage.removeItem(NO_TRACK)
    } catch {}
  }
  return off ? (
    <div className="flex items-center gap-2">
      <span className="flex items-center gap-1.5 rounded-lg border border-go/40 bg-go/10 px-3 py-1.5 font-semibold text-go">
        <svg viewBox="0 0 16 16" className="h-3.5 w-3.5" fill="none" stroke="currentColor" strokeWidth="2.2" aria-hidden>
          <path d="M3 8.5l3.2 3L13 4.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        This browser isn&apos;t counted
      </span>
      <a href={`${site}/?notrack=0`} target="_blank" rel="noreferrer" onClick={() => choose(false)} className="rounded-lg border border-line bg-raised px-3 py-1.5 font-semibold text-ink hover:border-pearl">
        Count it again
      </a>
    </div>
  ) : (
    <a href={`${site}/?notrack=1`} target="_blank" rel="noreferrer" onClick={() => choose(true)} className="rounded-lg border border-line bg-raised px-3 py-1.5 font-semibold text-ink hover:border-pearl">
      Stop counting this browser
    </a>
  )
}

export function NetworkView({ network: n }: { network: Network }) {
  if (n.error) return <p className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">The validators did not answer: {n.error}</p>
  const up = n.validators.filter((v) => v.up).length
  const behind = n.validators.filter((v) => v.up && v.epoch < n.epoch).length
  const keysLeft = Math.min(...n.validators.filter((v) => v.up).map((v) => v.keys_total - v.keys_used))
  return (
    <>
      <section className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Tile
          label="Validators answering"
          value={`${up} of ${n.validators.length}`}
          sub={behind ? `${behind} behind the latest epoch` : 'all in the same epoch'}
          bad={up < n.validators.length || behind > 0}
        />
        <Tile
          label="Signing keys left"
          value={Number.isFinite(keysLeft) ? count(keysLeft) : '–'}
          sub="on the validator with the fewest: each checkpoint and vote uses some"
          bad={Number.isFinite(keysLeft) && keysLeft < 5000}
        />
      </section>
      <Card title="Each validator">
        <Table
          head={['Validator', 'State', 'Accounts', 'Payments', 'Keys left']}
          rows={n.validators.map((v) =>
            v.up
              ? [
                  <span key="n" className="font-semibold text-ink">
                    {v.name} <span className="num text-xs font-normal text-muted">{v.endpoint}</span>
                  </span>,
                  <span key="s" className={v.epoch < n.epoch ? 'text-stop' : 'text-go'}>
                    {v.closing ? 'closing' : v.epoch < n.epoch ? 'behind' : 'running'}
                  </span>,
                  count(v.accounts),
                  count(v.certificates),
                  <span key="k" className={v.keys_used / v.keys_total > 0.8 ? 'text-stop' : ''}>
                    {count(v.keys_total - v.keys_used)} of {count(v.keys_total)}
                  </span>,
                ]
              : [<span key="n" className="num text-muted">{v.endpoint}</span>, <span key="s" className="text-stop">not answering</span>, '', '', ''],
          )}
          empty="No validators."
        />
      </Card>
    </>
  )
}

export function Reports({ reports, onChange }: { reports: Report[] | null; onChange: () => void }) {
  if (reports === null) return null
  return (
    <section className={`rounded-2xl border p-4 ${reports.length ? 'border-stop/40 bg-stop/5' : 'border-line bg-surface'}`}>
      <h2 className="mb-3 text-sm font-bold text-ink">
        {reports.length ? `Reports to look at: ${reports.length}` : 'Reports'}
      </h2>
      {reports.length === 0 ? (
        <p className="text-sm text-muted">Nothing reported. When someone reports a listing, a profile, a message, a community post or an OrienTube video, it shows here.</p>
      ) : (
        <ul className="space-y-3">
          {reports.map(({ report: r, owner, removed }) => (
            <li key={r.id} className="space-y-2 rounded-xl border border-line bg-surface p-4">
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <p className="text-sm text-muted">
                  <span className="font-semibold text-ink">{r.kind === 'listing' ? 'Listing' : r.kind === 'account' ? 'Profile' : r.kind === 'post' ? 'Community post' : r.kind === 'room' ? 'Group chat message' : r.kind === 'theme' ? 'Theme' : r.kind === 'video' ? 'OrienTube video' : r.kind === 'video comment' ? 'OrienTube comment' : 'Message'}</span>{' '}
                  reported by {r.reporter_name ?? 'a deleted account'} · {ago(r.created)}
                </p>
                <span className="num text-xs text-muted">report {r.id}</span>
              </div>
              <p className="whitespace-pre-line text-ink">
                {r.kind === 'listing' ? (
                  <Link href={`/marketplace/listing/?id=${r.target}`} className="font-semibold hover:text-pearl">
                    {r.about}
                  </Link>
                ) : r.kind === 'account' ? (
                  <Link href={`/marketplace/profile/?id=${r.target}`} className="font-semibold hover:text-pearl">
                    {r.about}
                  </Link>
                ) : (
                  <span className="italic">“{r.about}”</span>
                )}
              </p>
              <p className="text-sm text-muted">
                <span className="font-semibold text-ink">Why:</span> {r.reason || 'no reason given'}
              </p>
              {owner && (
                <p className="text-sm text-muted">
                  {r.kind === 'message' || r.kind === 'room' ? 'Sent by' : r.kind === 'listing' || r.kind === 'post' || r.kind.startsWith('video') ? 'Posted by' : r.kind === 'theme' ? 'Made by' : 'Account'}{' '}
                  <Link href={`/marketplace/profile/?id=${owner.id}`} className="font-semibold text-ink hover:text-pearl">
                    {owner.name}
                  </Link>{' '}
                  · {owner.email ?? 'no email'} · joined {ago(owner.created)}
                  {owner.suspended && <span className="text-stop"> · suspended</span>}
                </p>
              )}
              {r.kind === 'account' && owner && (owner.picture || owner.banner) && (
                <div className="flex flex-wrap items-end gap-5 py-1.5">
                  {owner.picture && (
                    <div className="flex items-end gap-3">
                      {/* eslint-disable-next-line @next/next/no-img-element */}
                      <img src={pictureUrl(owner.picture)} alt="Their profile picture" className="h-20 w-20 rounded-full border border-line object-cover" />
                      <Action
                        label="Remove picture"
                        sure={`Remove ${owner.name}'s profile picture? They get the robot face, and can choose a new picture.`}
                        path={`/accounts/${owner.id}/picture/remove`}
                        onDone={onChange}
                      />
                    </div>
                  )}
                  {owner.banner && (
                    <div className="flex items-end gap-3">
                      {/* eslint-disable-next-line @next/next/no-img-element */}
                      <img src={pictureUrl(owner.banner)} alt="Their banner" className="h-20 w-60 rounded-xl border border-line object-cover" />
                      <Action
                        label="Remove banner"
                        sure={`Remove ${owner.name}'s banner? They can choose a new one.`}
                        path={`/accounts/${owner.id}/banner/remove`}
                        onDone={onChange}
                      />
                    </div>
                  )}
                </div>
              )}
              <div className="flex flex-wrap gap-2 pt-1">
                {r.kind === 'listing' && !removed && (
                  <Action label="Take the listing down" ask="Why is it being taken down? (shown to no one but you)" path={`/listings/${r.target}/remove`} onDone={onChange} danger />
                )}
                {r.kind === 'post' && !removed && (
                  <Action label="Take the post down" path={`/posts/${r.target}/remove`} onDone={onChange} danger />
                )}
                {r.kind === 'room' && !removed && (
                  <Action label="Take the message down" path={`/room/${r.target}/remove`} onDone={onChange} danger />
                )}
                {r.kind === 'theme' && !removed && (
                  <Action label="Take the theme down" path={`/themes/${r.target}/remove`} onDone={onChange} danger />
                )}
                {r.kind === 'video' && !removed && (
                  <>
                    <Action label="Allow the video" path={`/videos/${r.target}/keep`} onDone={onChange} />
                    <Action label="Take the video down" ask="Why? Its creator sees this. It can be allowed again later." path={`/videos/${r.target}/hide`} onDone={onChange} danger />
                    <Action label="Delete the video" sure="Delete this video for good? This can't be undone." path={`/videos/${r.target}/delete`} onDone={onChange} danger />
                  </>
                )}
                {r.kind === 'video comment' && !removed && (
                  <Action label="Delete the comment" path={`/video-comments/${r.target}/remove`} onDone={onChange} danger />
                )}
                {r.reporter === null && r.reporter_name === 'Orien anti-spam' && owner && (
                  <>
                    <Action label="Pause public posting for 24 hours" sure={`Pause ${owner.name} in group chat and Community for 24 hours? Private messages stay available.`} path={`/reports/${r.id}/pause`} onDone={onChange} danger />
                    <Action label="Clear posting pause and warning" sure={`Clear the warning and pause for ${owner.name} and close this report?`} path={`/reports/${r.id}/clear`} onDone={onChange} />
                  </>
                )}
                {owner && !owner.suspended && (
                  <Action
                    label={`Suspend ${owner.name}`}
                    ask={`Suspend ${owner.name}? They are signed out, cannot sign in, and their listings and offers come down. Why?`}
                    path={`/accounts/${owner.id}/suspend`}
                    onDone={onChange}
                    danger
                  />
                )}
                <Action label="Dealt with, nothing to do" path={`/reports/${r.id}/handled`} onDone={onChange} />
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

export type AppReport = {
  id: number
  account: number | null
  name: string | null
  where: string
  place: string
  what: string
  email: string
  app: { version: string; system: string; window: string; big: boolean } | null
  trail: { screen: string; at: number }[] | null
  errors: { text: string; at: number }[] | null
  screenshots: string[] | null
  created: number
  done: number | null
}

export const PLACES: Record<string, string> = {
  wallet: 'Wallet',
  send: 'Send',
  mining: 'Mining',
  exchange: 'Exchange',
  swaps: 'Exchange',
  community: 'Community',
  messages: 'Messages',
  explorer: 'Explorer',
  settings: 'Settings',
  other: 'Other',
}

export const utc = (at: number) => new Date(at * 1000).toISOString().slice(11, 16) + ' UTC'

/** One problem report, with Done (while open) and Delete. */
export function AppReportCard({ r, onChange }: { r: AppReport; onChange: () => void }) {
  return (
    <li className={`space-y-2 rounded-xl border border-line bg-surface p-4 ${r.done ? 'opacity-70' : ''}`}>
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <p className="text-sm text-muted">
          <span className="font-semibold text-ink">{r.where === 'other' && r.place ? `Other: ${r.place}` : PLACES[r.where] ?? r.where}</span>
          {' · '}
          {r.name ? (
            <Link href={`/marketplace/profile/?id=${r.account}`} className="font-semibold text-ink hover:text-pearl">
              {r.name}
            </Link>
          ) : (
            'someone signed out'
          )}
          {r.email && <> · {r.email}</>} · {ago(r.created)}
        </p>
        <span className="num text-xs text-muted">report {r.id}</span>
      </div>
      <p className="whitespace-pre-line break-words text-ink">{r.what}</p>
      {r.app && (
        <p className="text-xs text-muted">
          Orien Wallet {r.app.version} · {r.app.system}
          {r.app.window && <> · {r.app.window}</>}
          {r.app.big && ' (big window)'}
        </p>
      )}
      {r.trail && r.trail.length > 0 && (
        <p className="text-xs text-muted">
          <span className="font-semibold text-ink">Trail:</span> {r.trail.map((v) => v.screen).join(' → ')}
        </p>
      )}
      {r.errors && r.errors.length > 0 && (
        <ul className="space-y-1 text-xs text-muted">
          {r.errors.map((e, i) => (
            <li key={i}>
              <span className="font-semibold text-stop">Error at {utc(e.at)}:</span> {e.text}
            </li>
          ))}
        </ul>
      )}
      {r.screenshots && r.screenshots.length > 0 && (
        <div className="flex flex-wrap gap-2 pt-1">
          {r.screenshots.map((name, i) => (
            <a
              key={name}
              href={`/api/admin/app-reports/shots/${name}`}
              target="_blank"
              rel="noopener noreferrer"
              className="block overflow-hidden rounded-lg border border-line transition hover:border-pearl"
            >
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img src={`/api/admin/app-reports/shots/${name}`} alt={`Screenshot ${i + 1}`} className="h-28 w-auto" />
            </a>
          ))}
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2 pt-1">
        {r.done === null ? (
          <Action label="Done" path={`/app-reports/${r.id}/done`} onDone={onChange} />
        ) : (
          <p className="mr-1 text-xs text-muted">Done {ago(r.done)}</p>
        )}
        <Action
          label="Delete"
          sure="Delete this report for good, with its screenshots?"
          path={`/app-reports/${r.id}/delete`}
          onDone={onChange}
          danger
        />
      </div>
    </li>
  )
}

/** "Report a problem" from Orien Wallet: those waiting, then the last few done. */
export function AppReports() {
  const found = usePoll<{ reports: AppReport[] }>('/app-reports', 30_000)
  const reload = () => void found.reload()
  if (!found.data) return null
  const reports = found.data.reports
  const open = reports.filter((r) => r.done === null)
  const done = reports.filter((r) => r.done !== null)
  const waiting = open.length
  return (
    <section className={`rounded-2xl border p-4 ${waiting ? 'border-warn/40 bg-warn/5' : 'border-line bg-surface'}`}>
      <h2 className="mb-3 text-sm font-bold text-ink">
        {waiting ? `Problem reports from Orien Wallet: ${waiting}` : 'Problem reports from Orien Wallet'}
      </h2>
      {reports.length === 0 ? (
        <p className="text-sm text-muted">Nothing reported. When someone uses Report a problem in Orien Wallet, it shows here and in #app-reports on Discord.</p>
      ) : (
        <>
          {open.length === 0 ? (
            <p className="text-sm text-muted">Nothing waiting: every report is done.</p>
          ) : (
            <ul className="space-y-3">
              {open.map((r) => (
                <AppReportCard key={r.id} r={r} onChange={reload} />
              ))}
            </ul>
          )}
          {done.length > 0 && (
            <details className="group mt-4">
              <summary className="flex cursor-pointer list-none items-center gap-2 text-sm font-semibold text-muted transition hover:text-ink">
                <span className="inline-block transition group-open:rotate-90" aria-hidden>
                  ›
                </span>
                Done ({done.length})
              </summary>
              <ul className="mt-3 space-y-3">
                {done.map((r) => (
                  <AppReportCard key={r.id} r={r} onChange={reload} />
                ))}
              </ul>
            </details>
          )}
        </>
      )}
    </section>
  )
}

export type RoomBan = { account: number; name: string; banned_at: number; by: string | null; reason: string }
export type RoomAction = { id: number; action: string; by: string | null; account: number | null; name: string | null; message: number | null; body: string | null; reason: string; at: number }

/** The group chat in Orien Wallet: who is banned from sending, and what moderators did lately. */
export function GroupChat() {
  const room = usePoll<{ bans: RoomBan[]; log: RoomAction[] }>('/room', 30_000)
  const reload = () => void room.reload()
  if (!room.data) return null
  const { bans, log } = room.data
  const what = (a: RoomAction) =>
    a.action === 'remove' ? (
      <>
        took down {a.name ?? 'someone'}’s message{a.body ? <span className="italic"> “{a.body}”</span> : null}
      </>
    ) : a.action === 'ban' ? (
      <>
        banned {a.name ?? 'someone'}
        {a.reason ? <span className="italic"> (“{a.reason}”)</span> : null}
      </>
    ) : (
      <>lifted {a.name ?? 'someone'}’s ban</>
    )
  return (
    <section className="grid gap-3 lg:grid-cols-2">
      <Card title="Group chat bans">
        <Table
          head={['Person', 'Banned by', 'When', '']}
          rows={bans.map((b) => [
            <span key="n" className="text-ink">
              {b.name}
              {b.reason && <span className="ml-1.5 text-xs italic text-muted">“{b.reason}”</span>}
            </span>,
            b.by ?? 'the dashboard',
            ago(b.banned_at),
            <Action key="a" label="Lift" path={`/room/bans/${b.account}/lift`} onDone={reload} />,
          ])}
          empty="Nobody is banned from the group chat."
        />
      </Card>
      <Card title="Group chat moderation">
        {log.length ? (
          <ul className="space-y-2 text-sm text-muted">
            {log.map((a) => (
              <li key={a.id}>
                <span className="font-semibold text-ink">{a.by ?? 'The dashboard'}</span> {what(a)} · {ago(a.at)}
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted">Nothing done yet.</p>
        )}
      </Card>
    </section>
  )
}

export function AccountTable({ accounts, onChange, empty }: { accounts: AdminAccount[]; onChange: () => void; empty: string }) {
  return (
    <Table
      head={['Account', 'Wallet', 'Listings', 'Swaps', 'Joined', '']}
      rows={accounts.map((a) => [
        <Link key="n" href={`/marketplace/profile/?id=${a.id}`} className="inline-flex min-w-0 items-center gap-2 hover:text-pearl">
          <Avatar name={a.name} picture={a.picture} size={24} />
          <span className="min-w-0 truncate">
            <span className="font-semibold text-ink">{a.name}</span> <span className="text-xs text-muted">{a.email ?? ''}</span>
            {a.suspended && <span className="ml-1.5 text-xs text-stop">suspended</span>}
          </span>
        </Link>,
        a.wallet ? short(a.wallet) : '–',
        count(a.listings),
        count(a.swaps_done),
        ago(a.created),
        <div key="a" className="flex flex-wrap justify-end gap-2">
          {a.picture && (
            <Action
              label="Remove picture"
              sure={`Remove ${a.name}'s profile picture? They get the robot face, and can choose a new picture.`}
              path={`/accounts/${a.id}/picture/remove`}
              onDone={onChange}
            />
          )}
          {a.banner && (
            <Action
              label="Remove banner"
              sure={`Remove ${a.name}'s banner? They can choose a new one.`}
              path={`/accounts/${a.id}/banner/remove`}
              onDone={onChange}
            />
          )}
          {a.suspended ? (
            <Action label="Lift suspension" path={`/accounts/${a.id}/unsuspend`} onDone={onChange} />
          ) : (
            <Action
              label="Suspend"
              ask={`Suspend ${a.name}? They are signed out, cannot sign in, and their listings and offers come down. Why?`}
              path={`/accounts/${a.id}/suspend`}
              onDone={onChange}
              danger
            />
          )}
        </div>,
      ])}
      empty={empty}
    />
  )
}

export function FindAccount({ onChange }: { onChange: () => void }) {
  const [typed, setTyped] = useState('')
  const [found, setFound] = useState<AdminAccount[] | null>(null)
  const [error, setError] = useState('')
  const search = async (event?: React.FormEvent) => {
    event?.preventDefault()
    setError('')
    try {
      const answer = await call<{ accounts: AdminAccount[] }>(`/accounts?q=${encodeURIComponent(typed)}`)
      setFound(answer.accounts)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  return (
    <Card title="Find an account">
      <form onSubmit={search} className="mb-3 flex gap-2">
        <input
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
          placeholder="Name, email, wallet address or account number"
          className="h-10 flex-1 rounded-xl border border-line bg-bg px-3 text-sm text-ink outline-none focus:border-pearl/60"
        />
        <button type="submit" className="pearl-fill h-10 rounded-xl px-4 text-sm font-bold">
          Search
        </button>
      </form>
      {error && <p className="text-sm text-stop">{error}</p>}
      {found && (
        <AccountTable
          accounts={found}
          onChange={() => {
            onChange()
            void search()
          }}
          empty="No account matches."
        />
      )}
    </Card>
  )
}

/** A red line at the top of the page when emails are near or past the
 * plan's limit: sign-in codes stop when they run out. */
export function EmailWarning({ email }: { email: Email }) {
  const use = emailUse(email)
  if (!use.near && !use.refused) return null
  return (
    <p className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-2 text-sm text-ink">
      {use.refused
        ? `Resend stopped sending ${ago(use.refused.at)}: the ${use.refused.why.startsWith('daily') ? 'daily' : 'monthly'} email limit is used up. Sign-in codes can't be sent until it resets.`
        : `Emails are near Resend's limit: ${count(use.today)} of ${count(email.daily_limit)} today, ${count(use.month)} of ${count(email.monthly_limit)} this month.`}
    </p>
  )
}

export function CloudflareEmailCard({ email }: { email: CloudflareEmail }) {
  return (
    <Card title="Cloudflare Email Sending">
      <Row label="Accepted or queued">{count(email.accepted)}</Row>
      <Row label="Rejected or bounced">{count(email.rejected)}</Row>
      <Row label="Request failures">{count(email.failed)}</Row>
      {email.problem && <p className="mt-2 text-sm text-stop">{email.problem}</p>}
      <p className="mt-2 text-xs leading-relaxed text-muted">
        Market counts requests since its last restart. Check Cloudflare’s Activity log for final delivery.
      </p>
    </Card>
  )
}

export function EmailCard({ email }: { email: Email }) {
  const use = emailUse(email)
  const line = (used: number, limit: number) => (
    <span className={used >= limit * 0.8 ? 'text-stop' : 'text-ink'}>
      {count(used)} of {count(limit)} · {Math.round((used / limit) * 100)}%
    </span>
  )
  return (
    <Card title="Emails (Resend, free plan)">
      <Row label="Today (UTC)">{line(use.today, email.daily_limit)}</Row>
      <Row label="This month">{line(use.month, email.monthly_limit)}</Row>
      <Row label="Last count">{email.at ? ago(email.at) : 'no email sent yet'}</Row>
      <p className="mt-2 text-xs leading-relaxed text-muted">Resend gives the count with each email it sends, so it updates when an email goes out.</p>
    </Card>
  )
}

export function Tile({ label, value, sub, bad }: { label: string; value: string; sub: string; bad?: boolean }) {
  return (
    <div className={`rounded-2xl border bg-surface p-4 ${bad ? 'border-stop/50' : 'border-line'}`}>
      <p className="text-xs text-muted">{label}</p>
      <p className="num mt-1 text-2xl font-semibold text-ink">{value}</p>
      <p className="num mt-1 text-xs text-muted">{sub}</p>
    </div>
  )
}

export function Card({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="rounded-2xl border border-line bg-surface p-4">
      <h2 className="mb-3 text-sm font-bold text-ink">{title}</h2>
      {children}
    </section>
  )
}

export function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex justify-between gap-3 border-t border-line/50 py-1.5 text-sm first-of-type:border-t-0">
      <span className="text-muted">{label}</span>
      <span className="num text-right text-ink">{children}</span>
    </div>
  )
}

export function Table({ head, rows, empty }: { head: string[]; rows: React.ReactNode[][]; empty: string }) {
  if (!rows.length) return <p className="text-sm text-muted">{empty}</p>
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-sm">
        <thead>
          <tr>
            {head.map((h, i) => (
              <th key={i} className={`whitespace-nowrap pb-1.5 text-xs font-medium text-muted ${i ? 'pl-3 text-right' : 'text-left'}`}>
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i} className="border-t border-line/50">
              {r.map((cell, j) => (
                // The first column takes the room that is left and cuts off
                // long names with "…", so the numbers stay in view.
                <td key={j} className={`whitespace-nowrap py-1.5 text-muted ${j ? 'num pl-3 text-right' : 'w-full max-w-0 truncate'}`}>
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

// A 14-day column chart: thin columns with rounded tops on one baseline,
// hairline gridlines at 0 / half / max, and the value on hover.
export function DailyChart({ title, data }: { title: string; data: { date: string; value: number }[] }) {
  const [hover, setHover] = useState<number | null>(null)
  const top = niceMax(Math.max(...data.map((d) => d.value)))
  const day = (date: string) => new Date(`${date}T00:00:00Z`).toLocaleDateString(undefined, { month: 'short', day: 'numeric', timeZone: 'UTC' })
  const total = data.reduce((s, d) => s + d.value, 0)
  return (
    <section className="rounded-2xl border border-line bg-surface p-4">
      <div className="mb-2 flex items-baseline justify-between">
        <h2 className="text-sm font-bold text-ink">{title}</h2>
        <span className="num text-xs text-muted">14 days: {count(total)}</span>
      </div>
      <div className="relative flex h-36 pl-8">
        {[0, 0.5, 1].map((f) => (
          <div key={f} className="pointer-events-none absolute left-8 right-0 border-t border-line/60" style={{ bottom: `${f * 100}%` }}>
            <span className="num absolute -left-8 -top-2 w-7 text-right text-[10px] text-muted">{count(top * f)}</span>
          </div>
        ))}
        <div className="relative flex flex-1 items-end gap-[2px]">
          {data.map((d, i) => (
            <div key={d.date} className="relative flex h-full flex-1 items-end justify-center" onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)}>
              <div
                className="w-full max-w-6 rounded-t-[4px] transition-opacity"
                style={{ height: `${(d.value / top) * 100}%`, minHeight: d.value > 0 ? 2 : 0, background: BAR, opacity: hover === null || hover === i ? 1 : 0.45 }}
              />
              {hover === i && (
                <div
                  className={`pointer-events-none absolute top-0 z-10 whitespace-nowrap rounded-lg border border-line bg-bg px-2 py-1 text-xs shadow-xl ${
                    i > (data.length * 2) / 3 ? 'right-0' : i < data.length / 3 ? 'left-0' : 'left-1/2 -translate-x-1/2'
                  }`}
                >
                  <span className="text-muted">{day(d.date)}</span> <span className="num font-semibold text-ink">{count(d.value)}</span>
                </div>
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="num mt-1 flex justify-between pl-8 text-[10px] text-muted">
        <span>{day(data[0].date)}</span>
        <span>{day(data[data.length - 1].date)}</span>
      </div>
    </section>
  )
}

// A clean axis maximum: 1, 2 or 5 times a power of ten at or above the data.
export function niceMax(v: number) {
  if (v <= 0) return 1
  const p = 10 ** Math.floor(Math.log10(v))
  return [1, 2, 5, 10].map((m) => m * p).find((m) => m >= v)!
}

/** A dashboard page: its title, who is signed in and when it was updated,
 * and its contents once the overview has come. */
export function Frame({
  title,
  overview,
  children,
}: {
  title: string
  overview: { data: Overview | null; error: string }
  children: (data: Overview) => React.ReactNode
}) {
  const data = overview.data
  return (
    <div className="mx-auto flex max-w-[1200px] flex-col gap-5 pb-16 pt-8">
      <header>
        <h1 className="text-2xl font-bold tracking-tight text-ink">{title}</h1>
        {data && (
          <p className="mt-1 text-xs text-muted">
            Signed in through Tailscale as {data.login} · updated {ago(data.generated)} · refreshes every 30s
          </p>
        )}
      </header>
      {overview.error && <p className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-2 text-sm text-ink">{overview.error}</p>}
      {data ? children(data) : !overview.error && <div className="h-96 animate-pulse rounded-2xl bg-surface" />}
    </div>
  )
}
