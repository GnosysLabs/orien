'use client'

import { useEffect, useState, useSyncExternalStore, Fragment, type ReactNode } from 'react'
import {
  Anchor, Atom, Cpu, Crown, Flame, Gem, Leaf, Moon, Mountain, Pickaxe, Rocket, Shield, Star, Sun, Waves, Zap,
  type LucideIcon,
} from 'lucide-react'
import { DynamicIcon, type IconName } from 'lucide-react/dynamic'
import invites from './crew-invite.json'
import { ask } from '@/lib/market'
import { Avatar } from './Avatar'
import { Notice } from './Shell'
import { CopyText } from '@/components/CopyText'
import { WalletDownload } from '@/components/WalletDownload'

type Face = { id: number; name: string; picture: string | null }
type Goal = { goal: GoalId; done: number; target: number; met: number | null; rays: number; balanced?: boolean; holders?: number; open?: number; split?: number[]; previous?: number; bonus?: Goal }
type Crew = {
  name: string; slug: string; motto: string; emblem: string; colour: string | null; public: boolean; level: number
  members: number; seats: number; full: boolean; hours: number; mining: number; staked: string; recruits: number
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
const goalUnits: Record<string, 'time' | 'total' | 'validators'> = {
  together: 'time', clock: 'time', stake_hold: 'total', stake_spread: 'validators',
}
type GoalId = 'recruit' | 'together' | 'clock' | 'full_house' | 'stake_hold' | 'stake_spread' | 'stake_more'

function subscribe(change: () => void) {
  window.addEventListener('orien-lang-change', change)
  return () => window.removeEventListener('orien-lang-change', change)
}
const language = () => document.documentElement.lang
const english = () => 'en'

// Keep names and wallet controls as React children, in each language’s word order.
function format(template: string, ...values: ReactNode[]) {
  return template.split(/\{(\d+)\}/).map((part, i) =>
    i % 2 ? <Fragment key={i}>{values[Number(part)]}</Fragment> : part)
}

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
  const lang = useSyncExternalStore(subscribe, language, english)
  const t = invites[lang as keyof typeof invites] ?? invites.en
  const [trouble, setTrouble] = useState<'missing' | 'expired' | 'error'>()
  const [link, setLink] = useState('')

  useEffect(() => {
    const slug = window.location.pathname.replace(/^\/c\//, '').replace(/\/$/, '')
    const code = new URLSearchParams(window.location.search).get('i') ?? ''
    setLink(window.location.href)
    const path = /^[0-9a-f]{8}$/i.test(code) ? `/crews/invite/${code}` : slug && !slug.includes('/') ? `/crews/${slug}` : ''
    if (!path) return setTrouble('missing')
    ask<Crew>(path)
      .then(setCrew)
      .catch((error: Error) =>
        setTrouble(error.message === 'not found' ? 'expired' : 'error'),
      )
  }, [])

  if (trouble) return <Notice tone="bad"><span data-no-i18n>{t[trouble]}</span></Notice>
  if (!crew) return <p data-no-i18n className="text-muted">{t.loading}</p>
  const invited = !!crew.inviter

  return (
    <div className="space-y-6">
      <section data-no-i18n className="rounded-2xl border border-line bg-surface p-6 text-center sm:p-10">
        <Emblem emblem={crew.emblem} colour={crew.colour} size={84} />
        {invited && (
          <p className="mt-5 flex items-center justify-center gap-2 text-sm text-muted">
            <Avatar name={crew.inviter!.name} picture={crew.inviter!.picture} size={22} />
            <span>{format(t.inviter, <b className="text-ink">{crew.inviter!.name}</b>)}</span>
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
          <div><dt className="text-muted">{t.members}</dt><dd className="text-xl font-semibold text-ink">{format(t.count, crew.members, crew.seats)}</dd></div>
          <div><dt className="text-muted">{t.hours}</dt><dd className="text-xl font-semibold text-ink">{crew.hours}</dd></div>
          <div><dt className="text-muted">{t.stake} (ORN)</dt><dd className="break-words text-xl font-semibold text-ink">{Math.floor(Number(crew.staked)).toLocaleString(lang)}</dd></div>
        </dl>
      </section>

      <section data-no-i18n className="grid gap-3 rounded-2xl border border-line bg-surface p-5 sm:p-6">
        <h2 className="text-xl font-bold tracking-tight text-ink">{t.how}</h2>
        <ol className="list-decimal space-y-1.5 pl-5 text-sm leading-relaxed text-muted">
          <li>{t.download}</li>
          <li>{invited
            ? format(t.timed, crew.window_hours ?? 12, <b>{t.crew}</b>, <b>{t.paste}</b>, <b>{t.join}</b>)
            : format(t.open, <b>{t.crew}</b>, <b>{crew.name}</b>, <b>{t.join}</b>)}</li>
          {invited && <li>{t.verify} {t.qualify}</li>}
          <li>{t.earn}</li>
          <li>{format(t.cap, 700)}</li>
        </ol>
        {invited && link && <CopyText text={link} label={t.invite} labels={t} />}
        {crew.full && <Notice tone="bad">{t.full}</Notice>}
      </section>

      {crew.goals && crew.goals.length > 0 && (
        <section data-no-i18n className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
          <h2 className="text-xl font-bold tracking-tight text-ink">{t.goals}</h2>
          <ul className="mt-3 divide-y divide-line text-sm">
            {crew.goals.map((g) => (
              <li key={g.goal} className="flex items-center justify-between gap-3 py-2.5">
                <div className="text-ink">
                  {t[g.goal] ?? g.goal}
                  {g.holders !== undefined && <p className="text-xs text-muted">
                    {t.held} {format(t.holders, crew.members, Math.min(g.holders, 3))}
                  </p>}
                  {g.open !== undefined && <p className="text-xs text-muted">{g.open < 2 ? t.unavailable : <>
                    {t.minimum} {g.target === 2 ? t.thirds : t.half}
                    {!!g.split?.length && <> · {format(t.split, g.split.join('% / ') + '%')} {g.balanced === false && t.limit}</>}
                  </>}</p>}
                  {g.previous !== undefined && g.previous < 3 && <p className="text-xs text-muted">{t.previous}</p>}
                  {g.bonus && <p className="text-xs text-muted">{g.goal === 'recruit' ? t.welcome : t.retained} · {g.bonus.done}/3 · +{g.bonus.rays} Rays</p>}
                </div>
                <span className="text-right text-muted">{g.met ? t.complete : crew.members < 3 && g.goal !== 'recruit'
                  ? t.needs : format(t[goalUnits[g.goal] ?? 'count'], g.done, g.target)} · {g.rays} Rays</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      <WalletDownload />
    </div>
  )
}
