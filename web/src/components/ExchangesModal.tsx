'use client'

import { useEffect, useRef, useState } from 'react'
import { X } from 'lucide-react'

type Pair = { pair: string; url: string }
type Exchange = { id: string; name: string; about: string; logo: string; pairs: Pair[] }

/** Only plain https pages: the same rule Orien Wallet applies to a listed pair. */
function safeUrl(url: unknown): url is string {
  return typeof url === 'string' && /^https:\/\/[^\s/@\\]/.test(url) && url.length <= 512
}

/** The list Orien Wallet shows, from the same signed file (exchanges.json). */
async function loadExchanges(): Promise<Exchange[]> {
  const served = await (await fetch('/exchanges.json', { cache: 'no-store' })).json()
  const list = JSON.parse(served.list)
  if (!Array.isArray(list.exchanges) || (list.expires && list.expires * 1000 < Date.now())) return []
  return list.exchanges
    .map((e: Exchange) => ({
      ...e,
      pairs: (e.pairs ?? []).filter((p) => p && typeof p.pair === 'string' && safeUrl(p.url)),
    }))
    .filter((e: Exchange) => typeof e.name === 'string' && e.pairs.length > 0)
}

const OPEN = '#exchanges'

/** The exchanges ORN trades on, as a pop-up, opened by any link to #exchanges.
 * The old Exchange page sends people here. */
export function ExchangesModal() {
  const dialog = useRef<HTMLDialogElement>(null)
  const [list, setList] = useState<Exchange[] | null>(null)

  useEffect(() => {
    const open = () => {
      const d = dialog.current
      if (!d || d.open) return
      d.showModal()
      loadExchanges().then(setList, () => setList([]))
    }
    const sync = () => {
      if (window.location.hash === OPEN) open()
      else dialog.current?.close()
    }
    // A link on the page opens it by its click, not by the address: Next.js's
    // links change the address without a hashchange.
    const click = (event: MouseEvent) => {
      if (event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
      if (!(event.target as Element | null)?.closest?.(`a[href="${OPEN}"]`)) return
      event.preventDefault()
      open()
    }
    if (window.location.hash === OPEN) open()
    window.addEventListener('hashchange', sync)
    document.addEventListener('click', click, true)
    return () => {
      window.removeEventListener('hashchange', sync)
      document.removeEventListener('click', click, true)
    }
  }, [])

  // However it closed. Not a place to close it: this can come after it was opened again.
  const closed = () => {
    if (!dialog.current?.open && window.location.hash === OPEN) history.replaceState(null, '', window.location.pathname + window.location.search)
  }
  const close = () => {
    dialog.current?.close()
    closed()
  }

  return (
    <dialog
      ref={dialog}
      onClose={closed}
      onClick={(e) => {
        if (e.target === dialog.current) close()
      }}
      aria-labelledby="exchanges-title"
      className="m-auto w-[min(560px,calc(100vw-32px))] rounded-3xl border border-line bg-surface p-0 text-ink shadow-2xl shadow-black/60 backdrop:bg-black/50 backdrop:backdrop-blur-md"
    >
      <div className="max-h-[calc(100dvh-64px)] overflow-y-auto p-6">
        <div className="mb-5 flex items-center justify-between gap-3">
          <h2 id="exchanges-title" className="text-xl font-bold">
            Exchanges
          </h2>
          <button
            type="button"
            onClick={close}
            aria-label="Close"
            className="grid h-8 w-8 place-items-center rounded-lg text-muted transition hover:bg-raised hover:text-ink"
          >
            <X className="h-4 w-4" aria-hidden />
          </button>
        </div>
        <div className="grid gap-3.5">
          {list === null && <p className="py-6 text-center text-sm text-muted">Loading…</p>}
          {list?.length === 0 && (
            <div className="rounded-2xl border border-line bg-raised/60 p-4.5">
              <b>No exchanges yet</b>
              <p className="mt-1 text-sm text-muted">
                ORN isn&apos;t listed on any exchange yet. Exchanges will appear here as soon as they list it, so check back
                soon. To help get ORN listed, ask the exchanges you trade on to add it.
              </p>
            </div>
          )}
          {list?.map((x) => (
            <div key={x.id} className="grid grid-cols-[52px_minmax(0,1fr)] items-center gap-x-4 gap-y-3 rounded-2xl border border-line bg-raised/60 p-4 sm:grid-cols-[52px_minmax(0,1fr)_max-content]">
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img src={x.logo} alt="" className="h-[52px] w-[52px] rounded-[14px] object-cover" />
              <div className="grid min-w-0 gap-1">
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                  <b className="text-base">{x.name}</b>
                  {x.pairs.map((p) => (
                    <span key={p.pair} className="rounded-lg border border-line px-2 text-[11px] font-semibold text-muted">
                      {p.pair}
                    </span>
                  ))}
                </div>
                <span className="text-[13px] leading-snug text-muted">{x.about}</span>
                <span className="text-xs text-muted/80">Independent exchange, not run by Orien.</span>
              </div>
              <div className="col-start-2 flex flex-wrap gap-2 sm:col-start-3">
                {x.pairs.map((p) => (
                  <a
                    key={p.pair}
                    href={p.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="pearl-fill rounded-full px-5 py-2 text-sm font-bold transition hover:brightness-105"
                  >
                    {x.pairs.length > 1 ? p.pair : 'Open'}
                  </a>
                ))}
              </div>
            </div>
          ))}
        </div>
      </div>
    </dialog>
  )
}
