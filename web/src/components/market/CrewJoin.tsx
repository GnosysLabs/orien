'use client'

import { useEffect, useState } from 'react'
import {
  Anchor, Atom, Cpu, Crown, Flame, Gem, Leaf, Moon, Mountain, Pickaxe, Rocket, Shield, Star, Sun, Waves, Zap,
  type LucideIcon,
} from 'lucide-react'
import { DynamicIcon, type IconName } from 'lucide-react/dynamic'
import { ask } from '@/lib/market'
import { Avatar } from './Avatar'
import { Notice } from './Shell'
import { CopyText } from '@/components/CopyText'
import { WalletDownload } from '@/components/WalletDownload'

type Face = { id: number; name: string; picture: string | null }
type Goal = { goal: string; done: number; target: number; met: number | null; rays: number }
type Crew = {
  name: string; slug: string; motto: string; emblem: string; colour: string | null; public: boolean; level: number
  members: number; seats: number; full: boolean; hours: number; mining: number; recruits: number
  faces?: Face[]; goals?: Goal[]; inviter?: Face; code?: string; recruit_hours?: number; window_hours?: number
}

const icons: Record<string, LucideIcon> = {
  moon: Moon, flame: Flame, zap: Zap, pickaxe: Pickaxe, gem: Gem, mountain: Mountain, rocket: Rocket, star: Star,
  sun: Sun, waves: Waves, leaf: Leaf, crown: Crown, shield: Shield, anchor: Anchor, cpu: Cpu, atom: Atom,
}
// The wallet's emblem tints: [light, deep].
const tints: Record<string, [string, string]> = {
  violet: ['#d9c8ff', '#a98bff'], blue: ['#c7dcff', '#8fb1ff'], teal: ['#bff3ea', '#74d6c6'], green: ['#d2f5c4', '#8bd98f'],
  amber: ['#ffe9a8', '#f5bf55'], orange: ['#ffd2b0', '#ff9d66'], rose: ['#ffd0e1', '#ff8fb4'], pearl: ['#ffffff', '#c9cbd6'],
}
const ownTint: Record<string, string> = {
  moon: 'violet', flame: 'rose', zap: 'amber', pickaxe: 'rose', gem: 'teal', mountain: 'blue', rocket: 'orange', star: 'amber',
  sun: 'amber', waves: 'blue', leaf: 'green', crown: 'amber', shield: 'blue', anchor: 'teal', cpu: 'violet', atom: 'teal',
}
const goalNames: Record<string, string> = {
  recruit: 'Bring in new miners', together: 'Mine together', clock: 'Round the clock', full_house: 'Full house',
  stake_hold: 'Hold the stake', stake_spread: 'Spread the stake', stake_more: 'Stake more',
}
// What a goal's numbers count, where they aren't plain counts.
const goalUnits: Record<string, string> = { together: ' h', stake_hold: ' ORN', stake_spread: ' validators', stake_more: ' ORN' }

function Emblem({ emblem, colour, size }: { emblem: string; colour: string | null; size: number }) {
  const Icon = icons[emblem]
  const iconSize = Math.round(size * 0.46)
  const [a, b] = tints[colour ?? ownTint[emblem] ?? 'pearl'] ?? tints.pearl
  return (
    <span
      aria-hidden
      className="inline-grid flex-none place-items-center text-[#17131f]"
      style={{ width: size, height: size, background: `linear-gradient(135deg, ${a}, ${b})`,
        clipPath: 'polygon(50% 0, 93.3% 25%, 93.3% 75%, 50% 100%, 6.7% 75%, 6.7% 25%)' }}
    >
      {Icon ? (
        <Icon size={iconSize} strokeWidth={2.1} />
      ) : (
        // Any other Lucide glyph the crew picked, loaded on its own.
        <DynamicIcon name={emblem as IconName} size={iconSize} strokeWidth={2.1} fallback={() => <Pickaxe size={iconSize} strokeWidth={2.1} />} />
      )}
    </span>
  )
}

/** /c/NAME/?i=CODE: what a crew invite link opens. The web server sends every
 * /c/ address here; the crew and the code come from the browser's address. */
export function CrewJoin() {
  const [crew, setCrew] = useState<Crew | null>(null)
  const [trouble, setTrouble] = useState('')
  const [link, setLink] = useState('')

  useEffect(() => {
    const slug = decodeURIComponent(window.location.pathname.replace(/^\/c\//, '').replace(/\/$/, ''))
    const code = new URLSearchParams(window.location.search).get('i') ?? ''
    setLink(window.location.href)
    const path = /^[0-9a-f]{8}$/i.test(code) ? `/crews/invite/${code}` : slug ? `/crews/${encodeURIComponent(slug)}` : ''
    if (!path) return setTrouble('This link doesn’t name a crew.')
    ask<Crew>(path)
      .then(setCrew)
      .catch((error: Error) =>
        setTrouble(error.message === 'not found' ? 'This invite link isn’t for a crew any more. Ask for a new one.' : error.message),
      )
  }, [])

  if (trouble) return <Notice tone="bad">{trouble}</Notice>
  if (!crew) return <p className="text-muted">Loading…</p>
  const invited = !!crew.inviter

  return (
    <div className="space-y-6">
      <section className="rounded-2xl border border-line bg-surface p-6 text-center sm:p-10">
        <Emblem emblem={crew.emblem} colour={crew.colour} size={84} />
        {invited && (
          <p className="mt-5 flex items-center justify-center gap-2 text-sm text-muted">
            <Avatar name={crew.inviter!.name} picture={crew.inviter!.picture} size={22} />
            <span><b className="text-ink">{crew.inviter!.name}</b> invited you to mine with</span>
          </p>
        )}
        <h1 className="mt-3 text-4xl font-bold tracking-tight text-ink">{crew.name}</h1>
        {crew.motto && <p className="mt-2 text-lg text-muted">{crew.motto}</p>}
        <div className="mx-auto mt-6 flex max-w-md justify-center -space-x-2">
          {(crew.faces ?? []).slice(0, 8).map((f) => (
            <span key={f.id} className="rounded-full ring-2 ring-surface"><Avatar name={f.name} picture={f.picture} size={36} /></span>
          ))}
        </div>
        <dl className="mx-auto mt-6 grid max-w-lg grid-cols-3 border-t border-line pt-5 text-sm">
          <div><dt className="text-muted">Members</dt><dd className="text-xl font-semibold text-ink">{crew.members} of {crew.seats}</dd></div>
          <div><dt className="text-muted">Hours this week</dt><dd className="text-xl font-semibold text-ink">{crew.hours}</dd></div>
          <div><dt className="text-muted">Mining now</dt><dd className="text-xl font-semibold text-ink">{crew.mining}</dd></div>
        </dl>
      </section>

      <section className="grid gap-3 rounded-2xl border border-line bg-surface p-5 sm:p-6">
        <h2 className="text-xl font-bold tracking-tight text-ink">How to join</h2>
        <ol className="list-decimal space-y-1.5 pl-5 text-sm leading-relaxed text-muted">
          <li>Download Orien Wallet below and create an Orien Network account.</li>
          {invited ? (
            <li>Within {crew.window_hours ?? 12} hours of signing up, open <b className="text-ink">Crew</b>, paste this link under <b className="text-ink">Have an invite link?</b> and press Join.</li>
          ) : (
            <li>Open <b className="text-ink">Crew</b>, find {crew.name} and press Join.</li>
          )}
          <li>Mine together. Every week the crew’s goals pay Rays to everyone who mined 3 hours or more, to spend in the Rays shop.</li>
        </ol>
        {invited && link && <CopyText text={link} label="Invite link" />}
        {crew.full && <Notice tone="bad">{crew.name} is full right now. It gets more seats as it brings in new miners.</Notice>}
      </section>

      {crew.goals && crew.goals.length > 0 && (
        <section className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
          <h2 className="text-xl font-bold tracking-tight text-ink">This week’s goals</h2>
          <ul className="mt-3 divide-y divide-line text-sm">
            {crew.goals.map((g) => (
              <li key={g.goal} className="flex items-center justify-between gap-3 py-2.5">
                <span className="text-ink">{goalNames[g.goal] ?? g.goal}</span>
                <span className="text-muted">{g.met ? 'Done' : `${g.done} of ${g.target}${goalUnits[g.goal] ?? ''}`} · {g.rays} Rays each</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      <WalletDownload />
    </div>
  )
}
