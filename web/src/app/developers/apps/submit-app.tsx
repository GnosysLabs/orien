'use client'

import { useCallback, useEffect, useState } from 'react'
import { ago, ask, MarketError } from '@/lib/market'
import { useMe } from '@/lib/useMe'
import { openSignIn } from '@/components/market/SignInDialog'
import { Apply, useDeveloper } from './apply'

type Finding = { file?: string; severity?: string; issue?: string }
type Mine = {
  id: number
  app: string
  name: string
  version: string
  status: string
  note: string | null
  created: number
  decided: number | null
  review: { summary?: string; findings?: Finding[] } | null
}
type Listed = {
  id: string
  name: string
  version: string
  description: string
  category: string
  icon: string
  developer: { id: number } | null
}

const STATUS: Record<string, { label: string; tone: string }> = {
  'needs-source': {
    label: 'Waiting for its source code',
    tone: 'border-amber-400/40 bg-amber-400/10',
  },
  reviewing: { label: 'In review', tone: 'border-line bg-raised' },
  waiting: { label: 'In review', tone: 'border-line bg-raised' },
  approved: { label: 'Approved', tone: 'border-go/40 bg-go/10' },
  rejected: { label: 'Not approved', tone: 'border-stop/40 bg-stop/10' },
}

const CATEGORY: Record<string, string> = {
  games: 'Games',
  entertainment: 'Entertainment',
  tools: 'Tools',
  finance: 'Finance',
  social: 'Social',
  education: 'Education',
}

/** Sends a zip as the request's body. */
async function upload<T>(path: string, file: File): Promise<T> {
  const response = await fetch(`/api/market${path}`, {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/zip' },
    body: file,
  })
  const data = await response.json().catch(() => ({}))
  if (!response.ok) throw new MarketError(data.error ?? 'Orien Network is not answering right now. Try again in a moment.', response.status)
  return data as T
}

function Heading({ children, sub }: { children: React.ReactNode; sub?: React.ReactNode }) {
  return (
    <div className="space-y-1.5">
      <h2 className="text-xl font-semibold text-ink">{children}</h2>
      {sub && <p className="text-sm leading-relaxed text-muted">{sub}</p>}
    </div>
  )
}

type Tab = 'submit' | 'yours' | 'rules'
const TABS: { id: Tab; label: string }[] = [
  { id: 'submit', label: 'Submit' },
  { id: 'yours', label: 'Your apps' },
  { id: 'rules', label: 'Rules' },
]

/** The submit page's tabs: the upload, the developer's apps and submissions, and the rules (given as children). */
export function SubmitApp({ children: rules }: { children: React.ReactNode }) {
  const [tab, setTab] = useState<Tab>('submit')
  useEffect(() => {
    const fromHash = () => {
      const hash = location.hash.slice(1)
      if (hash === 'rules' || hash === 'yours' || hash === 'submit') setTab(hash)
    }
    fromHash()
    window.addEventListener('hashchange', fromHash)
    return () => window.removeEventListener('hashchange', fromHash)
  }, [])
  const pick = (id: Tab) => {
    setTab(id)
    history.replaceState(null, '', id === 'submit' ? location.pathname : `#${id}`)
  }
  return (
    <div className="space-y-10">
      <div role="tablist" aria-label="Submit an app" className="flex w-fit rounded-xl border border-line bg-surface p-1">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => pick(t.id)}
            className={`h-10 rounded-lg px-5 text-sm font-semibold transition ${tab === t.id ? 'bg-raised text-ink' : 'text-muted hover:text-ink'}`}
          >
            {t.label}
          </button>
        ))}
      </div>
      {tab === 'rules' ? rules : <Signed tab={tab} onRules={() => pick('rules')} onYours={() => pick('yours')} />}
    </div>
  )
}

function Signed({ tab, onRules, onYours }: { tab: Tab; onRules: () => void; onYours: () => void }) {
  const { account } = useMe()
  const developer = useDeveloper(!!account)
  const [app, setApp] = useState<File | null>(null)
  const [agreed, setAgreed] = useState(false)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const [sent, setSent] = useState('')
  const [mine, setMine] = useState<Mine[] | null>(null)
  const [live, setLive] = useState<Listed[] | null>(null)

  const load = useCallback(() => {
    ask<{ submissions: Mine[] }>('/apps/submissions').then(
      (found) => setMine(found.submissions),
      () => setMine([]),
    )
    ask<{ apps: Listed[] }>('/apps').then(
      (found) => setLive(found.apps),
      () => setLive([]),
    )
  }, [])
  useEffect(() => {
    if (account) load()
  }, [account, load])

  const submit = async () => {
    if (!app || !agreed) return
    setBusy(true)
    setProblem('')
    setSent('')
    try {
      const made = await upload<{ id: number; name: string; version: string }>('/apps/submissions', app)
      setSent(`${made.name} ${made.version} is in for review. Its decision shows in Your apps.`)
      setApp(null)
      setAgreed(false)
      load()
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
    setBusy(false)
  }

  if (account === undefined) return <p className="text-sm text-muted">One moment…</p>
  if (account === null) {
    return (
      <div className="space-y-5 rounded-2xl border border-line bg-surface p-7">
        <p className="text-sm leading-relaxed text-ink">Sign in with Orien Network to submit an app, follow its review and manage your apps.</p>
        <p className="text-sm leading-relaxed text-muted">The rules for apps are open to everyone in the Rules tab.</p>
        <button
          type="button"
          onClick={openSignIn}
          className="h-11 rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
        >
          Sign in
        </button>
      </div>
    )
  }

  const yours = (live ?? []).filter((a) => a.developer?.id === account.id)

  if (tab === 'submit' && developer.state === null) return <p className="text-sm text-muted">One moment…</p>
  if (tab === 'submit' && developer.state && developer.state.developer.status !== 'approved')
    return <Apply state={developer.state} reload={developer.reload} onRules={onRules} />

  if (tab === 'submit')
    return (
      <div className="space-y-14">
        <section className="space-y-5">
          <Heading sub="A new app or a new version of one of yours: the zip's orien-app.json says which.">Send an app for review</Heading>
          <div className="space-y-7 rounded-2xl border border-line bg-surface p-7">
            <label className="block">
              <span className="block text-sm font-semibold text-ink">Your app</span>
              <span className="mt-1.5 block text-sm leading-relaxed text-muted">
                One zip with the app at its top. Built from other code? Add that code in a folder named <code>source</code>.
              </span>
              <input
                type="file"
                accept=".zip,application/zip"
                onChange={(e) => setApp(e.target.files?.[0] ?? null)}
                className="mt-4 block w-full text-sm text-muted file:mr-4 file:h-10 file:cursor-pointer file:rounded-xl file:border file:border-line file:bg-raised file:px-4 file:text-sm file:font-semibold file:text-ink"
              />
            </label>
            <label className="flex cursor-pointer items-start gap-3">
              <input
                type="checkbox"
                checked={agreed}
                onChange={(e) => setAgreed(e.target.checked)}
                className="mt-0.5 h-4 w-4 flex-none accent-current"
              />
              <span className="text-sm leading-relaxed text-ink">
                My app follows the{' '}
                <button type="button" onClick={onRules} className="font-semibold underline underline-offset-2">
                  rules for apps
                </button>
                .
              </span>
            </label>
            {problem && (
              <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">
                {problem}
              </p>
            )}
            {sent && (
              <div
                role="status"
                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-go/40 bg-go/10 px-4 py-3 text-sm text-ink"
              >
                {sent}
                <button
                  type="button"
                  onClick={onYours}
                  className="h-9 rounded-lg border border-line bg-surface px-3.5 text-xs font-semibold text-ink hover:bg-raised"
                >
                  Open Your apps
                </button>
              </div>
            )}
            <button
              type="button"
              onClick={submit}
              disabled={!app || !agreed || busy}
              className="h-11 rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90 disabled:opacity-40"
            >
              {busy ? 'Sending…' : 'Submit for review'}
            </button>
          </div>
        </section>
      </div>
    )

  return (
    <div className="space-y-14">
      {
        <section className="space-y-5">
          <Heading sub="To update one, send a new version with a higher version number in Submit. It's reviewed like the first.">In Discover</Heading>
          {live === null && <p className="text-sm text-muted">One moment…</p>}
          {live && yours.length === 0 && (
            <p className="rounded-2xl border border-dashed border-line px-6 py-8 text-center text-sm text-muted">
              None of your apps is in Discover yet.
            </p>
          )}
          <ul className="grid gap-4 sm:grid-cols-2">
            {yours.map((a) => (
              <li key={a.id} className="flex items-center gap-4 rounded-2xl border border-line bg-surface p-5">
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img src={a.icon} alt="" className="h-14 w-14 flex-none rounded-xl border border-line object-cover" />
                <div className="min-w-0">
                  <p className="truncate text-sm font-semibold text-ink">{a.name}</p>
                  <p className="truncate text-xs text-muted">
                    {a.version} · {CATEGORY[a.category] ?? 'No category'}
                  </p>
                </div>
              </li>
            ))}
          </ul>
        </section>
      }

      <section className="space-y-5">
        <Heading>Submissions</Heading>
        {mine === null && <p className="text-sm text-muted">One moment…</p>}
        {mine && mine.length === 0 && (
          <p className="rounded-2xl border border-dashed border-line px-6 py-8 text-center text-sm text-muted">
            Nothing sent yet. Your submissions and their decisions show here.
          </p>
        )}
        {mine && mine.length > 0 && (
          <ul className="space-y-3">
            {mine.map((s) => {
              const status = STATUS[s.status] ?? {
                label: s.status,
                tone: 'border-line bg-raised',
              }
              return (
                <li key={s.id} className="space-y-3 rounded-2xl border border-line bg-surface p-5">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <p className="text-sm font-semibold text-ink">
                      {s.name}{' '}
                      <span className="font-normal text-muted">
                        {s.version} · sent {ago(s.created)}
                      </span>
                    </p>
                    <span className={`rounded-full border px-3 py-1 text-xs font-semibold text-ink ${status.tone}`}>{status.label}</span>
                  </div>
                  {s.status === 'approved' && <p className="text-sm text-muted">It’s in Discover in Orien Wallet.</p>}
                  {s.note && <p className="text-sm leading-relaxed text-ink">Why: {s.note}</p>}
                  {s.status === 'rejected' && s.review?.findings && s.review.findings.length > 0 && (
                    <ul className="space-y-1.5 border-t border-line pt-3 text-sm text-muted">
                      {s.review.findings.map((f, i) => (
                        <li key={i}>
                          <span className="font-mono text-xs">{f.file}</span> {f.issue}
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              )
            })}
          </ul>
        )}
      </section>
    </div>
  )
}
