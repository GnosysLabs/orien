'use client'

import { useState } from 'react'

/** Orien Wallet's themes, each with the two colours that tell it apart. */
const THEMES = [
  ['obsidian', 'Obsidian', '#000000', '#d2d2de'], ['moonrise', 'Moonrise', '#0a1020', '#a9c4ff'], ['san-francisco', 'San Francisco', '#0d1c2b', '#ff9e64'],
  ['alpenglow', 'Alpenglow', '#2e162d', '#ffae74'], ['lagoon', 'Lagoon', '#062a38', '#41d6e8'], ['nebula', 'Nebula', '#1d1146', '#c18cff'],
  ['canopy', 'Canopy', '#0b2416', '#8be37c'], ['gilded', 'Gilded', '#24180c', '#ffc65c'], ['koi', 'Koi', '#0b2624', '#ff8a5c'],
  ['mesa', 'Mesa', '#35140d', '#ff8f5e'], ['groove', 'Groove', '#fff0da', '#b5381f'], ['sakura', 'Sakura', '#ffeaf1', '#c21f5b'],
  ['riviera', 'Riviera', '#e6f3ff', '#0b57d0'], ['citrus', 'Citrus', '#fbffdf', '#1f6b35'], ['drift', 'Drift', '#f7f2ff', '#8a2be2'],
] as const

/** One picture of the wallet per theme; picking a theme repaints it. */
export function Themes() {
  const [theme, setTheme] = useState<string>('sakura')
  const name = THEMES.find(([id]) => id === theme)![1]
  return (
    <div className="grid items-center gap-8 lg:grid-cols-[minmax(0,1fr)_260px] lg:gap-12">
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img src={`/home/theme-${theme}.webp`} alt={`Orien Wallet in its ${name} theme`} width={1700} height={1063} loading="lazy"
        className="h-auto w-full rounded-[12px] ring-1 ring-white/20" />
      <div role="group" aria-label="Themes" className="grid grid-cols-3 gap-1.5 sm:grid-cols-5 lg:grid-cols-2">
        {THEMES.map(([id, label, ground, accent]) => (
          <button key={id} type="button" aria-pressed={theme === id} onClick={() => setTheme(id)}
            onPointerEnter={() => { new Image().src = `/home/theme-${id}.webp` }}
            className={`flex h-10 items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] font-medium transition ${
              theme === id ? 'bg-white/12 text-ink' : 'text-muted hover:bg-white/6 hover:text-ink'}`}>
            <i className="h-5 w-5 shrink-0 rounded-full ring-1 ring-white/25" aria-hidden
              style={{ background: `linear-gradient(135deg, ${ground} 50%, ${accent} 50%)` }} />
            <span className="truncate">{label}</span>
          </button>
        ))}
      </div>
    </div>
  )
}
