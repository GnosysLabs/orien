'use client'

import { useEffect } from 'react'

const FILES = '/portal-app/'

/** The Portal: Orien Wallet's own pages, under the site's top bar. They are
 * built from apps/wallet/frontend (src/portal) into public/portal-app by
 * deploy/site.sh, and draw themselves into the empty box below. */
export function PortalFrame({ build }: { build: string }) {
  useEffect(() => {
    if (!document.querySelector(`script[src^="${FILES}"]`)) {
      const script = document.createElement('script')
      script.type = 'module'
      script.src = `${FILES}portal.js?${build}`
      document.body.append(script)
    }
    // The Portal and its styles stay with the document, so leaving loads the
    // next page in full. That also lets the browser ask about unsent words.
    const leave = (event: MouseEvent) => {
      if (event.defaultPrevented || event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
      const link = (event.target as Element | null)?.closest?.('a')
      if (!link?.href || link.target === '_blank' || link.closest('#portal')) return
      const to = new URL(link.href)
      if (to.origin !== location.origin || link.getAttribute('href')?.startsWith('#')) return
      event.preventDefault()
      if (to.pathname !== location.pathname) location.assign(to.href)
    }
    document.addEventListener('click', leave, true)
    return () => document.removeEventListener('click', leave, true)
  }, [build])

  return (
    <>
      <link rel="stylesheet" href={`${FILES}portal.css?${build}`} precedence="default" />
      <link rel="modulepreload" href={`${FILES}portal.js?${build}`} />
      {/* The Portal has its own words in every language, so the site leaves them alone.
          The bar above is 65 pixels tall. */}
      <div id="portal" data-no-i18n suppressHydrationWarning className="bg-black" style={{ height: 'calc(100dvh - 65px)', ['--site-bar' as string]: '65px' }} />
    </>
  )
}
