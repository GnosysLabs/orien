'use client'

import { useEffect, useRef, useState } from 'react'
import { ArrowUpRight, ChevronDown, Menu, X } from 'lucide-react'
import Link from 'next/link'
import { usePathname } from 'next/navigation'
import { usePoll } from './admin-client'

type Page = { href: string; label: string }
const home = { href: '/admin/', label: 'Overview' }
const groups: { label: string; pages: Page[] }[] = [
  { label: 'Community', pages: [
    { href: '/admin/reports/', label: 'Reports' },
    { href: '/admin/people/', label: 'People' },
    { href: '/admin/crews/', label: 'Crews' },
  ] },
  { label: 'Publishing', pages: [
    { href: '/admin/articles/', label: 'Articles' },
    { href: '/admin/collectables/', label: 'Collectables' },
    { href: '/admin/themes/', label: 'Theme Store' },
    { href: '/admin/apps/', label: 'Apps' },
  ] },
  { label: 'Rewards', pages: [
    { href: '/admin/rays/', label: 'Rays' },
    { href: '/admin/referrals/', label: 'Referrals' },
  ] },
  { label: 'Operations', pages: [
    { href: '/admin/traffic/', label: 'Traffic' },
    { href: '/admin/server/', label: 'Server' },
  ] },
]
const base = 'flex items-center gap-2 whitespace-nowrap rounded-lg text-sm font-semibold transition focus-visible:outline-2 focus-visible:outline-pearl'
const normal = 'text-muted hover:bg-raised/60 hover:text-ink'
const active = 'bg-raised text-ink'
const popover = 'absolute top-full z-40 mt-2 rounded-xl border border-line bg-surface p-1.5 shadow-2xl shadow-black/50'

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
  const [open, setOpen] = useState<string | null>(null)
  const nav = useRef<HTMLElement>(null)
  const close = () => setOpen(null)
  const toggle = (label: string) => setOpen(current => current === label ? null : label)

  useEffect(() => { setOpen(null) }, [pathname])
  useEffect(() => {
    if (!open) return
    const outside = (e: Event) => {
      if (!nav.current?.contains(e.target as Node)) setOpen(null)
    }
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      nav.current?.querySelector<HTMLButtonElement>('button[aria-expanded=true]')?.focus()
      setOpen(null)
    }
    const width = window.matchMedia('(min-width: 64rem)')
    const reset = () => setOpen(null)
    width.addEventListener('change', reset)
    document.addEventListener('pointerdown', outside)
    document.addEventListener('focusin', outside)
    document.addEventListener('keydown', escape)
    return () => {
      width.removeEventListener('change', reset)
      document.removeEventListener('pointerdown', outside)
      document.removeEventListener('focusin', outside)
      document.removeEventListener('keydown', escape)
    }
  }, [open])

  const here = (page: Page) => pathname.replace(/\/$/, '') === page.href.slice(0, -1)
  const dot = <span className="h-2 w-2 rounded-full bg-stop"><span className="sr-only">Needs attention</span></span>
  const count = waiting > 0 && (
    <span className="num flex h-[18px] min-w-[18px] items-center justify-center rounded-full bg-stop px-1 text-[11px] font-bold text-white">
      {waiting}<span className="sr-only"> pending reports</span>
    </span>
  )
  function badge(pages: Page[]) {
    const has = (href: string) => pages.some(p => p.href === href)
    return (
      <>
        {has('/admin/reports/') && count}
        {((has('/admin/apps/') && appsWaiting) || (has('/admin/server/') && server)) && dot}
      </>
    )
  }
  function link(page: Page) {
    return (
      <Link key={page.href} href={page.href} aria-current={here(page) ? 'page' : undefined} onClick={close}
        className={`${base} ${here(page) ? active : normal} justify-between px-3 py-2.5`}>
        {page.label}{badge([page])}
      </Link>
    )
  }
  const explorer = (
    <a href="https://explorer.orien.network/" target="_blank" rel="noopener noreferrer" onClick={close}
       className={`${base} ${normal} px-3 py-2.5 lg:ml-auto`}>
      Explorer <ArrowUpRight size={15} aria-hidden/>
    </a>
  )
  return (
    <nav ref={nav} aria-label="Dashboard" className="relative ml-auto min-w-0 lg:ml-2 lg:flex-1">
      <div className="hidden items-center gap-1 lg:flex">
        {link(home)}
        {groups.map(({label, pages}) => {
          const expanded = open === label
          return (
            <div key={label} className="relative" onBlur={e => {
              if (expanded && e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) close()
            }}>
              <button type="button" aria-expanded={expanded} aria-controls={expanded ? `admin-${label}` : undefined}
                onClick={() => toggle(label)}
                className={`${base} ${expanded || pages.some(here) ? active : normal} h-10 px-2.5`}>
                {label}{badge(pages)}
                <ChevronDown size={14} aria-hidden className={expanded ? 'rotate-180' : ''}/>
              </button>
              {expanded && <div id={`admin-${label}`} className={`${popover} left-0 w-52`}>{pages.map(link)}</div>}
            </div>
          )
        })}
        {explorer}
      </div>
      <div className="lg:hidden">
        <button type="button" aria-expanded={open === 'mobile'} aria-controls={open === 'mobile' ? 'admin-mobile' : undefined}
          onClick={() => toggle('mobile')} className={`${base} h-10 bg-raised px-3 text-ink`}>
          {open === 'mobile' ? <X size={16} aria-hidden/> : <Menu size={16} aria-hidden/>}
          Menu {badge(groups.flatMap(g => g.pages))}
        </button>
        {open === 'mobile' && (
          <div className={`${popover} right-0 max-h-[calc(100dvh-5rem)] w-[min(21rem,calc(100vw-2rem))] overflow-y-auto overscroll-contain`} id="admin-mobile">
            {link(home)}
            {groups.map(({label, pages}) => (
              <section key={label} className="mt-1 border-t border-line pt-2">
                <h2 className="px-3 pb-1 text-xs font-semibold text-pearl">{label}</h2>
                {pages.map(link)}
              </section>
            ))}
            {explorer}
          </div>
        )}
      </div>
    </nav>
  )
}
