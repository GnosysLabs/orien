'use client'

import Link from 'next/link'
import { count, EmailWarning, Frame, Tile, usePoll, type Overview, type Report } from './parts'

// The founder's dashboard. It only opens through `tailscale serve` on the
// server, which says who is signed in to Tailscale; the public site refuses
// /admin. Its numbers come from the marketplace server's /api/admin. Each
// part has its own page, linked in the top bar (AdminNav in parts.tsx).

/** Overview: what needs attention, and the figures at a glance. */
export default function AdminOverview() {
  const overview = usePoll<Overview>('/overview', 30_000)
  const reports = usePoll<{ reports: Report[] }>('/reports', 30_000)
  const app = usePoll<{ reports: { done: number | null }[] }>('/app-reports', 30_000)
  return (
    <Frame title="Overview" overview={overview}>
      {(data) => {
        const m = data.market
        const waiting = reports.data?.reports.length ?? 0
        const problems = app.data?.reports.filter((r) => r.done === null).length ?? 0
        const up = data.validators?.filter((v) => v.up).length ?? 0
        const all = data.validators?.length ?? 0
        const disk = data.server.disk
        const free = disk ? disk.free / disk.total : null
        return (
          <>
            {data.cloudflare_email?.problem && (
              <p className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-2 text-sm text-ink">
                {data.cloudflare_email.problem}. Sign-in codes may be affected.
              </p>
            )}
            {data.email && <EmailWarning email={data.email} />}
            <h2 className="-mb-2 text-sm font-bold text-muted">Needs attention</h2>
            <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
              <Link href="/admin/reports/" className="rounded-2xl transition hover:brightness-110">
                <Tile label="Reports" value={count(waiting)} sub={waiting ? 'waiting for you' : 'nothing reported'} bad={waiting > 0} />
              </Link>
              <Link href="/admin/reports/" className="rounded-2xl transition hover:brightness-110">
                <Tile label="Problem reports" value={count(problems)} sub={problems ? 'from Orien Wallet, not done' : 'none waiting'} bad={problems > 0} />
              </Link>
              <Link href="/admin/server/" className="rounded-2xl transition hover:brightness-110">
                <Tile label="Validators" value={all ? `${up} of ${all}` : '–'} sub={all && up === all ? 'all running' : 'some not answering'} bad={all > 0 && up < all} />
              </Link>
              <Link href="/admin/server/" className="rounded-2xl transition hover:brightness-110">
                <Tile
                  label="Disk free"
                  value={free === null ? '–' : `${Math.round(free * 100)}%`}
                  sub={disk ? `${Math.round(disk.free / 1e9)} GB of ${Math.round(disk.total / 1e9)} GB` : 'could not read'}
                  bad={free !== null && free < 0.1}
                />
              </Link>
            </section>
            <h2 className="-mb-2 text-sm font-bold text-muted">Accounts, messages and swaps</h2>
            <section className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <Tile label="Accounts" value={count(m.accounts)} sub={`${m.accounts_day} today · ${m.accounts_week} this week · ${m.with_wallet} with a wallet`} />
              <Tile label="Messages today" value={count(m.messages_day)} sub={`${count(m.messages_week)} this week · ${count(m.conversations)} conversations`} />
              <Tile
                label="Swaps done"
                value={count(m.swaps_done)}
                sub={`${m.swaps_done_week} this week · ${m.swaps_under_way} under way · ${m.offers_open} offers open`}
              />
            </section>
          </>
        )
      }}
    </Frame>
  )
}
