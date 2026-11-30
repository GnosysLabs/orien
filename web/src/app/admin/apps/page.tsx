'use client'

import { useState } from 'react'
import { ago } from '@/lib/market'
import { Action, call, count, usePoll } from '../admin-client'

type Finding = { file?: string; severity?: string; issue?: string }
type Review = { verdict?: string; summary?: string; payments?: string; data?: string; findings?: Finding[]; raw?: string }
type Submission = {
  id: number
  app: string
  name: string
  version: string
  description: string
  status: string
  review: Review | null
  note: string | null
  created: number
  decided: number | null
  manifest: { about?: string; servers?: string[]; permissions?: string[] }
  developer: { id: number; name: string | null }
}
type LiveApp = { id: string; name: string; description: string; version: string; live: boolean; updated: number; owner: number | null; category: string }

// Discover's categories, as the Market server lists them (apps.rs).
const CATEGORIES: [string, string][] = [
  ['', 'None (All only)'],
  ['games', 'Games'],
  ['entertainment', 'Entertainment'],
  ['tools', 'Tools'],
  ['finance', 'Finance'],
  ['social', 'Social'],
  ['education', 'Education'],
]

function CategoryPick({ app, reload }: { app: LiveApp; reload: () => void }) {
  return (
    <select
      aria-label={`${app.name}'s category`}
      className="rounded-lg border border-line bg-raised px-2.5 py-1.5 text-xs text-ink"
      value={app.category ?? ''}
      onChange={async (e) => {
        await call(`/apps/${app.id}/category`, 'POST', { category: e.target.value }).catch(() => {})
        reload()
      }}
    >
      {CATEGORIES.map(([id, name]) => (
        <option key={id} value={id}>
          {name}
        </option>
      ))}
    </select>
  )
}
type AppReport = { id: number; app: string; account: number | null; reason: string; created: number; done: number | null }

const VERDICT: Record<string, { label: string; tone: string }> = {
  clean: { label: 'AI: clean', tone: 'border-go/40 bg-go/10 text-ink' },
  concerns: { label: 'AI: concerns', tone: 'border-amber-400/40 bg-amber-400/10 text-ink' },
  reject: { label: 'AI: reject', tone: 'border-stop/40 bg-stop/10 text-ink' },
  unreviewed: { label: 'No AI review', tone: 'border-line bg-raised text-muted' },
}

const STATUS: Record<string, string> = {
  reviewing: 'AI is reviewing',
  waiting: 'Waiting for you',
  approved: 'Approved',
  rejected: 'Rejected',
}

/** A decided submission: one line, which opens to the whole report. */
function DecidedRow({ s, reload }: { s: Submission; reload: () => void }) {
  const [open, setOpen] = useState(false)
  if (open) {
    return (
      <li className="space-y-2">
        <ul>
          <SubmissionCard s={s} reload={reload} />
        </ul>
        <button type="button" onClick={() => setOpen(false)} className="h-8 rounded-lg border border-line px-3 text-xs font-semibold text-ink hover:bg-raised">
          Hide the report
        </button>
      </li>
    )
  }
  const approved = s.status === 'approved'
  return (
    <li className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-line bg-bg px-5 py-3.5">
      <div className="min-w-0">
        <p className="truncate text-sm font-semibold text-ink">
          {s.name} <span className="font-normal text-muted">{s.version}</span>
        </p>
        <p className="truncate text-xs text-muted">
          by {s.developer.name ?? `account ${s.developer.id}`} · {STATUS[s.status] ?? s.status}
          {s.decided ? ` ${ago(s.decided)}` : ''}
        </p>
      </div>
      <div className="flex flex-none items-center gap-2">
        <span className={`rounded-full border px-3 py-1 text-xs font-semibold ${approved ? 'border-go/40 bg-go/10 text-ink' : 'border-stop/40 bg-stop/10 text-ink'}`}>
          {approved ? 'Approved' : 'Rejected'}
        </span>
        <button type="button" onClick={() => setOpen(true)} className="h-8 rounded-lg border border-line px-3 text-xs font-semibold text-ink hover:bg-raised">
          Show the report
        </button>
      </div>
    </li>
  )
}

function SubmissionCard({ s, reload }: { s: Submission; reload: () => void }) {
  const verdict = VERDICT[s.review?.verdict ?? ''] ?? null
  const findings = s.review?.findings ?? []
  return (
    <li className="space-y-4 rounded-xl border border-line bg-bg p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="text-lg font-semibold text-ink">
            {s.name} <span className="text-sm font-normal text-muted">{s.version} · {s.app}</span>
          </p>
          <p className="mt-1 text-sm text-muted">{s.description}</p>
          <p className="mt-1 text-xs text-muted">
            by {s.developer.name ?? `account ${s.developer.id}`} · sent {ago(s.created)} · {STATUS[s.status] ?? s.status}
          </p>
        </div>
        {verdict && <span className={`rounded-full border px-3 py-1 text-xs font-semibold ${verdict.tone}`}>{verdict.label}</span>}
      </div>
      {s.review?.summary && <p className="text-sm leading-relaxed text-ink">{s.review.summary}</p>}
      <div className="grid gap-3 text-sm sm:grid-cols-2">
        <div className="rounded-lg border border-line p-3">
          <p className="mb-1 text-xs font-semibold text-muted">Payments</p>
          <p className="text-ink">{s.review?.payments ?? '—'}</p>
        </div>
        <div className="rounded-lg border border-line p-3">
          <p className="mb-1 text-xs font-semibold text-muted">Data it sends</p>
          <p className="text-ink">{s.review?.data ?? '—'}</p>
        </div>
        <div className="rounded-lg border border-line p-3">
          <p className="mb-1 text-xs font-semibold text-muted">It can ask for</p>
          <p className="text-ink">{(s.manifest.permissions ?? []).join(', ') || 'nothing'}</p>
        </div>
        <div className="rounded-lg border border-line p-3">
          <p className="mb-1 text-xs font-semibold text-muted">It talks to</p>
          <p className="break-all text-ink">{(s.manifest.servers ?? []).join(', ') || 'no servers'}</p>
        </div>
      </div>
      {findings.length > 0 && (
        <ul className="space-y-2">
          {findings.map((f, i) => (
            <li key={i} className="rounded-lg border border-line p-3 text-sm">
              <span className={`mr-2 text-xs font-semibold ${f.severity === 'high' ? 'text-stop' : 'text-muted'}`}>{f.severity ?? ''}</span>
              <span className="font-mono text-xs text-muted">{f.file}</span>
              <p className="mt-1 text-ink">{f.issue}</p>
            </li>
          ))}
        </ul>
      )}
      {s.note && <p className="text-sm text-muted">Your note: {s.note}</p>}
      <div className="flex flex-wrap items-center gap-2">
        <a className="h-8 rounded-lg border border-line px-3 text-xs font-semibold leading-8 text-ink hover:bg-raised" href={`/api/admin/app-submissions/${s.id}/package.zip`}>
          Download the app
        </a>
        <a className="h-8 rounded-lg border border-line px-3 text-xs font-semibold leading-8 text-ink hover:bg-raised" href={`/api/admin/app-submissions/${s.id}/source.zip`}>
          Download the source
        </a>
        {s.status === 'waiting' && (
          <>
            <Action label="Approve" sure={`Put ${s.name} ${s.version} in Discover for everyone?`} path={`/app-submissions/${s.id}/approve`} onDone={reload} />
            <Action label="Reject" ask={`Why? ${s.developer.name ?? 'The developer'} sees this, so they can fix it.`} path={`/app-submissions/${s.id}/reject`} onDone={reload} danger />
          </>
        )}
      </div>
    </li>
  )
}

export default function AdminAppsPage() {
  const subs = usePoll<{ submissions: Submission[] }>('/app-submissions', 20_000)
  const apps = usePoll<{ apps: LiveApp[]; reports: AppReport[] }>('/apps', 30_000)
  const reload = () => {
    void subs.reload()
    void apps.reload()
  }
  const waiting = (subs.data?.submissions ?? []).filter((s) => s.status === 'waiting' || s.status === 'reviewing')
  const decided = (subs.data?.submissions ?? []).filter((s) => s.status === 'approved' || s.status === 'rejected')
  const reports = (apps.data?.reports ?? []).filter((r) => r.done === null)
  return (
    <div className="mx-auto flex max-w-[1200px] flex-col gap-8 pb-16 pt-10">
      <header>
        <h1 className="text-2xl font-bold tracking-tight text-ink">Apps</h1>
        <p className="mt-1 text-xs text-muted">
          Mini apps for Orien Wallet. A version reaches Discover only when you approve it.
        </p>
      </header>
      {(subs.error || apps.error) && <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-2 text-sm text-ink">{subs.error || apps.error}</p>}

      <section className="space-y-3">
        <h2 className="text-lg font-semibold text-ink">Waiting for you {waiting.length > 0 && <span className="text-muted">({count(waiting.length)})</span>}</h2>
        {subs.data && waiting.length === 0 && <p className="text-sm text-muted">Nothing waiting. New submissions also show in Discord.</p>}
        <ul className="space-y-4">{waiting.map((s) => <SubmissionCard key={s.id} s={s} reload={reload} />)}</ul>
      </section>

      {reports.length > 0 && (
        <section className="space-y-3">
          <h2 className="text-lg font-semibold text-ink">Reports about apps</h2>
          <ul className="space-y-3">
            {reports.map((r) => (
              <li key={r.id} className="flex flex-wrap items-start justify-between gap-3 rounded-xl border border-line bg-bg p-4">
                <div className="min-w-0">
                  <p className="text-sm font-semibold text-ink">{r.app} <span className="font-normal text-muted">· {ago(r.created)}</span></p>
                  <p className="mt-1 whitespace-pre-line text-sm text-ink">{r.reason}</p>
                </div>
                <div className="flex gap-2">
                  <Action label="Pull the app" sure={`Take ${r.app} out of Discover now?`} path={`/apps/${r.app}/pull`} onDone={reload} danger />
                  <Action label="Done" path={`/mini-app-reports/${r.id}/done`} onDone={reload} />
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section className="space-y-3">
        <h2 className="text-lg font-semibold text-ink">In Discover</h2>
        {apps.data && apps.data.apps.length === 0 && <p className="text-sm text-muted">No apps yet.</p>}
        <ul className="grid gap-3 sm:grid-cols-2">
          {(apps.data?.apps ?? []).map((a) => (
            <li key={a.id} className="flex items-center justify-between gap-3 rounded-xl border border-line bg-bg p-4">
              <div className="min-w-0">
                <p className="truncate text-sm font-semibold text-ink">{a.name} <span className="font-normal text-muted">{a.version}</span></p>
                <p className="truncate text-xs text-muted">{a.live ? `Live · updated ${ago(a.updated)}` : 'Pulled'}</p>
              </div>
              <div className="flex flex-none items-center gap-2">
                <CategoryPick app={a} reload={reload} />
                {a.live && <Action label="Pull" sure={`Take ${a.name} out of Discover now? People who added it keep their copy.`} path={`/apps/${a.id}/pull`} onDone={reload} danger />}
              </div>
            </li>
          ))}
        </ul>
      </section>

      {decided.length > 0 && (
        <section className="space-y-3">
          <h2 className="text-lg font-semibold text-ink">Decided</h2>
          <ul className="space-y-3">{decided.map((s) => <DecidedRow key={s.id} s={s} reload={reload} />)}</ul>
        </section>
      )}
    </div>
  )
}
