'use client'

import { useEffect, useState } from 'react'
import { ago } from '@/lib/market'
import { Action, call, count, usePoll } from '../admin-client'
import { canSign, makeSigningKey, sign, signingKey } from './signing'

type Finding = { file?: string; severity?: string; issue?: string }
/** Older submissions carry an automatic AI review; every one can carry the founder's saved review report. */
type Review = {
  verdict?: string
  summary?: string
  payments?: string
  data?: string
  findings?: Finding[]
  raw?: string
  report?: string
  reported?: number
}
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
type LiveApp = {
  id: string
  name: string
  description: string
  version: string
  live: boolean
  updated: number
  owner: number | null
  category: string
  /** The key its offered version is signed with, or null if it isn't signed. */
  signer: string | null
}
type AppReport = { id: number; app: string; account: number | null; reason: string; created: number; done: number | null }

// Discover's categories, as the Market server lists them (apps.rs).
const CATEGORIES: [string, string][] = [
  ['', 'No category'],
  ['games', 'Games'],
  ['entertainment', 'Entertainment'],
  ['tools', 'Tools'],
  ['finance', 'Finance'],
  ['social', 'Social'],
  ['education', 'Education'],
]

const VERDICT: Record<string, { label: string; tone: string }> = {
  clean: { label: 'AI found nothing', tone: 'border-go/40 bg-go/10' },
  concerns: { label: 'AI has concerns', tone: 'border-amber-400/40 bg-amber-400/10' },
  reject: { label: 'AI says reject', tone: 'border-stop/40 bg-stop/10' },
  unreviewed: { label: 'No AI review', tone: 'border-line bg-raised' },
}

const ASKS: Record<string, string> = { signIn: 'Sign in', pay: 'Payments in ORN', leaderboard: 'Leaderboard', folder: 'A folder' }

const by = (s: Submission) => s.developer.name ?? `account ${s.developer.id}`

function Pill({ children, tone = 'border-line bg-raised' }: { children: React.ReactNode; tone?: string }) {
  return <span className={`inline-flex items-center rounded-full border px-3 py-1 text-xs font-semibold text-ink ${tone}`}>{children}</span>
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="grid gap-1.5 sm:grid-cols-[140px_1fr] sm:gap-4">
      <p className="text-xs font-semibold uppercase tracking-wide text-muted sm:pt-0.5">{label}</p>
      <div className="text-sm leading-relaxed text-ink">{children}</div>
    </div>
  )
}

const quiet = 'inline-flex h-9 items-center rounded-lg border border-line px-3.5 text-xs font-semibold text-ink hover:bg-raised'

/** The review report saved with a submission, for the record: shown when saved, a box to paste one into otherwise. */
function Report({ s, reload }: { s: Submission; reload: () => void }) {
  const saved = s.review?.report ?? ''
  const [editing, setEditing] = useState(!saved)
  const [text, setText] = useState(saved)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  useEffect(() => {
    setText(saved)
    setEditing(!saved)
  }, [saved])
  const save = async () => {
    setBusy(true)
    setProblem('')
    try {
      await call(`/app-submissions/${s.id}/report`, 'POST', { report: text })
      reload()
    } catch (e) {
      setProblem((e as Error).message)
    }
    setBusy(false)
  }
  if (!editing)
    return (
      <div className="space-y-3 rounded-xl border border-line p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-sm font-semibold text-ink">
            Review report {s.review?.reported && <span className="font-normal text-muted">· saved {ago(s.review.reported)}</span>}
          </p>
          <button type="button" onClick={() => setEditing(true)} className={quiet}>
            Replace it
          </button>
        </div>
        <div className="max-h-[420px] overflow-y-auto whitespace-pre-wrap text-sm leading-relaxed text-ink">{saved}</div>
      </div>
    )
  return (
    <div className="space-y-3 rounded-xl border border-line p-4">
      <div className="space-y-1">
        <p className="text-sm font-semibold text-ink">Review report</p>
        <p className="text-xs leading-relaxed text-muted">
          Download it for review and ask Claude to review submission {s.id}, then paste Claude’s report here. It’s kept with the submission; the
          developer doesn’t see it.
        </p>
      </div>
      <textarea
        value={text}
        onChange={(e) => setText(e.target.value)}
        rows={8}
        placeholder="Paste the report"
        className="block w-full rounded-lg border border-line bg-bg px-3 py-2.5 text-sm leading-relaxed text-ink placeholder:text-muted focus:outline-none"
      />
      {problem && <p className="text-sm text-stop">{problem}</p>}
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          onClick={save}
          disabled={busy || !text.trim()}
          className="h-9 rounded-lg bg-pearl px-3.5 text-xs font-semibold text-bg transition hover:opacity-90 disabled:opacity-40"
        >
          {busy ? 'Saving…' : 'Save report'}
        </button>
        {saved && (
          <button type="button" onClick={() => (setText(saved), setEditing(false))} className={quiet}>
            Cancel
          </button>
        )}
      </div>
    </div>
  )
}

/** One submission: what it is, its review, and the decision. */
function Submitted({ s, reload }: { s: Submission; reload: () => void }) {
  const verdict = VERDICT[s.review?.verdict ?? ''] ?? null
  const findings = [...(s.review?.findings ?? [])].sort((a, b) => rank(b.severity) - rank(a.severity))
  const asks = s.manifest.permissions ?? []
  const servers = s.manifest.servers ?? []
  return (
    <article className="space-y-6 rounded-2xl border border-line bg-surface p-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 className="text-lg font-semibold text-ink">
            {s.name} <span className="text-sm font-normal text-muted">{s.version}</span>
          </h3>
          <p className="mt-1 text-sm text-muted">{s.description}</p>
          <p className="mt-2 text-xs text-muted">
            by {by(s)} · sent {ago(s.created)}
          </p>
        </div>
        {s.review?.report ? (
          <Pill tone="border-go/40 bg-go/10">Reviewed</Pill>
        ) : verdict ? (
          <Pill tone={verdict.tone}>{verdict.label}</Pill>
        ) : (
          (s.status === 'waiting' || s.status === 'reviewing') && <Pill tone="border-amber-400/40 bg-amber-400/10">Not reviewed yet</Pill>
        )}
      </header>

      {s.review?.summary && <p className="text-sm leading-relaxed text-ink">{s.review.summary}</p>}

      <div className="space-y-4 border-t border-line pt-5">
        <Fact label="It can ask for">
          {asks.length === 0 ? (
            <span className="text-muted">Nothing</span>
          ) : (
            <span className="flex flex-wrap gap-2">
              {asks.map((a) => (
                <Pill key={a}>{ASKS[a] ?? a}</Pill>
              ))}
            </span>
          )}
        </Fact>
        {s.review?.payments && <Fact label="Payments">{s.review.payments}</Fact>}
        {s.review?.data && <Fact label="Data it sends">{s.review.data}</Fact>}
        <Fact label="It talks to">
          {servers.length === 0 ? <span className="text-muted">No servers</span> : <span className="break-all">{servers.join(', ')}</span>}
        </Fact>
      </div>

      {findings.length > 0 && (
        <details className="group rounded-xl border border-line" open={findings.some((f) => f.severity === 'high')}>
          <summary className="flex cursor-pointer list-none items-center justify-between px-4 py-3 text-sm font-semibold text-ink">
            What the AI noticed ({findings.length})<span className="text-xs font-normal text-muted group-open:hidden">Show</span>
            <span className="hidden text-xs font-normal text-muted group-open:inline">Hide</span>
          </summary>
          <ul className="space-y-3 border-t border-line px-4 py-4">
            {findings.map((f, i) => (
              <li key={i} className="text-sm leading-relaxed">
                <span
                  className={`mr-2 text-xs font-semibold uppercase ${f.severity === 'high' ? 'text-stop' : f.severity === 'medium' ? 'text-amber-400' : 'text-muted'}`}
                >
                  {f.severity}
                </span>
                {f.file && <span className="font-mono text-xs text-muted">{f.file}</span>}
                <p className="mt-0.5 text-ink">{f.issue}</p>
              </li>
            ))}
          </ul>
        </details>
      )}

      <Report s={s} reload={reload} />

      {s.note && <p className="text-sm text-muted">Your note to them: {s.note}</p>}

      <footer className="flex flex-wrap items-center justify-between gap-3 border-t border-line pt-5">
        <div className="flex flex-wrap gap-2">
          <a className={quiet} href={`/api/admin/app-submissions/${s.id}/review.zip`}>
            Download for review
          </a>
        </div>
        {(s.status === 'waiting' || s.status === 'reviewing') && (
          <div className="flex flex-wrap gap-2">
            <Action
              label="Reject"
              ask={`Why? ${by(s)} sees this, so they can fix it.`}
              path={`/app-submissions/${s.id}/reject`}
              onDone={reload}
              danger
            />
            <ApproveButton s={s} reload={reload} />
          </div>
        )}
      </footer>
    </article>
  )
}

type ToSign = { app: string; version: string; hash: string; message: string }

/** Approve: this browser signs exactly the package that was reviewed, then it goes to Discover. */
function ApproveButton({ s, reload }: { s: Submission; reload: () => void }) {
  const [busy, setBusy] = useState(false)
  const run = async () => {
    if (!window.confirm(`Put ${s.name} ${s.version} in Discover for everyone? Your browser signs it.`)) return
    setBusy(true)
    try {
      const what = await call<ToSign>(`/app-submissions/${s.id}/to-sign`)
      if (what.app !== s.app || what.version !== s.version) throw new Error('The submission changed: reload the page.')
      await call(`/app-submissions/${s.id}/approve`, 'POST', await sign(what.message))
      reload()
    } catch (e) {
      window.alert((e as Error).message)
    }
    setBusy(false)
  }
  return (
    <button
      type="button"
      onClick={run}
      disabled={busy}
      className="h-8 whitespace-nowrap rounded-lg border border-line px-3 text-xs font-semibold text-ink transition hover:bg-raised disabled:opacity-50"
    >
      {busy ? 'Signing…' : 'Approve and sign'}
    </button>
  )
}

/** An app in Discover whose offered version isn't signed (from before signing): sign it here. */
function SignButton({ app, reload }: { app: LiveApp; reload: () => void }) {
  const [busy, setBusy] = useState(false)
  const run = async () => {
    if (!window.confirm(`Sign ${app.name} ${app.version}, the version in Discover now? Wallets only install signed versions.`)) return
    setBusy(true)
    try {
      const what = await call<ToSign>(`/apps/${app.id}/to-sign`)
      await call(`/apps/${app.id}/sign`, 'POST', { version: what.version, ...(await sign(what.message)) })
      reload()
    } catch (e) {
      window.alert((e as Error).message)
    }
    setBusy(false)
  }
  return (
    <button
      type="button"
      onClick={run}
      disabled={busy}
      className="h-8 whitespace-nowrap rounded-lg border border-amber-400/50 px-3 text-xs font-semibold text-ink transition hover:bg-amber-400/10 disabled:opacity-50"
    >
      {busy ? 'Signing…' : 'Sign'}
    </button>
  )
}

/** This browser's signing key: set up once, its public half shown to put in the wallet. */
function Signing() {
  const [key, setKey] = useState<string | null | undefined>(undefined)
  const [able, setAble] = useState(true)
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    void signingKey().then(setKey)
    void canSign().then(setAble)
  }, [])
  if (key === undefined) return null
  if (!key)
    return (
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-amber-400/40 bg-amber-400/10 px-5 py-4">
        <div className="min-w-0 flex-1 space-y-1">
          <p className="text-sm font-semibold text-ink">Set up app signing on this browser</p>
          <p className="text-xs leading-relaxed text-muted">
            {able
              ? 'Makes a key that stays in this browser and can’t be copied out. You sign each version as you approve it, and Orien Wallet installs only versions you signed.'
              : 'This browser can’t make signing keys. Use Safari 17 or newer, or a current Chrome or Firefox.'}
          </p>
        </div>
        {able && (
          <button
            type="button"
            onClick={async () => setKey(await makeSigningKey())}
            className="h-9 rounded-lg bg-pearl px-3.5 text-xs font-semibold text-bg transition hover:opacity-90"
          >
            Set up signing
          </button>
        )}
      </div>
    )
  return (
    <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-line bg-surface px-5 py-4">
      <div className="min-w-0 flex-1 space-y-1">
        <p className="text-sm font-semibold text-ink">Signing with this browser’s key</p>
        <p className="truncate font-mono text-xs text-muted">{key}</p>
      </div>
      <button
        type="button"
        onClick={async () => {
          await navigator.clipboard.writeText(key)
          setCopied(true)
          setTimeout(() => setCopied(false), 1600)
        }}
        className={quiet}
      >
        {copied ? 'Copied' : 'Copy key'}
      </button>
    </div>
  )
}

const rank = (severity?: string) => (severity === 'high' ? 3 : severity === 'medium' ? 2 : severity === 'low' ? 1 : 0)

function CategoryPick({ app, reload }: { app: LiveApp; reload: () => void }) {
  return (
    <select
      aria-label={`${app.name}'s category`}
      className="h-9 rounded-lg border border-line bg-raised px-2.5 text-xs text-ink"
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

function Empty({ children }: { children: React.ReactNode }) {
  return <p className="rounded-2xl border border-dashed border-line px-6 py-10 text-center text-sm text-muted">{children}</p>
}

type Dev = {
  account: number
  name: string | null
  status: string
  about: string
  plans: string
  links: string
  identity: string
  id_name: string | null
  same_face: number[]
  note: string | null
  created: number
  sent: number | null
  decided: number | null
}

const DEV_STATUS: Record<string, { label: string; tone: string }> = {
  applying: { label: 'Still applying', tone: 'border-line bg-raised' },
  waiting: { label: 'Waiting for you', tone: 'border-amber-400/40 bg-amber-400/10' },
  approved: { label: 'Approved', tone: 'border-go/40 bg-go/10' },
  declined: { label: 'Declined', tone: 'border-stop/40 bg-stop/10' },
  revoked: { label: 'Revoked', tone: 'border-stop/40 bg-stop/10' },
}

const ID_LABEL: Record<string, string> = { passed: 'Passed', failed: 'Failed', checking: 'Being checked', started: 'Started', none: 'Not done' }

/** One developer application: who, what they'll build, the ID check, and the decision. */
function Applicant({ d, reload }: { d: Dev; reload: () => void }) {
  const who = d.name ?? `account ${d.account}`
  const status = DEV_STATUS[d.status] ?? { label: d.status, tone: 'border-line bg-raised' }
  const links = d.links.split(/\s+/).filter((l) => /^https?:\/\//.test(l))
  return (
    <article className="space-y-5 rounded-2xl border border-line bg-surface p-6">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h3 className="text-lg font-semibold text-ink">{who}</h3>
          <p className="mt-1 text-xs text-muted">
            Account {d.account}
            {d.sent ? ` · sent ${ago(d.sent)}` : ` · started ${ago(d.created)}`}
          </p>
        </div>
        <Pill tone={status.tone}>{status.label}</Pill>
      </header>
      {d.same_face.length > 0 && (
        <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">
          The same face passed an ID check for another account: {d.same_face.map((a) => `account ${a}`).join(', ')}.
        </p>
      )}
      <div className="space-y-4 border-t border-line pt-5">
        <Fact label="ID check">
          {ID_LABEL[d.identity] ?? d.identity}
          {d.id_name && <span className="text-muted"> · name on the ID: {d.id_name}</span>}
        </Fact>
        {d.about && (
          <Fact label="Who they are">
            <span className="whitespace-pre-wrap">{d.about}</span>
          </Fact>
        )}
        {d.plans && (
          <Fact label="What they'll build">
            <span className="whitespace-pre-wrap">{d.plans}</span>
          </Fact>
        )}
        {d.links && (
          <Fact label="Their work">
            {links.length > 0 ? (
              <span className="flex flex-col gap-1">
                {links.map((l) => (
                  <a key={l} href={l} target="_blank" rel="noreferrer noopener" className="break-all underline underline-offset-2">
                    {l}
                  </a>
                ))}
              </span>
            ) : (
              <span className="whitespace-pre-wrap break-all">{d.links}</span>
            )}
          </Fact>
        )}
        {d.note && <Fact label="Your note">{d.note}</Fact>}
      </div>
      <footer className="flex flex-wrap justify-end gap-2 border-t border-line pt-5">
        {(d.status === 'waiting' || d.status === 'applying') && (
          <>
            <Action label="Decline" ask={`Why? ${who} sees this.`} path={`/developers/${d.account}/decline`} onDone={reload} danger />
            <Action label="Approve" sure={`Let ${who} submit apps?`} path={`/developers/${d.account}/approve`} onDone={reload} />
          </>
        )}
        {d.status === 'approved' && (
          <Action
            label="Revoke"
            ask={`Why? ${who} can't submit apps any more and sees this.`}
            path={`/developers/${d.account}/revoke`}
            onDone={reload}
            danger
          />
        )}
        {(d.status === 'declined' || d.status === 'revoked') && (
          <Action label="Approve after all" sure={`Let ${who} submit apps?`} path={`/developers/${d.account}/approve`} onDone={reload} />
        )}
      </footer>
    </article>
  )
}

type Tab = 'review' | 'developers' | 'reports' | 'live' | 'history'

export default function AdminAppsPage() {
  const subs = usePoll<{ submissions: Submission[] }>('/app-submissions', 20_000)
  const apps = usePoll<{ apps: LiveApp[]; reports: AppReport[] }>('/apps', 30_000)
  const devs = usePoll<{ developers: Dev[] }>('/developers', 30_000)
  const [picked, setPicked] = useState<Tab | null>(null)
  const [opened, setOpened] = useState<number | null>(null)
  const reload = () => {
    void subs.reload()
    void apps.reload()
    void devs.reload()
  }
  const developers = devs.data?.developers ?? []
  const applied = developers.filter((d) => d.status === 'waiting')
  const approvedDevs = developers.filter((d) => d.status === 'approved')
  const otherDevs = developers.filter((d) => d.status !== 'waiting' && d.status !== 'approved')
  const all = subs.data?.submissions ?? []
  const waiting = all.filter((s) => s.status === 'waiting' || s.status === 'reviewing')
  const decided = all.filter((s) => s.status === 'approved' || s.status === 'rejected')
  const reports = (apps.data?.reports ?? []).filter((r) => r.done === null)
  const listed = apps.data?.apps ?? []
  const live = listed.filter((a) => a.live)
  const pulled = listed.filter((a) => !a.live)
  const nameOf = (id: string) => listed.find((a) => a.id === id)?.name ?? id

  // Opens on what needs the founder: submissions, then reports, else the apps.
  const tab: Tab = picked ?? (waiting.length > 0 ? 'review' : applied.length > 0 ? 'developers' : reports.length > 0 ? 'reports' : 'live')
  const TABS: { id: Tab; label: string; n?: number; alert?: boolean }[] = [
    { id: 'review', label: 'To review', n: waiting.length, alert: waiting.length > 0 },
    { id: 'developers', label: 'Developers', n: applied.length, alert: applied.length > 0 },
    { id: 'reports', label: 'Reports', n: reports.length, alert: reports.length > 0 },
    { id: 'live', label: 'In Discover', n: live.length },
    { id: 'history', label: 'Past decisions', n: decided.length },
  ]

  return (
    <div className="mx-auto flex max-w-[960px] flex-col gap-8 pb-16 pt-10">
      <header className="space-y-1">
        <h1 className="text-2xl font-bold tracking-tight text-ink">Apps</h1>
        <p className="text-sm text-muted">Mini apps for Orien Wallet. A version reaches Discover only when you approve it.</p>
      </header>

      <Signing />

      {(subs.error || apps.error || devs.error) && (
        <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-2 text-sm text-ink">
          {subs.error || apps.error || devs.error}
        </p>
      )}

      <div role="tablist" aria-label="Apps" className="flex flex-wrap gap-1 self-start rounded-xl border border-line bg-surface p-1">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setPicked(t.id)}
            className={`flex h-9 items-center gap-2 rounded-lg px-4 text-sm font-semibold transition ${tab === t.id ? 'bg-raised text-ink' : 'text-muted hover:text-ink'}`}
          >
            {t.label}
            {t.n !== undefined && t.n > 0 && (
              <span className={`num rounded-full px-2 text-xs leading-5 ${t.alert ? 'bg-pearl text-bg' : 'bg-bg text-muted'}`}>{count(t.n)}</span>
            )}
          </button>
        ))}
      </div>

      {tab === 'review' && (
        <section className="space-y-5">
          {subs.data && waiting.length === 0 && <Empty>Nothing to review. New submissions also show in Discord.</Empty>}
          {waiting.map((s) => (
            <Submitted key={s.id} s={s} reload={reload} />
          ))}
        </section>
      )}

      {tab === 'reports' && (
        <section className="space-y-4">
          {apps.data && reports.length === 0 && <Empty>No open reports. People report an app from its page in the wallet.</Empty>}
          {reports.map((r) => (
            <article key={r.id} className="space-y-4 rounded-2xl border border-line bg-surface p-6">
              <p className="text-sm font-semibold text-ink">
                {nameOf(r.app)} <span className="font-normal text-muted">· reported {ago(r.created)}</span>
              </p>
              <p className="whitespace-pre-line text-sm leading-relaxed text-ink">{r.reason}</p>
              <div className="flex flex-wrap justify-end gap-2 border-t border-line pt-4">
                <Action
                  label="Pull the app"
                  sure={`Take ${nameOf(r.app)} out of Discover now?`}
                  path={`/apps/${r.app}/pull`}
                  onDone={reload}
                  danger
                />
                <Action label="Dealt with" path={`/mini-app-reports/${r.id}/done`} onDone={reload} />
              </div>
            </article>
          ))}
        </section>
      )}

      {tab === 'live' && (
        <section className="space-y-8">
          {apps.data && live.length === 0 && <Empty>No apps in Discover yet.</Empty>}
          {live.length > 0 && (
            <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface">
              {live.map((a) => (
                <li key={a.id} className="flex flex-wrap items-center justify-between gap-4 px-5 py-4">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-semibold text-ink">
                      {a.name} <span className="font-normal text-muted">{a.version}</span>
                    </p>
                    <p className="truncate text-xs text-muted">
                      {a.description} · updated {ago(a.updated)}
                    </p>
                  </div>
                  <div className="flex flex-none items-center gap-2">
                    {!a.signer && <SignButton app={a} reload={reload} />}
                    <CategoryPick app={a} reload={reload} />
                    <Action
                      label="Pull"
                      sure={`Take ${a.name} out of Discover now? People who added it keep their copy.`}
                      path={`/apps/${a.id}/pull`}
                      onDone={reload}
                      danger
                    />
                  </div>
                </li>
              ))}
            </ul>
          )}
          {pulled.length > 0 && (
            <div className="space-y-3">
              <h2 className="text-sm font-semibold text-muted">Pulled from Discover</h2>
              <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line">
                {pulled.map((a) => (
                  <li key={a.id} className="px-5 py-3.5 text-sm text-muted">
                    <span className="font-semibold text-ink">{a.name}</span> {a.version} · {ago(a.updated)}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </section>
      )}

      {tab === 'developers' && (
        <section className="space-y-8">
          <p className="text-sm leading-relaxed text-muted">
            Only approved developers can submit apps. People apply on the Submit an app page and pass an ID check first; people who already had an app
            were approved automatically.
          </p>
          {devs.data && applied.length === 0 && <Empty>No applications waiting. New ones also show in Discord.</Empty>}
          {applied.map((d) => (
            <Applicant key={d.account} d={d} reload={reload} />
          ))}
          {approvedDevs.length > 0 && (
            <div className="space-y-3">
              <h2 className="text-sm font-semibold text-ink">Approved ({approvedDevs.length})</h2>
              {approvedDevs.map((d) => (
                <Applicant key={d.account} d={d} reload={reload} />
              ))}
            </div>
          )}
          {otherDevs.length > 0 && (
            <div className="space-y-3">
              <h2 className="text-sm font-semibold text-ink">Applying, declined and revoked ({otherDevs.length})</h2>
              {otherDevs.map((d) => (
                <Applicant key={d.account} d={d} reload={reload} />
              ))}
            </div>
          )}
        </section>
      )}

      {tab === 'history' && (
        <section className="space-y-4">
          {subs.data && decided.length === 0 && <Empty>No decisions yet.</Empty>}
          {decided.length > 0 && (
            <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-surface">
              {decided.map((s) => (
                <li key={s.id}>
                  <button
                    type="button"
                    onClick={() => setOpened(opened === s.id ? null : s.id)}
                    aria-expanded={opened === s.id}
                    className="flex w-full flex-wrap items-center justify-between gap-3 px-5 py-4 text-left hover:bg-raised"
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-sm font-semibold text-ink">
                        {s.name} <span className="font-normal text-muted">{s.version}</span>
                      </span>
                      <span className="block truncate text-xs text-muted">
                        by {by(s)}
                        {s.decided ? ` · ${ago(s.decided)}` : ''}
                      </span>
                    </span>
                    <Pill tone={s.status === 'approved' ? 'border-go/40 bg-go/10' : 'border-stop/40 bg-stop/10'}>
                      {s.status === 'approved' ? 'Approved' : 'Rejected'}
                    </Pill>
                  </button>
                  {opened === s.id && (
                    <div className="border-t border-line bg-bg p-4">
                      <Submitted s={s} reload={reload} />
                    </div>
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </div>
  )
}
