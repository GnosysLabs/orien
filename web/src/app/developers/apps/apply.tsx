'use client'

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { ask } from '@/lib/market'

export type DeveloperState = {
  status: 'none' | 'applying' | 'waiting' | 'approved' | 'declined' | 'revoked'
  about?: string
  plans?: string
  links?: string
  identity: 'none' | 'started' | 'checking' | 'passed' | 'failed'
  note?: string | null
}

/** The account's developer standing, refreshed on demand; null while loading. */
export function useDeveloper(signedIn: boolean) {
  const [state, setState] = useState<{ developer: DeveloperState; id_checks: boolean } | null>(null)
  const load = useCallback(() => {
    ask<{ developer: DeveloperState; id_checks: boolean }>('/developer').then(setState, () =>
      setState({ developer: { status: 'none', identity: 'none' }, id_checks: false }),
    )
  }, [])
  useEffect(() => {
    if (!signedIn) return
    load()
    // Back from the ID check: tidy the address.
    if (location.search.includes('verificationSessionId')) history.replaceState(null, '', location.pathname + location.hash)
  }, [signedIn, load])
  return { state, reload: load }
}

const box =
  'block w-full resize-none overflow-hidden rounded-xl border border-line bg-bg px-4 py-3 text-sm leading-relaxed text-ink placeholder:text-muted focus:outline-none'

/** A text box with no resize grip that grows with what's typed. */
function GrowingBox(props: React.TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const ref = useRef<HTMLTextAreaElement>(null)
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${el.scrollHeight + 2}px`
  }, [props.value])
  return <textarea ref={ref} {...props} />
}
const primary = 'h-11 rounded-xl bg-pearl px-5 text-sm font-semibold text-bg transition hover:opacity-90 disabled:opacity-40'
const secondary = 'h-11 rounded-xl border border-line px-5 text-sm font-semibold text-ink transition hover:bg-raised disabled:opacity-40'

function Step({ n, title, done, children }: { n: number; title: string; done: boolean; children: React.ReactNode }) {
  return (
    <li className="flex gap-4 rounded-2xl border border-line bg-surface p-6 sm:p-7">
      <span
        className={`flex h-8 w-8 flex-none items-center justify-center rounded-full text-sm font-semibold ${done ? 'bg-go/20 text-ink' : 'bg-raised text-ink'}`}
        aria-hidden="true"
      >
        {done ? '✓' : n}
      </span>
      <div className="min-w-0 flex-1 space-y-4">
        <h3 className="pt-1 text-base font-semibold text-ink">{title}</h3>
        {children}
      </div>
    </li>
  )
}

/** Becoming an Orien developer: the application, the ID check, and sending it to Orien. */
export function Apply({
  state,
  reload,
  onRules,
}: {
  state: { developer: DeveloperState; id_checks: boolean }
  reload: () => void
  onRules: () => void
}) {
  const d = state.developer
  const [about, setAbout] = useState(d.about ?? '')
  const [plans, setPlans] = useState(d.plans ?? '')
  const [links, setLinks] = useState(d.links ?? '')
  const [busy, setBusy] = useState('')
  const [problem, setProblem] = useState('')

  if (d.status === 'waiting')
    return (
      <Notice title="Your application is with Orien">
        We read every application ourselves. Once yours is approved, this tab lets you send apps for review.
      </Notice>
    )
  if (d.status === 'declined' || d.status === 'revoked')
    return (
      <Notice title={d.status === 'declined' ? 'Your application wasn’t approved' : 'You can no longer submit apps'}>
        {d.note && <span className="block">Why: {d.note}</span>}
        <span className="mt-2 block">If you think this is a mistake, contact Orien from the Support page.</span>
      </Notice>
    )

  const saved = !!d.about && !!d.plans && d.about === about.trim() && d.plans === plans.trim() && (d.links ?? '') === links.trim()
  const passed = d.identity === 'passed'
  const run = async (what: string, work: () => Promise<void>) => {
    setBusy(what)
    setProblem('')
    try {
      await work()
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
    setBusy('')
  }
  const save = () =>
    run('save', async () => {
      await ask('/developer', 'POST', { about, plans, links })
      reload()
    })
  const check = () =>
    run('id', async () => {
      const { url } = await ask<{ url: string }>('/developer/identity', 'POST')
      location.href = url
    })
  const send = () =>
    run('send', async () => {
      await ask('/developer/send', 'POST')
      reload()
    })

  return (
    <div className="space-y-6">
      <div className="space-y-1.5">
        <h2 className="text-xl font-semibold text-ink">Become an Orien developer</h2>
        <p className="text-sm leading-relaxed text-muted">
          Only approved developers can submit apps, so people can trust what’s in Discover. Apply once: tell us about you, pass a quick ID check, and
          Orien reviews it.
        </p>
      </div>
      <ol className="space-y-4">
        <Step n={1} title="Tell us about you" done={!!d.about && !!d.plans}>
          <label className="block space-y-2">
            <span className="block text-sm font-semibold text-ink">Who you are</span>
            <GrowingBox
              value={about}
              onChange={(e) => setAbout(e.target.value)}
              rows={3}
              maxLength={2000}
              className={box}
              placeholder="Your name or studio, and what you’ve made before"
            />
          </label>
          <label className="block space-y-2">
            <span className="block text-sm font-semibold text-ink">What you’ll build</span>
            <GrowingBox
              value={plans}
              onChange={(e) => setPlans(e.target.value)}
              rows={3}
              maxLength={2000}
              className={box}
              placeholder="The apps you have in mind"
            />
          </label>
          <label className="block space-y-2">
            <span className="block text-sm font-semibold text-ink">
              Your work <span className="font-normal text-muted">(optional)</span>
            </span>
            <GrowingBox
              value={links}
              onChange={(e) => setLinks(e.target.value)}
              rows={2}
              maxLength={2000}
              className={box}
              placeholder="Links to your website, GitHub or games, one per line"
            />
          </label>
          <button type="button" onClick={save} disabled={!!busy || saved || !about.trim() || !plans.trim()} className={secondary}>
            {busy === 'save' ? 'Saving…' : saved ? 'Saved' : 'Save'}
          </button>
        </Step>

        <Step n={2} title="Prove who you are" done={passed}>
          <p className="text-sm leading-relaxed text-muted">
            A quick check by Didit, our ID partner: a photo of your passport, ID card or driving licence, and a selfie. Didit keeps the documents;
            Orien only learns that it passed and the name on it.
          </p>
          {!state.id_checks ? (
            <p className="text-sm text-ink">ID checks open soon.</p>
          ) : passed ? (
            <p className="text-sm font-semibold text-ink">Passed.</p>
          ) : d.identity === 'checking' ? (
            <p className="text-sm text-ink">Didit is checking it. This page shows the result when it’s done.</p>
          ) : (
            <div className="space-y-3">
              {d.identity === 'failed' && <p className="text-sm text-ink">The check didn’t pass. You can try again.</p>}
              <button type="button" onClick={check} disabled={!!busy || !d.about} className={secondary}>
                {busy === 'id'
                  ? 'Opening…'
                  : d.identity === 'started'
                    ? 'Continue the ID check'
                    : d.identity === 'failed'
                      ? 'Try again'
                      : 'Start the ID check'}
              </button>
              {!d.about && <p className="text-xs text-muted">Save step 1 first.</p>}
            </div>
          )}
        </Step>

        <Step n={3} title="Send your application" done={false}>
          <p className="text-sm leading-relaxed text-muted">
            By sending it, you agree your apps will follow the{' '}
            <button type="button" onClick={onRules} className="font-semibold text-ink underline underline-offset-2">
              rules for apps
            </button>
            .
          </p>
          <button type="button" onClick={send} disabled={!!busy || !saved || !passed} className={primary}>
            {busy === 'send' ? 'Sending…' : 'Send to Orien'}
          </button>
        </Step>
      </ol>
      {problem && (
        <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">
          {problem}
        </p>
      )}
    </div>
  )
}

function Notice({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="space-y-2 rounded-2xl border border-line bg-surface p-7">
      <h2 className="text-base font-semibold text-ink">{title}</h2>
      <p className="text-sm leading-relaxed text-muted">{children}</p>
    </div>
  )
}
