'use client'

import { useEffect, useId, useRef, useState } from 'react'

const BADGE_PATH =
  'M3.85 8.62a4 4 0 0 1 4.78-4.77 4 4 0 0 1 6.74 0 4 4 0 0 1 4.78 4.78 4 4 0 0 1 0 6.74 4 4 0 0 1-4.77 4.78 4 4 0 0 1-6.75 0 4 4 0 0 1-4.78-4.77 4 4 0 0 1 0-6.76Z'

const SHEEN = ['#b9f6dd', '#62dcae', '#cbf8e6', '#42c996', '#d8fbea', '#55d2ab', '#a2ecd0', '#b9f6dd']

/** The Verified mark, as on X: a badge with a check cut into it, in green
 * pearl, the app's metallic sheen, drifting. */
function VerifiedIcon({ className }: { className: string }) {
  const sheen = `vb-${useId().replace(/:/g, '')}`
  return (
    <svg viewBox="0 0 24 24" className={className} aria-hidden>
      <defs>
        <linearGradient id={sheen} gradientUnits="userSpaceOnUse" x1="-24" y1="0" x2="48" y2="12">
          {SHEEN.map((color, i) => (
            <stop key={i} offset={i / (SHEEN.length - 1)} stopColor={color} />
          ))}
          <animateTransform attributeName="gradientTransform" type="translate" values="0 0; 24 0; 0 0" dur="12s" repeatCount="indefinite" />
        </linearGradient>
      </defs>
      <path fill={`url(#${sheen})`} d={BADGE_PATH} />
      <path d="m16 9-5.5 5.5L8 12" fill="none" stroke="#0d2b1f" strokeWidth={2.6} strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

/** Badges shown beside names, each with what it means. More kinds go here. */
const BADGES = {
  verified: {
    title: 'Verified',
    text: 'This profile linked a wallet and proved it’s theirs, with a small payment only the wallet’s owner could make.',
    Icon: VerifiedIcon,
  },
} as const

export type BadgeKind = keyof typeof BADGES

/** A badge, with a small card saying what it means on hover, focus or tap. */
export function Badge({ kind, className = 'h-4 w-4' }: { kind: BadgeKind; className?: string }) {
  const badge = BADGES[kind]
  const mark = useRef<HTMLSpanElement>(null)
  const [at, setAt] = useState<{ left: number; top: number; below: boolean } | null>(null)
  const show = () => {
    const box = mark.current?.getBoundingClientRect()
    if (!box) return
    const width = 260
    const left = Math.max(10, Math.min(window.innerWidth - width - 10, box.left + box.width / 2 - width / 2))
    const below = box.bottom + 150 < window.innerHeight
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
      aria-label={badge.title}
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
      <badge.Icon className={className} />
      {at && (
        <span
          role="tooltip"
          className="pointer-events-none fixed z-[80] w-[260px] rounded-xl border border-line bg-surface p-4 text-left font-normal normal-case tracking-normal shadow-2xl shadow-black/40"
          style={at.below ? { left: at.left, top: at.top } : { left: at.left, top: at.top, transform: 'translateY(-100%)' }}
        >
          <span className="flex items-center gap-2 text-sm font-semibold text-ink">
            <badge.Icon className="h-5 w-5" />
            {badge.title}
          </span>
          <span className="mt-2 block text-[13px] leading-relaxed text-muted">{badge.text}</span>
        </span>
      )}
    </span>
  )
}
