'use client'

import { useState, type FormEvent } from 'react'
import { call, count, usePoll } from '../admin-client'

type Settings = { on: boolean; goal: number; reward: number; min_lamports: number }
type Goal = {
  settings: Settings
  changed: { by: string; at: number } | null
  today: { count: number; goal: number; reward: number; met: boolean; claims: number; rays: number; streak: number }
  waiting: number
  days: { day: string; count: number; goal: number; reward: number; met: boolean; claims: number; rays: number }[]
  skipped: { at: number; orn: string; sol: string; why: string }[]
}
/** The form as it is typed. */
type Form = { on: boolean; goal: string; reward: string; sol: string }

const QUICK = [3, 5, 10, 25]
/** Days shown before "Show all". */
const FEW = 7
const field = 'num h-10 rounded-xl border bg-bg px-3 text-sm text-ink focus:outline-2 focus:outline-pearl'

const when = (seconds: number) => new Date(seconds * 1000).toLocaleString('en', { dateStyle: 'medium', timeStyle: 'short' })
const date = (day: string) => new Date(`${day}T00:00:00Z`).toLocaleDateString('en', { dateStyle: 'medium', timeZone: 'UTC' })
const many = (n: number, one: string, more: string) => `${count(n)} ${n === 1 ? one : more}`

/** A whole number from `min` to `max` as typed, else null. */
function whole(text: string, min: number, max: number) {
  const n = /^\d{1,6}$/.test(text.trim()) ? Number(text) : NaN
  return n >= min && n <= max ? n : null
}

/** Typed SOL as lamports, digit by digit so nothing is rounded; null when it isn't 0.01 to 100 SOL. */
function lamports(text: string) {
  const parts = /^(\d{0,6})(?:\.(\d{0,9}))?$/.exec(text.trim())
  if (!parts || !/\d/.test(text)) return null
  const n = Number(parts[1] + (parts[2] ?? '').padEnd(9, '0'))
  return n >= 10_000_000 && n <= 100_000_000_000 ? n : null
}

/** Lamports as SOL in full: 50000000 → "0.05". */
function sol(units: number) {
  const digits = String(units).padStart(10, '0')
  return `${digits.slice(0, -9)}.${digits.slice(-9)}`.replace(/\.?0+$/, '')
}

const typed = (s: Settings): Form => ({ on: s.on, goal: String(s.goal), reward: String(s.reward), sol: sol(s.min_lamports) })

/** Trades today, the Exchange's daily goal: its settings, today so far, the last days and the trades that didn't count. */
export function TradesGoal() {
  const { data, error } = usePoll<Goal>('/trades-goal', 30_000)
  // Only what was changed here: a refresh never touches it, and the rest follows the server.
  const [edits, setEdits] = useState<Partial<Form>>({})
  // What was just saved, shown until the server has answered with it.
  const [saved, setSaved] = useState<{ settings: Settings; over: Goal | null } | null>(null)
  const [busy, setBusy] = useState(false)
  const [refused, setRefused] = useState('')
  const [all, setAll] = useState(false)

  const current = saved && saved.over === data ? saved.settings : data?.settings
  const form = current && { ...typed(current), ...edits }
  const goal = form ? whole(form.goal, 1, 50) : null
  const reward = form ? whole(form.reward, 1, 500) : null
  const min = form ? lamports(form.sol) : null
  const wrong = goal === null || reward === null || min === null
  const changed = !!form && !!current && (wrong || form.on !== current.on || goal !== current.goal || reward !== current.reward || min !== current.min_lamports)

  function edit(change: Partial<Form>) {
    setEdits((was) => ({ ...was, ...change }))
    setSaved((was) => (was && was.over === data ? was : null))
    setRefused('')
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!form || !changed || busy || goal === null || reward === null || min === null) return
    const settings = { on: form.on, goal, reward, min_lamports: min }
    setBusy(true)
    setRefused('')
    try {
      await call('/trades-goal', 'POST', settings)
      setSaved({ settings, over: data })
      setEdits({})
    } catch (e) {
      // The browser's own words for no connection ("Failed to fetch") help nobody.
      setRefused(e instanceof TypeError ? 'the server could not be reached. Check your connection and try again.' : (e as Error).message)
    }
    setBusy(false)
  }

  return (
    <section className="grid gap-3" aria-labelledby="trades-goal">
      <div>
        <h2 id="trades-goal" className="font-semibold text-ink">Trades today</h2>
        <p className="mt-1 text-sm text-muted">The daily goal on the wallet’s Exchange page. When enough trades finish in a day, every member with a verified wallet can claim Rays. Each day ends at midnight UTC.</p>
      </div>

      {error && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{error}</p>}
      {!data && !error && <p className="text-sm text-muted">Loading the daily goal…</p>}

      {form && (
        <form onSubmit={save} noValidate className="rounded-2xl border border-line bg-surface p-5">
          <fieldset disabled={busy} className="grid min-w-0 gap-5">
            <div className="flex items-start justify-between gap-4">
              <div>
                <p id="goal-on" className="font-semibold text-ink">Show the daily goal</p>
                <p id="goal-on-note" className="mt-1 text-sm text-muted">Turning it off hides the bar for everyone within a minute, with no app update. Rays already won today can still be claimed.</p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={form.on}
                aria-labelledby="goal-on"
                aria-describedby="goal-on-note"
                onClick={() => edit({ on: !form.on })}
                className={`relative h-7 w-12 shrink-0 rounded-full transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-pearl ${form.on ? 'bg-go-deep' : 'bg-line'}`}
              >
                <span className={`absolute left-1 top-1 h-5 w-5 rounded-full bg-ink transition-transform ${form.on ? 'translate-x-5' : ''}`} />
              </button>
            </div>

            <div className="grid gap-5 border-t border-line pt-5 md:grid-cols-3">
              <Amount id="goal-trades" label="Trades to reach" unit="trades" value={form.goal} onChange={(value) => edit({ goal: value })} wrong={goal === null && 'Type a whole number from 1 to 50.'}>
                <div className="flex flex-wrap gap-2">
                  {QUICK.map((n) => (
                    <button
                      key={n}
                      type="button"
                      aria-label={`${n} trades`}
                      aria-pressed={goal === n}
                      onClick={() => edit({ goal: String(n) })}
                      className={`num h-9 min-w-11 rounded-full border px-3 text-sm font-semibold transition ${goal === n ? 'border-pearl/60 bg-raised text-ink' : 'border-line text-muted hover:text-ink'}`}
                    >
                      {n}
                    </button>
                  ))}
                </div>
              </Amount>
              <Amount id="goal-reward" label="Reward for each person" unit="Rays" value={form.reward} onChange={(value) => edit({ reward: value })} wrong={reward === null && 'Type a whole number from 1 to 500.'} />
              <Amount id="goal-min" label="Smallest trade that counts" unit="SOL" decimal value={form.sol} onChange={(value) => edit({ sol: value })} wrong={min === null && 'Type an amount from 0.01 to 100, such as 0.05.'} />
            </div>

            <div className="grid gap-3 border-t border-line pt-5">
              <p className="text-sm text-muted">Changes apply right away. If today’s goal has already been met, it stays met, with the reward it was met with.</p>
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                <button type="submit" disabled={!changed || wrong} className="min-h-10 rounded-xl bg-ink px-6 text-sm font-semibold text-bg disabled:opacity-40">
                  {busy ? 'Saving…' : 'Save'}
                </button>
                <p role="status" className={`text-sm ${changed ? 'text-warn' : 'text-go'}`}>
                  {busy ? '' : changed ? (wrong ? 'Fix the number in red to save.' : 'Not saved yet.') : saved ? 'Saved. Wallets pick it up within a minute.' : ''}
                </p>
              </div>
              {refused && <p role="alert" className="rounded-xl border border-stop/40 p-3 text-sm text-stop">{`Not saved: ${refused}`}</p>}
              {data?.changed && (
                <p className="text-xs text-muted">
                  <span>{`Last changed ${when(data.changed.at)} by`}</span> <span data-no-i18n>{data.changed.by}</span>
                </p>
              )}
            </div>
          </fieldset>
        </form>
      )}

      {data && (
        <div className="grid gap-4 rounded-2xl border border-line bg-surface p-5">
          <div className="grid grid-cols-2 gap-x-3 gap-y-4 sm:grid-cols-3">
            <Fact label="Trades counted today">{`${count(data.today.count)} of ${count(data.today.goal)}`}</Fact>
            <Fact label="Today’s goal"><span className={data.today.met ? 'text-go' : ''}>{data.today.met ? 'Met' : 'Not met yet'}</span></Fact>
            <Fact label="Reward today">{`${count(data.today.reward)} Rays each`}</Fact>
            <Fact label="Claimed today">{many(data.today.claims, 'person', 'people')}</Fact>
            <Fact label="Rays given today">{many(data.today.rays, 'Ray', 'Rays')}</Fact>
            <Fact label="Streak">{data.today.streak === 0 ? 'None yet' : data.today.streak === 1 ? '1 day' : `${count(data.today.streak)} days in a row`}</Fact>
          </div>
          <p className="text-sm text-muted">
            {data.waiting === 0
              ? 'No finished trades are waiting to be checked.'
              : `${many(data.waiting, 'finished trade is', 'finished trades are')} still being checked. A trade counts once its coins have really moved.`}
          </p>
        </div>
      )}

      {data && (
        <div className="rounded-2xl border border-line bg-surface p-5">
          <h3 className="text-sm font-semibold text-ink">Last days</h3>
          {data.days.length === 0 && <p className="mt-2 text-sm text-muted">No day has ended yet.</p>}
          {data.days.length > 0 && (
            <ul className="mt-2 divide-y divide-line/50 text-sm">
              {data.days.slice(0, all ? undefined : FEW).map((d) => (
                <li key={d.day} className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5 py-2">
                  <span className="w-28 text-ink">{date(d.day)}</span>
                  <span className={`w-16 font-semibold ${d.met ? 'text-go' : 'text-muted'}`}>{d.met ? 'Met' : 'Not met'}</span>
                  <span className="text-muted">{`${count(d.count)} of ${many(d.goal, 'trade', 'trades')}`}</span>
                  {d.met && <span className="text-muted sm:ml-auto">{`${many(d.claims, 'person', 'people')} claimed ${many(d.rays, 'Ray', 'Rays')}`}</span>}
                </li>
              ))}
            </ul>
          )}
          {data.days.length > FEW && (
            <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className="mt-2 text-sm font-semibold text-pearl hover:underline">
              {all ? 'Show fewer' : `Show all ${data.days.length} days`}
            </button>
          )}
        </div>
      )}

      {data && (
        <div className="rounded-2xl border border-line bg-surface p-5">
          <h3 className="text-sm font-semibold text-ink">Trades that didn’t count</h3>
          {data.skipped.length === 0 && <p className="mt-2 text-sm text-muted">None lately.</p>}
          {data.skipped.length > 0 && (
            <ul className="mt-2 divide-y divide-line/50 text-sm">
              {data.skipped.map((s, i) => (
                <li key={`${s.at}-${i}`} className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5 py-2">
                  <span className="text-ink first-letter:uppercase">{s.why}</span>
                  <span className="text-xs text-muted">{`${s.orn} ORN for ${s.sol} SOL · ${when(s.at)}`}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </section>
  )
}

/** A number typed with its unit beside it, and what is wrong with it below. */
function Amount({
  id,
  label,
  unit,
  value,
  onChange,
  wrong,
  decimal,
  children,
}: {
  id: string
  label: string
  unit: string
  value: string
  onChange: (value: string) => void
  wrong: string | false
  decimal?: boolean
  children?: React.ReactNode
}) {
  return (
    <div className="grid content-start gap-2">
      <label htmlFor={id} className="text-sm text-ink">{label}</label>
      <div className="flex items-center gap-2">
        <input
          id={id}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          inputMode={decimal ? 'decimal' : 'numeric'}
          autoComplete="off"
          aria-invalid={!!wrong}
          aria-describedby={wrong ? `${id}-wrong` : undefined}
          className={`${field} w-28 ${wrong ? 'border-stop' : 'border-line'}`}
        />
        <span className="text-sm text-muted">{unit}</span>
      </div>
      {wrong && <p id={`${id}-wrong`} className="text-sm text-stop">{wrong}</p>}
      {children}
    </div>
  )
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return <div><p className="text-sm text-muted">{label}</p><b>{children}</b></div>
}
