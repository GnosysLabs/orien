'use client'

import { useEffect, useState } from 'react'
import { usePathname } from 'next/navigation'

// The website's own traffic pings, for the admin dashboard: one per page
// viewed, and one per wallet download. A visit counts only once the person
// does something on the page (scrolls, moves the mouse, taps or types):
// programs that load pages and leave are not people. The pages viewed
// before that are sent then. No cookies; the server keeps counts
// only (see crates/market/src/traffic.rs). The referrer goes only with the
// first page of a visit. The dashboard and the tailnet are not counted, nor
// a browser opted out with ?notrack=1 (the dashboard links to it);
// ?notrack=0 counts it again.
let firstView = true
const OPT_OUT = 'orien_no_analytics'
const CAMPAIGN = 'orien_from'
const HUMAN = 'orien_human'

/** Page views waiting for the person to do something on the page. */
const waiting: object[] = []
const human = () => {
  try {
    return sessionStorage.getItem(HUMAN) === '1'
  } catch {
    return false
  }
}
const ACTIVITY = ['scroll', 'pointermove', 'pointerdown', 'touchstart', 'keydown', 'wheel'] as const
function onActivity(event: Event) {
  if (!event.isTrusted) return
  for (const name of ACTIVITY) window.removeEventListener(name, onActivity, true)
  try {
    sessionStorage.setItem(HUMAN, '1')
  } catch {}
  for (const view of waiting.splice(0)) send(view)
}
/** Sends a page view now if the person has done something on the site in
 * this tab, else once they do. */
function view(body: object) {
  if (human()) return send(body)
  if (waiting.length === 0) for (const name of ACTIVITY) window.addEventListener(name, onActivity, { capture: true, passive: true })
  waiting.push(body)
}

/** Ad networks whose clicks count as their ad even when the ad's link has
 * no ?from=: the referrer's host, and the name it counts under. */
const AD_NETWORKS: [RegExp, string][] = [[/(^|\.)a-ads\.com$/i, 'aads']]

/** The ad network a click came from, by the referrer, if it's one we know. */
function adNetwork(): string | undefined {
  try {
    const host = document.referrer ? new URL(document.referrer).hostname : ''
    return AD_NETWORKS.find(([pattern]) => pattern.test(host))?.[1]
  } catch {
    return undefined
  }
}

/** The ad or campaign link this visit came through (?from=NAME, or a known
 * ad network's click), kept for the visit only (this tab), so its downloads
 * count for that ad too. */
function campaign(): string | undefined {
  try {
    const params = new URLSearchParams(location.search)
    const from = params.get('from') ?? params.get('ref') ?? (sessionStorage.getItem(CAMPAIGN) ? null : adNetwork())
    if (from && /^[a-z0-9_-]{1,24}$/i.test(from)) sessionStorage.setItem(CAMPAIGN, from.toLowerCase())
    return sessionStorage.getItem(CAMPAIGN) ?? undefined
  } catch {
    return undefined
  }
}

const optedOut = () => {
  try {
    return localStorage.getItem(OPT_OUT) === '1'
  } catch {
    return false
  }
}

export function send(body: object) {
  if (location.hostname.endsWith('.ts.net') || location.hostname === 'localhost' || optedOut()) return
  const data = JSON.stringify(body)
  if (!navigator.sendBeacon?.('/api/market/t', new Blob([data], { type: 'application/json' })))
    fetch('/api/market/t', { method: 'POST', body: data, keepalive: true }).catch(() => {})
}

/** Applies ?notrack=1 or ?notrack=0 and takes it out of the address bar;
 * returns what to tell the visitor, if anything. */
function applyOptOut(): string | null {
  const url = new URL(location.href)
  const flag = url.searchParams.get('notrack')
  if (flag === null) return null
  try {
    if (flag === '1') localStorage.setItem(OPT_OUT, '1')
    else localStorage.removeItem(OPT_OUT)
  } catch {
    return null
  }
  url.searchParams.delete('notrack')
  history.replaceState(null, '', url.pathname + url.search + url.hash)
  return flag === '1' ? 'Your visits in this browser are no longer counted.' : 'Your visits in this browser are counted again.'
}

/** A wallet download, from a link's address: the file's name. */
function download(href: string): string | null {
  try {
    const url = new URL(href, location.href)
    if (url.origin !== location.origin) return null
    return /^\/(wallet|downloads)\/.+\.[a-z]+$/i.test(url.pathname) ? url.pathname : null
  } catch {
    return null
  }
}

export function Analytics() {
  const pathname = usePathname()
  const [notice, setNotice] = useState<string | null>(null)

  useEffect(() => {
    const message = applyOptOut()
    if (message) {
      setTimeout(() => setNotice(message), 0)
      setTimeout(() => setNotice(null), 5000)
    }
    if (pathname.startsWith('/admin')) return
    view({ t: 'view', p: pathname, r: firstView ? document.referrer : '', c: campaign() })
    firstView = false
  }, [pathname])

  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      const link = (event.target as Element | null)?.closest?.('a[href]') as HTMLAnchorElement | null
      // A link that only opens a window explaining the download (Android's)
      // isn't one: the window's own Download button counts.
      const file = link && !link.closest('[data-explains]') && download(link.getAttribute('href') ?? '')
      if (file) send({ t: 'download', p: file, c: campaign() })
    }
    document.addEventListener('click', onClick, true)
    return () => document.removeEventListener('click', onClick, true)
  }, [])

  return notice ? (
    <div
      role="status"
      className="fixed bottom-24 left-1/2 z-50 -translate-x-1/2 rounded-xl border border-line bg-surface px-4 py-2.5 text-sm shadow-2xl lg:bottom-4"
    >
      {notice}
    </div>
  ) : null
}
