'use client'

import { useCallback, useEffect, useState } from 'react'
import { ago, ask, MarketError } from '@/lib/market'
import { useMe } from '@/lib/useMe'
import { openSignIn } from '@/components/market/SignInDialog'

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

const STATUS: Record<string, string> = {
  'needs-source': 'Waiting for its source code',
  reviewing: 'Being reviewed',
  waiting: 'Being reviewed',
  approved: 'Approved: it’s in Discover',
  rejected: 'Not approved',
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

export function SubmitApp() {
  const { account } = useMe()
  const [app, setApp] = useState<File | null>(null)
  const [source, setSource] = useState<File | null>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const [sent, setSent] = useState('')
  const [mine, setMine] = useState<Mine[] | null>(null)

  const load = useCallback(() => {
    ask<{ submissions: Mine[] }>('/apps/submissions').then(
      (found) => setMine(found.submissions),
      () => setMine([]),
    )
  }, [])
  useEffect(() => {
    if (account) load()
  }, [account, load])

  const submit = async () => {
    if (!app || !source) return
    setBusy(true)
    setProblem('')
    setSent('')
    try {
      const made = await upload<{ id: number; name: string; version: string }>('/apps/submissions', app)
      await upload(`/apps/submissions/${made.id}/source`, source)
      setSent(`${made.name} ${made.version} is in for review. You’ll see the decision here.`)
      setApp(null)
      setSource(null)
      load()
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
    setBusy(false)
  }

  return (
    <section className="mt-12 space-y-5">
      <h2 className="text-xl font-semibold text-ink">Submit an app</h2>
      {account === undefined && <p className="text-sm text-muted">One moment…</p>}
      {account === null && (
        <div className="space-y-4 rounded-2xl border border-line bg-surface p-6">
          <p className="text-sm leading-relaxed text-ink">Sign in with Orien Network to submit an app and follow its review.</p>
          <button
            type="button"
            onClick={openSignIn}
            className="h-11 rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90"
          >
            Sign in
          </button>
        </div>
      )}
      {account && (
        <div className="space-y-5 rounded-2xl border border-line bg-surface p-6">
          <label className="block space-y-2">
            <span className="text-sm font-semibold text-ink">Your app (zip)</span>
            <input
              type="file"
              accept=".zip,application/zip"
              onChange={(e) => setApp(e.target.files?.[0] ?? null)}
              className="block w-full text-sm text-muted file:mr-4 file:h-10 file:rounded-xl file:border file:border-line file:bg-raised file:px-4 file:text-sm file:font-semibold file:text-ink"
            />
          </label>
          <label className="block space-y-2">
            <span className="text-sm font-semibold text-ink">Its source code (zip, kept private)</span>
            <input
              type="file"
              accept=".zip,application/zip"
              onChange={(e) => setSource(e.target.files?.[0] ?? null)}
              className="block w-full text-sm text-muted file:mr-4 file:h-10 file:rounded-xl file:border file:border-line file:bg-raised file:px-4 file:text-sm file:font-semibold file:text-ink"
            />
          </label>
          {problem && <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">{problem}</p>}
          {sent && <p role="status" className="rounded-xl border border-go/40 bg-go/10 px-4 py-3 text-sm text-ink">{sent}</p>}
          <button
            type="button"
            onClick={submit}
            disabled={!app || !source || busy}
            className="h-11 rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90 disabled:opacity-40"
          >
            {busy ? 'Sending…' : 'Submit for review'}
          </button>
        </div>
      )}
      {account && mine && mine.length > 0 && (
        <div className="space-y-3">
          <h3 className="text-base font-semibold text-ink">Your submissions</h3>
          <ul className="space-y-3">
            {mine.map((s) => (
              <li key={s.id} className="space-y-2 rounded-2xl border border-line bg-surface p-5">
                <p className="text-sm font-semibold text-ink">
                  {s.name} <span className="font-normal text-muted">{s.version} · sent {ago(s.created)}</span>
                </p>
                <p className="text-sm text-ink">{STATUS[s.status] ?? s.status}</p>
                {s.note && <p className="text-sm text-ink">Why: {s.note}</p>}
                {s.status === 'rejected' && s.review?.findings && s.review.findings.length > 0 && (
                  <ul className="space-y-1 text-sm text-muted">
                    {s.review.findings.map((f, i) => (
                      <li key={i}>
                        <span className="font-mono text-xs">{f.file}</span> {f.issue}
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  )
}
