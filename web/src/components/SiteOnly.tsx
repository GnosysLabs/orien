'use client'

import { usePathname } from 'next/navigation'
import { SIDEBAR } from '@/lib/nav'

/** On an explorer page: under /explorer/, or an explorer page served at
 * another address, such as explorer.orien.network's short ones (/address/…).
 * Those are known by the explorer's own frame already in the page. */
const onExplorer = (path: string) =>
  path.startsWith('/explorer') || (typeof document !== 'undefined' && document.querySelector('[data-explorer]') !== null)

/** The Portal fills the window under the top bar, like the app it is. */
export const onPortal = (path: string) => path.startsWith('/portal')

/** The site's own menus and footer: left off the explorer, which has its own.
 * With `portal` false, left off the Portal too. */
export function SiteOnly({ children, portal = true }: { children: React.ReactNode; portal?: boolean }) {
  const pathname = usePathname()
  return onExplorer(pathname) || (!portal && onPortal(pathname)) ? null : children
}

/** The page's main area: the site's centred column, or the explorer's own
 * full-width frame. */
export function Main({ children }: { children: React.ReactNode }) {
  const pathname = usePathname()
  return onExplorer(pathname) || onPortal(pathname) ? (
    <main className="flex flex-1 flex-col">{children}</main>
  ) : (
    <main className="mx-auto w-full max-w-[1200px] flex-1 px-4 py-6 sm:py-8">{children}</main>
  )
}

/** The column beside the sidebar on computers: everything but the sidebar. */
export function SiteColumn({ children }: { children: React.ReactNode }) {
  const pathname = usePathname()
  const beside = SIDEBAR && !onExplorer(pathname) && !pathname.startsWith('/admin')
  return <div className={`flex min-h-full flex-1 flex-col ${beside ? 'lg:pl-64' : ''}`}>{children}</div>
}
