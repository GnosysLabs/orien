'use client'

import { useEffect, useRef, useState, type ReactNode } from 'react'

/* Badges beside names, each in its own shape and colour of the app's dark
 * metallic sheen, drifting. Verified, as on X, is a scalloped badge with a
 * check cut into it. Each says what it is in a small card shown on hover,
 * focus or tap. The Market server works out who has which
 * (crates/market/src/badges.rs), in the order of BADGES. The same set is
 * in Orien Wallet (apps/wallet/ui/index.html). */

type Def = { title: string; text: string; colors: string[]; ink: string; shape: ReactNode; glyph: ReactNode; scale: number; cy: number }

const BADGES: Record<string, Def> = {
  verified: {
    title: "Verified",
    text: "This profile linked a wallet and proved it’s theirs, with a small payment only the wallet’s owner could make.",
    colors: ["#4fc27f", "#378859", "#4bb879", "#2e714a", "#4fc27f", "#337c51", "#42a36b", "#4fc27f"],
    ink: '#000000',
    shape: null,
    glyph: null,
    scale: 1,
    cy: 12,
  },
  team: {
    title: "Orien team",
    text: "Part of the team that builds Orien.",
    colors: ["#d65fa0", "#4e599d", "#a063bc", "#256559", "#e0a840", "#47518f", "#b45086", "#d65fa0"],
    ink: '#000000',
    shape: <><polygon points="12,0.7 15.52,3.5 19.99,4.01 20.5,8.48 23.3,12 20.5,15.52 19.99,19.99 15.52,20.5 12,23.3 8.48,20.5 4.01,19.99 3.5,15.52 0.7,12 3.5,8.48 4.01,4.01 8.48,3.5" /></>,
    glyph: <><g transform="translate(12 12) scale(.0469) translate(-256 -258)" fill="#000" stroke="none"><rect x="239" y="74" width="36" height="66" rx="18" /><rect x="239" y="74" width="36" height="66" rx="18" transform="rotate(-44 256 298)" /><rect x="239" y="74" width="36" height="66" rx="18" transform="rotate(44 256 298)" /><path d="M138 298 A118 118 0 0 1 374 298 Z" /><rect x="76" y="338" width="360" height="40" rx="20" /><rect x="156" y="406" width="200" height="36" rx="18" /></g></>,
    scale: 0.66,
    cy: 12,
  },
  validator: {
    title: "Validator",
    text: "Runs a validator: it checks payments for the network, with ORN staked behind it.",
    colors: ["#52b4e3", "#397e9f", "#4eabd8", "#306884", "#52b4e3", "#347391", "#4597bf", "#52b4e3"],
    ink: '#000000',
    shape: <><polygon points="6.5,3 17.5,3 22.3,12 17.5,21 6.5,21 1.7,12" /></>,
    glyph: <><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" /></>,
    scale: 0.56,
    cy: 12,
  },
  early: {
    title: "Early",
    text: "Linked a wallet in Orien’s first month.",
    colors: ["#d0637f", "#924559", "#c65e79", "#79394a", "#d0637f", "#853f51", "#af536b", "#d0637f"],
    ink: '#000000',
    shape: <><rect x="2" y="2" width="20" height="20" rx="6" /></>,
    glyph: <><path d="M12 2v8" /><path d="m4.93 10.93 1.41 1.41" /><path d="M2 18h2" /><path d="M20 18h2" /><path d="m19.07 10.93-1.41 1.41" /><path d="M22 22H2" /><path d="m8 6 4-4 4 4" /><path d="M16 18a4 4 0 0 0-8 0" /></>,
    scale: 0.6,
    cy: 12,
  },
  streak: {
    title: "Streak",
    text: "Mined 168 hours in a row: a whole week without a break.",
    colors: ["#e2643a", "#9e4629", "#d75f37", "#833a22", "#e2643a", "#914025", "#be5431", "#e2643a"],
    ink: '#000000',
    shape: <><path d="M12 1.6C14.5 4.4 21 9.6 21 14.6a9 9 0 0 1-18 0C3 9.6 9.5 4.4 12 1.6Z" /></>,
    glyph: <><path d="M12 3q1 4 4 6.5t3 5.5a1 1 0 0 1-14 0 5 5 0 0 1 1-3 1 1 0 0 0 5 0c0-2-1.5-3-1.5-5q0-2 2.5-4" /></>,
    scale: 0.52,
    cy: 14.3,
  },
  holder: {
    title: "Holder",
    text: "Holds 10,000 ORN or more in their linked wallets.",
    colors: ["#a868c6", "#76498b", "#a063bc", "#613c73", "#a868c6", "#6c437f", "#8d57a6", "#a868c6"],
    ink: '#000000',
    shape: <><polygon points="12,1.4 22.6,12 12,22.6 1.4,12" /></>,
    glyph: <><path d="M10.5 3 8 9l4 13 4-13-2.5-6" /><path d="M17 3a2 2 0 0 1 1.6.8l3 4a2 2 0 0 1 .013 2.382l-7.99 10.986a2 2 0 0 1-3.247 0l-7.99-10.986A2 2 0 0 1 2.4 7.8l2.998-3.997A2 2 0 0 1 7 3z" /><path d="M2 9h20" /></>,
    scale: 0.5,
    cy: 12,
  },
  referrer: {
    title: "Referrer",
    text: "Brought someone to Orien who linked a wallet and mined.",
    colors: ["#d9a436", "#987326", "#ce9c33", "#7e5f1f", "#d9a436", "#8b6923", "#b68a2d", "#d9a436"],
    ink: '#000000',
    shape: <><circle cx="12" cy="12" r="10.6" /></>,
    glyph: <><path d="M11 15h2a2 2 0 1 0 0-4h-3c-.6 0-1.1.2-1.4.6L3 17" /><path d="m7 21 1.6-1.4c.3-.4.8-.6 1.4-.6h4c1.1 0 2.1-.4 2.8-1.2l4.6-4.4a2 2 0 0 0-2.75-2.91l-4.2 3.9" /><path d="m2 16 6 6" /><circle cx="16" cy="9" r="2.9" /><circle cx="6" cy="5" r="3" /></>,
    scale: 0.58,
    cy: 12,
  },
  trader: {
    title: "Trader",
    text: "Finished a trade on the Exchange.",
    colors: ["#2fb8a6", "#218174", "#2daf9e", "#1b6b60", "#2fb8a6", "#1e766a", "#279b8b", "#2fb8a6"],
    ink: '#000000',
    shape: <><rect x="1.2" y="3.6" width="21.6" height="16.8" rx="8.4" /></>,
    glyph: <><path d="M8 3 4 7l4 4" /><path d="M4 7h16" /><path d="m16 21 4-4-4-4" /><path d="M20 17H4" /></>,
    scale: 0.56,
    cy: 12,
  },
  moderator: {
    title: "Moderator",
    text: "Helps keep the Community’s group chat friendly.",
    colors: ["#8f9bb0", "#646c7b", "#8893a7", "#535a66", "#8f9bb0", "#5c6371", "#788294", "#8f9bb0"],
    ink: '#000000',
    shape: <><polygon points="8.2,2 15.8,2 22,8.2 22,15.8 15.8,22 8.2,22 2,15.8 2,8.2" /></>,
    glyph: <><path d="m14 13-8.381 8.38a1 1 0 0 1-3.001-3l8.384-8.381" /><path d="m16 16 6-6" /><path d="m21.5 10.5-8-8" /><path d="m8 8 6-6" /><path d="m8.5 7.5 8 8" /></>,
    scale: 0.56,
    cy: 12,
  },
  bughunter: {
    title: "Bug hunter",
    text: "Reported a problem in Orien Wallet that got fixed.",
    colors: ["#8fae4f", "#647a37", "#88a54b", "#53652e", "#8fae4f", "#5c6f33", "#789242", "#8fae4f"],
    ink: '#000000',
    shape: <><polygon points="12,1.7 22.3,9.2 18.4,21.3 5.6,21.3 1.7,9.2" /></>,
    glyph: <><path d="M12 20v-9" /><path d="M14 7a4 4 0 0 1 4 4v3a6 6 0 0 1-12 0v-3a4 4 0 0 1 4-4z" /><path d="M14.12 3.88 16 2" /><path d="M21 21a4 4 0 0 0-3.81-4" /><path d="M21 5a4 4 0 0 1-3.55 3.97" /><path d="M22 13h-4" /><path d="M3 21a4 4 0 0 1 3.81-4" /><path d="M3 5a4 4 0 0 0 3.55 3.97" /><path d="M6 13H2" /><path d="m8 2 1.88 1.88" /><path d="M9 7.13V6a3 3 0 1 1 6 0v1.13" /></>,
    scale: 0.52,
    cy: 12.8,
  },
}

export type BadgeKind = keyof typeof BADGES

/** Each badge's sheen and the shape cut from it, as CSS: a background that
 * drifts as the pearl buttons' does, so it moves wherever the badge is. */
const ART: Record<string, { grad: string; mask: string }> = {
  "verified": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpath d='M3.85 8.62a4 4 0 0 1 4.78-4.77 4 4 0 0 1 6.74 0 4 4 0 0 1 4.78 4.78 4 4 0 0 1 0 6.74 4 4 0 0 1-4.77 4.78 4 4 0 0 1-6.75 0 4 4 0 0 1-4.78-4.77 4 4 0 0 1 0-6.76Z'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #4fc27f 0%, #378859 14%, #4bb879 29%, #2e714a 43%, #4fc27f 57%, #337c51 71%, #42a36b 86%, #4fc27f 100%)"
  },
  "team": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpolygon points='12,0.7 15.52,3.5 19.99,4.01 20.5,8.48 23.3,12 20.5,15.52 19.99,19.99 15.52,20.5 12,23.3 8.48,20.5 4.01,19.99 3.5,15.52 0.7,12 3.5,8.48 4.01,4.01 8.48,3.5'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #d65fa0 0%, #4e599d 14%, #a063bc 29%, #256559 43%, #e0a840 57%, #47518f 71%, #b45086 86%, #d65fa0 100%)"
  },
  "validator": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpolygon points='6.5,3 17.5,3 22.3,12 17.5,21 6.5,21 1.7,12'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #52b4e3 0%, #397e9f 14%, #4eabd8 29%, #306884 43%, #52b4e3 57%, #347391 71%, #4597bf 86%, #52b4e3 100%)"
  },
  "early": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Crect x='2' y='2' width='20' height='20' rx='6'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #d0637f 0%, #924559 14%, #c65e79 29%, #79394a 43%, #d0637f 57%, #853f51 71%, #af536b 86%, #d0637f 100%)"
  },
  "streak": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpath d='M12 1.6C14.5 4.4 21 9.6 21 14.6a9 9 0 0 1-18 0C3 9.6 9.5 4.4 12 1.6Z'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #e2643a 0%, #9e4629 14%, #d75f37 29%, #833a22 43%, #e2643a 57%, #914025 71%, #be5431 86%, #e2643a 100%)"
  },
  "holder": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpolygon points='12,1.4 22.6,12 12,22.6 1.4,12'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #a868c6 0%, #76498b 14%, #a063bc 29%, #613c73 43%, #a868c6 57%, #6c437f 71%, #8d57a6 86%, #a868c6 100%)"
  },
  "referrer": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Ccircle cx='12' cy='12' r='10.6'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #d9a436 0%, #987326 14%, #ce9c33 29%, #7e5f1f 43%, #d9a436 57%, #8b6923 71%, #b68a2d 86%, #d9a436 100%)"
  },
  "trader": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Crect x='1.2' y='3.6' width='21.6' height='16.8' rx='8.4'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #2fb8a6 0%, #218174 14%, #2daf9e 29%, #1b6b60 43%, #2fb8a6 57%, #1e766a 71%, #279b8b 86%, #2fb8a6 100%)"
  },
  "moderator": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpolygon points='8.2,2 15.8,2 22,8.2 22,15.8 15.8,22 8.2,22 2,15.8 2,8.2'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #8f9bb0 0%, #646c7b 14%, #8893a7 29%, #535a66 43%, #8f9bb0 57%, #5c6371 71%, #788294 86%, #8f9bb0 100%)"
  },
  "bughunter": {
    "mask": "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cg fill='black' stroke='black' stroke-width='1.6' stroke-linejoin='round'%3E%3Cpolygon points='12,1.7 22.3,9.2 18.4,21.3 5.6,21.3 1.7,9.2'/%3E%3C/g%3E%3C/svg%3E\")",
    "grad": "linear-gradient(115deg, #8fae4f 0%, #647a37 14%, #88a54b 29%, #53652e 43%, #8fae4f 57%, #5c6f33 71%, #789242 86%, #8fae4f 100%)"
  }
}

/** One badge's picture. */
function BadgeIcon({ kind, className }: { kind: string; className: string }) {
  const badge = BADGES[kind]
  const art = ART[kind]
  return (
    <span className={`relative inline-block shrink-0 ${className}`} aria-hidden>
      <span
        className="absolute inset-0"
        style={{
          backgroundImage: art.grad,
          backgroundSize: '300% 100%',
          animation: 'pearl-drift 8s linear infinite',
          WebkitMaskImage: art.mask,
          maskImage: art.mask,
          WebkitMaskSize: '100% 100%',
          maskSize: '100% 100%',
          WebkitMaskRepeat: 'no-repeat',
          maskRepeat: 'no-repeat',
        }}
      />
      <svg viewBox="0 0 24 24" className="absolute inset-0 h-full w-full" fill="none" stroke={badge.ink} strokeWidth={2.1} strokeLinecap="round" strokeLinejoin="round">
        {kind === 'verified' ? (
          <path d="m16 9-5.5 5.5L8 12" />
        ) : (
          <g transform={`translate(12 ${badge.cy}) scale(${badge.scale}) translate(-12 -12)`}>{badge.glyph}</g>
        )}
      </svg>
    </span>
  )
}

/** Something that shows a card on hover, focus or tap: a badge, or the
 * "+" holding the rest. */
function WithCard({ label, kinds, children }: { label: string; kinds: string[]; children: ReactNode }) {
  const mark = useRef<HTMLSpanElement>(null)
  const [at, setAt] = useState<{ left: number; top: number; below: boolean } | null>(null)
  const show = () => {
    const box = mark.current?.getBoundingClientRect()
    if (!box) return
    const width = 260
    const left = Math.max(10, Math.min(window.innerWidth - width - 10, box.left + box.width / 2 - width / 2))
    const below = box.bottom + 120 * kinds.length < window.innerHeight
    setAt({ left, top: below ? box.bottom + 8 : box.top - 8, below })
  }
  const hide = () => setAt(null)
  useEffect(() => {
    if (!at) return
    const away = (event: Event) => {
      if (!mark.current?.contains(event.target as Node)) hide()
    }
    document.addEventListener('scroll', hide, true)
    document.addEventListener('pointerdown', away)
    return () => {
      document.removeEventListener('scroll', hide, true)
      document.removeEventListener('pointerdown', away)
    }
  }, [at])
  return (
    <span
      ref={mark}
      role="img"
      aria-label={label}
      tabIndex={0}
      className="inline-flex shrink-0 cursor-default items-center rounded-full focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-pearl"
      onMouseEnter={show}
      onMouseLeave={hide}
      onFocus={show}
      onBlur={hide}
      onClick={(event) => {
        // On a link or a row, a tap shows the card rather than opening it.
        event.preventDefault()
        event.stopPropagation()
        if (at) hide()
        else show()
      }}
    >
      {children}
      {at && (
        <span
          role="tooltip"
          className="pointer-events-none fixed z-[80] max-h-[calc(100vh-20px)] w-[260px] overflow-y-auto rounded-xl border border-line bg-surface p-4 text-left font-normal normal-case tracking-normal shadow-2xl shadow-black/40"
          style={at.below ? { left: at.left, top: at.top } : { left: at.left, top: Math.max(10, at.top), transform: 'translateY(-100%)' }}
        >
          {kinds.map((kind, i) => (
            <span key={kind} className={`block ${i ? 'mt-3.5 border-t border-line pt-3.5' : ''}`}>
              <span className="flex items-center gap-2 text-sm font-semibold text-ink">
                <BadgeIcon kind={kind} className="h-5 w-5" />
                {BADGES[kind].title}
              </span>
              <span className="mt-2 block text-[13px] leading-relaxed text-muted">{BADGES[kind].text}</span>
            </span>
          ))}
        </span>
      )}
    </span>
  )
}

/** One badge, with its card. */
export function Badge({ kind, className = 'h-4 w-4' }: { kind: BadgeKind; className?: string }) {
  if (!BADGES[kind]) return null
  return (
    <WithCard label={BADGES[kind].title} kinds={[kind]}>
      <BadgeIcon kind={kind} className={className} />
    </WithCard>
  )
}

/** Badges shown beside a name before the rest go behind a "+". */
const SHOWN = 3

/** A person's badges: the first three, then a "+" with the rest in its card.
 * From a server before badges: Verified alone, when they linked a wallet. */
export function BadgeRow({ badges, verified, all: every = false, className = 'h-4 w-4' }: { badges?: string[] | null; verified?: boolean; all?: boolean; className?: string }) {
  const all = (badges ?? (verified ? ['verified'] : [])).filter((kind) => BADGES[kind])
  if (!all.length) return null
  // On a profile, every badge shows; elsewhere the first three and a "+".
  const shown = every ? all.length : SHOWN
  const rest = all.slice(shown)
  return (
    <span className="inline-flex shrink-0 items-center gap-1">
      {all.slice(0, shown).map((kind) => (
        <Badge key={kind} kind={kind} className={className} />
      ))}
      {rest.length > 0 && (
        <WithCard label={`${rest.length} more badges`} kinds={rest}>
          <span className="inline-grid h-[1.15em] min-w-[1.15em] place-items-center rounded-full border border-line bg-raised px-1 text-[11px] font-bold leading-none text-muted">
            +{rest.length}
          </span>
        </WithCard>
      )}
    </span>
  )
}
