'use client'

import { useEffect, useState } from 'react'
import { Phone } from './Shot'

/** The wallet's sidebar, as it is in the pictures: where each row sits in the 1360 by 850 window,
 * and what the page behind it is for. */
const PAGES = [
  { id: 'wallet', name: 'Wallet', y: 109, says: 'Every payment, reward and coin you hold, in one place.' },
  { id: 'nexus', name: 'Nexus', y: 143, says: 'Your dashboard: prices, mining, weather and headlines.' },
  { id: 'exchange', name: 'Exchange', y: 177, says: 'Buy and sell ORN for SOL straight from your wallet.' },
  { id: 'mining', name: 'Mining', y: 261, w: 170, says: 'One button turns your computer into a miner.' },
  { id: 'staking', name: 'Staking', y: 295, says: 'Put ORN behind a validator and earn every hour.' },
  { id: 'explorer', name: 'Explorer', y: 329, says: 'The whole network, open for anyone to check.' },
  { id: 'walletconnect', name: 'WalletConnect', y: 363, says: 'Use your wallet with apps across the web.' },
  { id: 'messages', name: 'Messages', y: 447, says: 'Group chats, direct messages and red envelopes full of ORN.' },
  { id: 'community', name: 'Community', y: 481, says: 'Post, follow and tip people in ORN.' },
  { id: 'orientube', name: 'OrienTube', y: 515, says: 'Videos by members, with subtitles in your language.' },
  { id: 'collectables', name: 'Collectables', y: 549, says: 'Moving art, one owner each, bought with ORN.' },
  { id: 'orienverse', name: 'Orienverse', y: 583, says: 'A living village for the creature you raise.' },
  { id: 'crew', name: 'Crew', y: 617, says: 'Team up, share goals and climb the board together.' },
  { id: 'apps', name: 'Apps', y: 651, says: 'Games, books and tools that open inside the wallet.' },
  { id: 'settings', name: 'Settings', y: 757, says: 'Fifteen themes and fifteen languages.' },
] as const

type Page = (typeof PAGES)[number]['id']

/** Orien Wallet in the page: real pictures of it, with a sidebar that works. Phones get the phone
 * app instead, where the window would be too small to read. */
export function WalletTour() {
  const [page, setPage] = useState<Page>('wallet')
  // The other pages' pictures, fetched once the first is up, so a click shows at once.
  const [all, setAll] = useState(false)
  const [touched, setTouched] = useState(false)
  useEffect(() => {
    const start = () => setAll(true)
    if (!window.matchMedia('(min-width: 768px)').matches) return
    if (document.readyState === 'complete') { const timer = setTimeout(start, 600); return () => clearTimeout(timer) }
    window.addEventListener('load', start, { once: true })
    return () => window.removeEventListener('load', start)
  }, [])
  const now = PAGES.find((p) => p.id === page)!

  return (
    <>
      <div className="hidden md:block">
        <p className="mb-4 text-center text-sm text-muted" aria-live="polite">
          {touched ? (
            <><span className="font-semibold text-ink">{now.name}.</span> <span>{now.says}</span></>
          ) : (
            <span>Go ahead, click around. The sidebar works.</span>
          )}
        </p>
        <div className="relative aspect-[1360/850] overflow-hidden rounded-[14px] bg-black shadow-[0_24px_60px_-24px_rgb(150_120_255/0.16)] ring-1 ring-white/15">
          {PAGES.map(({ id, name }) =>
            id === page || id === 'wallet' || all ? (
              // eslint-disable-next-line @next/next/no-img-element
              <img
                key={id}
                src={`/home/${id}.webp`}
                alt={id === page ? `Orien Wallet’s ${name} page` : ''}
                width={1360}
                height={850}
                className={`absolute inset-0 h-full w-full ${id === page ? 'opacity-100' : 'opacity-0'}`}
              />
            ) : null,
          )}
          <span className="absolute left-[1.5%] top-[2.3%] flex gap-[5px]" aria-hidden>
            {['#ff5f57', '#febc2e', '#28c840'].map((c) => (
              <i key={c} className="block h-2 w-2 rounded-full" style={{ background: c }} />
            ))}
          </span>
          {PAGES.map((p) => (
            <button
              key={p.id}
              type="button"
              aria-label={p.name}
              aria-pressed={p.id === page}
              onClick={() => { setPage(p.id); setTouched(true) }}
              className={`absolute cursor-pointer rounded-[7px] outline-none transition hover:bg-white/10 focus-visible:ring-2 focus-visible:ring-pearl ${
                !touched && p.id === 'orienverse' ? 'tour-hint' : ''
              }`}
              style={{ left: '0.88%', width: `${((('w' in p && p.w) || 199) / 1360) * 100}%`, top: `${(p.y / 850) * 100}%`, height: '3.9%' }}
            />
          ))}
        </div>
      </div>
      <div className="relative mx-auto flex max-w-[420px] items-start justify-center md:hidden">
        <Phone name="wallet" alt="Orien Wallet on a phone: the balance and latest payments" className="z-10 w-[58%]" />
        <Phone name="messages" alt="Orien Group Chat on a phone, with a red envelope of ORN" className="-ml-[12%] mt-14 w-[50%]" />
      </div>
    </>
  )
}
