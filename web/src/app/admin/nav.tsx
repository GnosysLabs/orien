'use client'

import Link from 'next/link'
import { usePathname } from 'next/navigation'
import { usePoll } from './admin-client'

/** The dashboard's pages, for the top bar. */
export const ADMIN_PAGES: { href: string; label: string }[] = [
  { href: '/admin/', label: 'Overview' },
  { href: '/admin/reports/', label: 'Reports' },
  { href: '/admin/people/', label: 'People' },
  { href: '/admin/market/', label: 'Market' },
  { href: '/admin/traffic/', label: 'Traffic' },
  { href: '/admin/server/', label: 'Server' },
  { href: '/admin/themes/', label: 'Theme Store' },
  { href: '/admin/referrals/', label: 'Referrals' },
]

/** The dashboard's navigation in the top bar, with how many reports wait. */
export function AdminNav() {
  const pathname = usePathname()
  const reports = usePoll<{ reports: unknown[] }>('/reports', 60_000)
  const app = usePoll<{ reports: { done: number | null }[] }>('/app-reports', 60_000)
  const waiting = (reports.data?.reports.length ?? 0) + (app.data?.reports.filter((r) => r.done === null).length ?? 0)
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
