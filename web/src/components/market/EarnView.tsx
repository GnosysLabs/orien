'use client'

import { useCallback, useEffect, useState, type FormEvent } from 'react'
import Link from 'next/link'
import { Check, Copy } from 'lucide-react'
import { ask, MarketError } from '@/lib/market'
import { useMe } from '@/lib/useMe'
import { openSignIn } from './SignInDialog'

type Claimed = { post: string; x: string; wallet: string; status: 'paying' | 'paid' }
type Status = {
  claimed: number
  of: number
  reward: number
  open: boolean
  signed_in: boolean
  wallet: string | null
  code: string | null
  link: string | null
  claim: Claimed | null
}

/** The posts to choose from. Each ends in the page's address, which becomes
 * the person's own link with their code. */
const POSTS = [
  'I just earned 10 free ORN from @OrienNetwork, a new quantum-proof cryptocurrency you can mine on your own computer. Get yours: orien.network/xpromo',
  'Just claimed 10 free ORN 🪐 @OrienNetwork is built to stay safe even against quantum computers, and anyone can mine it. Claim yours: orien.network/xpromo',
  'Got 10 free ORN from @OrienNetwork today. A quantum-proof cryptocurrency anyone can mine from their own computer. Your turn: orien.network/xpromo',
]

const primary = 'pearl-fill inline-flex h-11 items-center justify-center rounded-xl px-6 text-sm font-bold text-bg transition hover:brightness-105 disabled:opacity-60'
const secondary =
  'inline-flex h-11 items-center justify-center rounded-xl border border-line bg-bg px-6 text-sm font-semibold text-ink transition hover:border-pearl disabled:opacity-60'

const short = (address: string) => `${address.slice(0, 8)}…${address.slice(-6)}`

function Step({ number, title, done, children }: { number: number; title: string; done: boolean; children: React.ReactNode }) {
  return (
    <section className="grid gap-4 rounded-2xl border border-line bg-surface p-5 sm:p-6">
      <div className="flex items-center gap-3">
        <span
          className={`grid h-8 w-8 flex-none place-items-center rounded-full text-sm font-bold ${done ? 'bg-go text-bg' : 'border border-line text-ink'}`}
          aria-hidden
        >
          {done ? <Check size={16} strokeWidth={3} /> : number}
        </span>
        <h2 className="text-lg font-bold tracking-tight text-ink">{title}</h2>
      </div>
      <div className="grid gap-4 text-sm leading-relaxed text-muted">{children}</div>
    </section>
  )
}

/** orien.network/xpromo: post about Orien on X, get 10 ORN. */
export function EarnView() {
  const { account } = useMe()
  const [status, setStatus] = useState<Status | null>(null)
  const [failed, setFailed] = useState('')
  const [chosen, setChosen] = useState(0)
  const [copied, setCopied] = useState<number | null>(null)
  const [followed, setFollowed] = useState(false)
  const [posted, setPosted] = useState(false)
  const [post, setPost] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')

  const load = useCallback(async () => {
    try {
      setStatus(await ask<Status>('/earn'))
      setFailed('')
    } catch (error) {
      setFailed((error as Error).message)
    }
  }, [])

  // Again whenever someone signs in or out.
  useEffect(() => {
    void load()
  }, [load, account?.id])

  // While the reward is on its way, until it is paid.
  useEffect(() => {
    if (status?.claim?.status !== 'paying') return
    const timer = setInterval(() => void load(), 15_000)
    return () => clearInterval(timer)
  }, [status?.claim?.status, load])

  const text = (index: number) => (status?.link ? POSTS[index].replace('orien.network/xpromo', status.link.replace(/^https?:\/\//, '')) : POSTS[index])

  // Picking a post also copies it, and says so on the card for a moment.
  async function pick(index: number) {
    setChosen(index)
    try {
      await navigator.clipboard.writeText(text(index))
      setCopied(index)
      setTimeout(() => setCopied((now) => (now === index ? null : now)), 2000)
    } catch {
      setCopied(null)
    }
  }

  async function claim(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    setBusy(true)
    setProblem('')
    try {
      setStatus(await ask<Status>('/earn', 'POST', { post: post.trim() }))
    } catch (error) {
      setProblem(error instanceof MarketError ? error.message : 'Orien Network is not answering right now. Try again in a moment.')
    } finally {
      setBusy(false)
    }
  }

  const signedIn = !!status?.signed_in
  const verified = signedIn && !!status?.wallet
  const share = Math.min(100, status ? (status.claimed / status.of) * 100 : 0)

  return (
    <div className="grid gap-6">
      <header className="grid gap-6 pt-5 sm:pt-7">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img
          src="/earn-coins.jpg"
          alt="Earn 10 free ORN"
          width={1600}
          height={900}
          className="aspect-video w-full rounded-2xl border border-line object-cover shadow-2xl shadow-black/40"
        />
        <div>
          <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">Earn 10 free ORN</h1>
          <p className="mt-4 text-lg leading-relaxed text-muted">
            Post about Orien on X and get 10 ORN in your verified wallet. One reward per person, for the first {status?.of ?? 100}{' '}
            people.
          </p>
        </div>
        {status && (
          <div className="grid gap-2">
            <div className="flex items-center justify-between text-sm">
              <span className="font-semibold text-ink">{`${status.claimed} of ${status.of} claimed`}</span>
              {!status.open && <span className="text-muted">All claimed</span>}
            </div>
            <div className="h-2 overflow-hidden rounded-full bg-raised" aria-hidden>
              <div className="pearl-fill h-full rounded-full" style={{ width: `${share}%` }} />
            </div>
          </div>
        )}
      </header>

      {failed && <p role="alert" className="rounded-xl border border-stop/40 p-4 text-sm text-stop">{failed}</p>}

      {status?.claim ? (
        <section className="grid gap-3 rounded-2xl border border-go/40 bg-surface p-5 sm:p-6">
          <h2 className="text-xl font-bold tracking-tight text-ink">
            {status.claim.status === 'paid' ? 'Your 10 ORN have arrived' : 'Your 10 ORN are on their way'}
          </h2>
          <p className="text-sm leading-relaxed text-muted">
            {status.claim.status === 'paid'
              ? `They are in your wallet ${short(status.claim.wallet)}. Thanks for spreading the word.`
              : `Your post checked out. The 10 ORN go to your wallet ${short(status.claim.wallet)} within a few minutes.`}
          </p>
          <a href={status.claim.post} target="_blank" rel="noreferrer" className="break-all text-sm text-pearl underline underline-offset-4">
            {status.claim.post}
          </a>
        </section>
      ) : status && !status.open ? (
        <section className="grid gap-3 rounded-2xl border border-line bg-surface p-5 sm:p-6">
          <h2 className="text-xl font-bold tracking-tight text-ink">All 100 rewards have been claimed</h2>
          <p className="text-sm leading-relaxed text-muted">
            You can still earn ORN by mining it on your own computer with Orien Wallet.
          </p>
          <Link href="/try/" className={`${primary} justify-self-start`}>Get started</Link>
        </section>
      ) : (
        <>
          <Step number={1} title="Sign in and verify a wallet" done={verified}>
            {verified ? (
              <p>
                The 10 ORN go to your verified wallet <span className="num text-ink">{short(status!.wallet!)}</span>.
              </p>
            ) : (
              <>
                <p>
                  The 10 ORN go to a wallet you have verified on Orien Network. Verifying needs a tiny amount of ORN in that
                  wallet, less than 0.001 ORN, and about an hour of mining earns it:
                </p>
                <ol className="grid list-decimal gap-2 pl-5">
                  <li>Download Orien Wallet for your computer, open it and choose Create a wallet.</li>
                  <li>
                    Press <strong className="text-ink">Mine</strong>, then <strong className="text-ink">Start mining</strong>.
                    Each hour the network shares out new ORN among everyone who mined, so within about an hour your wallet
                    holds some.
                  </li>
                </ol>
                <p>Then verify the wallet, whichever way suits you. Both send less than 0.001 ORN from it, fee included, to prove it&apos;s yours.</p>
                <div className="grid gap-3 sm:grid-cols-2">
                  <div className="grid content-start gap-2 rounded-xl border border-line bg-bg p-4">
                    <h3 className="text-sm font-semibold text-ink">In Orien Wallet</h3>
                    <ol className="grid list-decimal gap-1.5 pl-5">
                      <li>Open <strong className="text-ink">Profile</strong> and sign in to Orien Network with the same account you use here.</li>
                      <li>Under Your wallets, press <strong className="text-ink">Link wallet</strong>.</li>
                      <li>Press <strong className="text-ink">Send … ORN and link</strong>. It&apos;s done within a minute.</li>
                    </ol>
                  </div>
                  <div className="grid content-start gap-2 rounded-xl border border-line bg-bg p-4">
                    <h3 className="text-sm font-semibold text-ink">On this website</h3>
                    <ol className="grid list-decimal gap-1.5 pl-5">
                      <li>{signedIn ? 'Open' : 'Sign in, then open'} <strong className="text-ink">Your account</strong> and press <strong className="text-ink">Add a wallet</strong>.</li>
                      <li>Choose your wallet or paste its address, then press <strong className="text-ink">Verify this wallet</strong>.</li>
                      <li>From that wallet, send the exact amount shown to Orien Network&apos;s address shown. It turns Verified within seconds.</li>
                    </ol>
                  </div>
                </div>
                <div className="flex flex-wrap gap-3">
                  <Link href="/try/" className={secondary}>Download Orien Wallet</Link>
                  {signedIn ? (
                    <Link href="/account/" className={primary}>Verify a wallet</Link>
                  ) : (
                    <button type="button" className={primary} onClick={() => openSignIn()}>
                      Sign in
                    </button>
                  )}
                </div>
              </>
            )}
          </Step>

          <Step number={2} title="Follow @OrienNetwork on X" done={followed}>
            <p>Follow Orien on X for news about the network.</p>
            <a
              href="https://x.com/intent/follow?screen_name=OrienNetwork"
              target="_blank"
              rel="noreferrer"
              onClick={() => setFollowed(true)}
              className={`${secondary} justify-self-start`}
            >
              Follow on X
            </a>
          </Step>

          <Step number={3} title="Post on X" done={posted}>
            {verified ? (
              <>
                <p>Choose a post. Clicking one copies it. You can change the words, but keep &quot;10 free ORN&quot;, @OrienNetwork and your own link.</p>
                <div className="grid gap-3" role="radiogroup" aria-label="Posts">
                  {POSTS.map((_, index) => (
                    <button
                      key={index}
                      type="button"
                      role="radio"
                      aria-checked={chosen === index}
                      onClick={() => void pick(index)}
                      className={`grid gap-3 rounded-xl border bg-bg p-4 text-left text-sm leading-relaxed text-ink transition ${
                        chosen === index ? 'border-pearl' : 'border-line hover:border-muted'
                      }`}
                    >
                      <span>{text(index)}</span>
                      <span
                        aria-live="polite"
                        className={`inline-flex items-center gap-1.5 justify-self-end text-xs font-medium ${
                          copied === index ? 'text-go' : 'text-muted'
                        }`}
                      >
                        {copied === index ? <Check size={14} aria-hidden /> : <Copy size={14} aria-hidden />}
                        {copied === index ? 'Copied' : 'Click to copy'}
                      </span>
                    </button>
                  ))}
                </div>
                <a
                  href={`https://x.com/intent/post?text=${encodeURIComponent(text(chosen))}`}
                  target="_blank"
                  rel="noreferrer"
                  onClick={() => setPosted(true)}
                  className={`${primary} justify-self-start`}
                >
                  Post on X
                </a>
              </>
            ) : (
              <p>Once your wallet is verified, choose one of our posts here. Each carries your own link.</p>
            )}
          </Step>

          <Step number={4} title="Paste your post’s link" done={false}>
            <p>
              On X, open your post, press Share, then Copy link. Your X account needs to be at least 30 days old, and each X
              account is rewarded once.
            </p>
            <form onSubmit={claim} className="grid gap-3">
              <label htmlFor="earn-post" className="sr-only">Your post’s link</label>
              <input
                id="earn-post"
                value={post}
                onChange={(event) => setPost(event.target.value)}
                placeholder="https://x.com/yourname/status/…"
                className="min-w-0 rounded-xl border border-line bg-bg px-4 py-3 text-sm text-ink placeholder:text-muted/70"
                autoComplete="off"
                spellCheck={false}
                inputMode="url"
                disabled={!verified}
              />
              {problem && <p role="alert" className="text-sm text-stop">{problem}</p>}
              <button type="submit" disabled={!verified || busy || !post.trim()} className={`${primary} justify-self-start`}>
                {busy ? 'Checking your post…' : 'Claim 10 ORN'}
              </button>
            </form>
          </Step>
        </>
      )}
    </div>
  )
}
