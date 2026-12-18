'use client'

import Link from 'next/link'
import { usePathname } from 'next/navigation'
import { usePoll } from './admin-client'

/** The dashboard's pages, for the top bar. */
export const ADMIN_PAGES: { href: string; label: string }[] = [
  { href: '/admin/', label: 'Overview' },
  { href: '/admin/reports/', label: 'Reports' },
  { href: '/admin/people/', label: 'People' },
  { href: '/admin/traffic/', label: 'Traffic' },
  { href: '/admin/server/', label: 'Server' },
  { href: '/admin/articles/', label: 'Articles' },
  { href: '/admin/themes/', label: 'Theme Store' },
  { href: '/admin/apps/', label: 'Apps' },
  { href: '/admin/referrals/', label: 'Referrals' },
  { href: '/admin/rays/', label: 'Rays' },
  { href: '/admin/crews/', label: 'Crews' },
]

/** What the nav reads of the overview, to tell whether the server needs a look. */
type Health = {
  validators: { up: boolean }[] | null
  server: { disk: { total: number; free: number } | null; services: { state: string }[] }
  email: { daily?: number; monthly?: number; daily_limit: number; monthly_limit: number; at: number } | null
}

function serverTrouble(data: Health | null): boolean {
  if (!data) return false
  const down = data.validators?.some((v) => !v.up) ?? false
  const disk = data.server.disk
  const full = disk ? disk.free / disk.total < 0.1 : false
  const stopped = data.server.services.some((s) => s.state !== 'active' && s.state !== 'unknown')
  const email = data.email
  const midnight = Math.floor(Date.now() / 1000 / 86400) * 86400
  const today = email && email.at >= midnight ? (email.daily ?? 0) : 0
  const near = email ? today >= email.daily_limit * 0.8 || (email.monthly ?? 0) >= email.monthly_limit * 0.8 : false
  return down || full || stopped || near
}

/** How often the badges look again while the tab is in view. */
const LIVE = 10_000

/** The dashboard's navigation in the top bar: a red dot on each page that
 * needs attention, and how many reports wait. */
export function AdminNav() {
  const pathname = usePathname()
  const reports = usePoll<{ reports: unknown[] }>('/reports', LIVE)
  const app = usePoll<{ reports: { done: number | null }[] }>('/app-reports', LIVE)
  const waiting = (reports.data?.reports.length ?? 0) + (app.data?.reports.filter((r) => r.done === null).length ?? 0)
  // The server needs a look when a validator isn't answering, the disk is
  // nearly full, a service isn't running, or emails near the plan's limit.
  const overview = usePoll<Health>('/overview', 30_000)
  const server = serverTrouble(overview.data)
  // Which pages need attention: a red dot, or for Reports how many wait.
  // Apps: a submission waiting for a decision, or a report about an app.
  const apps = usePoll<{ submissions: { status: string }[] }>('/app-submissions', LIVE)
  const appReports = usePoll<{ reports: { done: number | null }[] }>('/apps', LIVE)
  const appsWaiting =
    (apps.data?.submissions.some((s) => s.status === 'waiting') ?? false) || (appReports.data?.reports.some((r) => r.done === null) ?? false)
  const dot: Record<string, boolean> = { '/admin/': waiting > 0 || server, '/admin/server/': server, '/admin/apps/': appsWaiting }
  const here = (href: string) => (href === '/admin/' ? pathname === '/admin' || pathname === '/admin/' : pathname.startsWith(href.replace(/\/$/, '')))
  return (
    <nav aria-label="Dashboard" className="ml-2 flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
      {ADMIN_PAGES.map((page) => {
        const on = here(page.href)
        return (
          <Link
            key={page.href}
            href={page.href}
            aria-current={on ? 'page' : undefined}
            className={`relative flex h-9 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-2.5 text-sm font-semibold transition ${
              on ? 'bg-raised text-ink' : 'text-muted hover:bg-raised/60 hover:text-ink'
            }`}
          >
            {page.label}
            {dot[page.href] && <span className="h-2 w-2 rounded-full bg-stop" aria-label="needs attention" />}
            {page.href === '/admin/reports/' && waiting > 0 && (
              <span className="num flex h-[18px] min-w-[18px] items-center justify-center rounded-full bg-stop px-1 text-[11px] font-bold leading-none text-white">
                {waiting}
              </span>
            )}
          </Link>
        )
      })}
      <a
        href="https://explorer.orien.network/"
        target="_blank"
        rel="noopener noreferrer"
        className="ml-auto flex h-9 shrink-0 items-center whitespace-nowrap rounded-lg px-2.5 text-sm font-semibold text-muted transition hover:bg-raised/60 hover:text-ink"
      >
        Explorer ↗
      </a>
    </nav>
  )
}
