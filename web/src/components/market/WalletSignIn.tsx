'use client'

import { useEffect, useEffectEvent, useState } from 'react'
import { Check, Copy, LoaderCircle } from 'lucide-react'
import { SITE_URL } from '@/lib/brand'
import { ask, MarketError } from '@/lib/market'

const chainId = 'orien:mainnet'
const method = 'orien_signIn'
const projectId = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID || '7123402497972642469bc57e91876031'
type Pair = { uri: string; qr: string }
type Challenge = { address: string; nonce: string }
type Signature = { address: string; proof: string }
type Status = 'opening' | 'connecting' | 'signing' | 'verifying'

async function start() {
  const { default: SignClient } = await import('@walletconnect/sign-client')
  return SignClient.init({
    projectId, customStoragePrefix: 'orien-login-v1', logger: 'silent', telemetryEnabled: false,
    metadata: {
      name: 'ORIEN Network', url: location.origin, description: 'Sign in to your ORIEN Network account',
      icons: [location.origin + '/icon-rounded-192.png'],
    },
  })
}

type Client = Awaited<ReturnType<typeof start>>
type Session = ReturnType<Client['session']['getAll']>[number]
type Wallet = { topic: string; address: string }
type Attempt = { fresh?: boolean; topic?: string }

// Only restore a sign-in session for this site. Never borrow a connection
// with profile publication, payment or other network permissions.
function loginWallet(session: Session): Wallet | undefined {
  const ns = session.namespaces?.orien
  const id = ns?.accounts?.[0]
  if (!session.acknowledged || !session.topic || session.self?.metadata?.url !== SITE_URL ||
      !Number.isSafeInteger(session.expiry) || session.expiry * 1000 <= Date.now() ||
      !ns || Object.keys(session.namespaces).length !== 1 || ns.accounts?.length !== 1 ||
      !id || !/^orien:mainnet:[0-9a-f]{64}$/.test(id) ||
      ns.methods?.length !== 1 || ns.methods[0] !== method || ns.events?.length !== 0 ||
      (ns.chains && (ns.chains.length !== 1 || ns.chains[0] !== chainId))) return
  return { topic: session.topic, address: id.slice(chainId.length + 1) }
}

function wallets(client: Client) {
  return client.session.getAll().map(loginWallet).filter((w): w is Wallet => !!w)
}

// A remembered connection only helps while the wallet holding it still
// answers. One that doesn't (another copy of the app, a wallet since removed,
// an app that isn't running) is forgotten, so the sign-in pairs afresh with
// the wallet in front of the person instead of waiting on a request that
// nothing will ever show.
async function answering(client: Client, saved: Wallet[]) {
  const replies = await Promise.all(saved.map(async w => {
    let timer = 0
    try {
      await Promise.race([
        client.ping({ topic: w.topic }),
        new Promise((_, fail) => { timer = window.setTimeout(fail, 6_000) }),
      ])
      return w
    } catch {
      void client.disconnect({ topic: w.topic, reason: { code: 6000, message: 'Wallet did not answer' } }).catch(() => {})
      return undefined
    } finally {
      window.clearTimeout(timer)
    }
  }))
  return replies.filter((w): w is Wallet => !!w)
}

function short(address: string) {
  return address.slice(0, 8) + '…' + address.slice(-6)
}

let opening: ReturnType<typeof start> | undefined
const primary = 'pearl-fill flex h-11 w-full items-center justify-center rounded-xl px-4 text-sm font-bold transition hover:brightness-105'
const secondary = 'flex h-11 w-full items-center justify-center gap-2 rounded-xl border border-line text-sm font-semibold text-ink hover:border-pearl'
const labels = {
  opening: 'Starting WalletConnect…',
  connecting: 'Checking your wallet link…',
  signing: 'Approve the sign-in in ORIEN Wallet.',
  verifying: 'Verifying your signature…',
}

// Only mounted on an explicit sign-in. The SDK persists the connection,
// while each account login requires a new challenge and wallet signature.
export function WalletSignIn({ onDone, back }: { onDone: () => void; back: () => void }) {
  const [attempt, setAttempt] = useState<Attempt>({})
  const [choices, setChoices] = useState<Wallet[]>([])
  const [wallet, setWallet] = useState<Wallet>()
  const [pair, setPair] = useState<Pair>()
  const [status, setStatus] = useState<Status>('opening')
  const [error, setError] = useState('')
  const [copy, setCopy] = useState('Copy link')
  const complete = useEffectEvent(onDone)

  function retry(next: Attempt = {}) {
    setError('')
    setPair(undefined)
    setWallet(undefined)
    setChoices([])
    setStatus('opening')
    setCopy('Copy link')
    setAttempt(next)
  }

  useEffect(() => {
    const run = new AbortController()
    const { signal } = run
    const stop = (message: string) => {
      if (signal.aborted) return
      run.abort()
      setPair(undefined)
      setError(message)
    }
    let timer = window.setTimeout(() => stop('Sign-in timed out. Try again.'), 300_000)
    async function signIn() {
      if (location.origin !== SITE_URL) throw new MarketError('Open orien.network to sign in with your wallet.', 403)
      const client = await (opening ??= start().catch(e => { opening = undefined; throw e }))
      if (signal.aborted) return
      let saved = attempt.fresh ? [] : wallets(client).filter(w => !attempt.topic || w.topic === attempt.topic)
      if (saved.length) {
        setStatus('connecting')
        saved = await answering(client, saved)
        if (signal.aborted) return
      }
      if (!attempt.topic && saved.length > 1) {
        setChoices(saved)
        return
      }
      let selected: Wallet | undefined = saved[0]
      if (!selected) {
        const { renderSVG } = await import('uqr')
        if (signal.aborted) return
        const { uri, approval } = await client.connect({
          requiredNamespaces: { orien: { chains: [chainId], methods: [method], events: [] } },
        })
        if (uri && !signal.aborted) {
          setPair({ uri, qr: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(uri, { border: 4 })) })
        }
        const session = await approval()
        selected = loginWallet(session)
        // An abandoned proposal must not become a saved sign-in connection.
        if (signal.aborted || !selected) {
          void client.disconnect({ topic: session.topic, reason: { code: 6000, message: 'Sign-in cancelled' } }).catch(() => {})
          if (signal.aborted) return
          throw new MarketError('Choose a wallet that supports ORIEN sign-in.', 400)
        }
      }
      const { topic, address } = selected
      setPair(undefined)
      setWallet(selected)
      setStatus('connecting')
      const changed = ({ topic: other }: { topic: string }) => {
        if (topic === other) stop('The wallet connection changed. Please try again.')
      }
      const check = () => {
        if (!wallets(client).some(w => w.topic === topic && w.address === address)) {
          throw new MarketError('The wallet connection expired or changed. Please try again.', 400)
        }
      }
      const events = ['session_delete', 'session_expire', 'session_update'] as const
      for (const event of events) client.on(event, changed)
      const cleanup = () => { for (const event of events) client.off(event, changed) }
      signal.addEventListener('abort', cleanup, { once: true })
      try {
        const challenge = await ask<Challenge>('/wallet/sign-in/challenge', 'POST', { address }, signal)
        if (signal.aborted) return
        if (challenge.address !== address || !/^[0-9a-f]{64}$/.test(challenge.nonce)) {
          throw new MarketError('Could not start sign-in. Try again.', 400)
        }
        window.clearTimeout(timer)
        timer = window.setTimeout(() => stop('Sign-in timed out. Try again for a fresh request.'), 120_000)
        check()
        const { nonce } = challenge
        setStatus('signing')
        const signed = await client.request<Signature>({
          topic, chainId, request: { method, params: { account: address, nonce } },
        })
        if (signal.aborted) return
        if (signed?.address !== address || typeof signed.proof !== 'string' || !signed.proof || signed.proof.length > 65536) {
          throw new MarketError('The wallet response did not match this sign-in. Try again.', 400)
        }
        check()
        setStatus('verifying')
        const result = await ask<{ signedIn: boolean }>('/wallet/sign-in/finish', 'POST',
          { address, nonce, proof: signed.proof }, signal)
        if (signal.aborted) return
        if (result.signedIn !== true) throw new MarketError('Could not confirm sign-in. Try again.', 400)
        complete()
      } finally {
        signal.removeEventListener('abort', cleanup)
        cleanup()
      }
    }
    void signIn().catch(e => {
      if (signal.aborted) return
      setPair(undefined)
      // Never surface raw SDK errors, which can include a private pairing URI.
      setError(e instanceof MarketError ? e.message : 'WalletConnect could not complete sign-in. Try again or use email.')
    }).finally(() => window.clearTimeout(timer))
    return () => {
      window.clearTimeout(timer)
      run.abort()
    }
  }, [attempt])

  return (
    <div className="flex flex-col items-center gap-4 text-center">
      <h1 className="px-5 text-xl font-bold tracking-tight text-ink">Sign in with ORIEN</h1>
      {error ? (
        <>
          <p role="alert" className="text-sm leading-relaxed text-warn">{error}</p>
          <button type="button" className={primary} onClick={() => retry(wallet ? { topic: wallet.topic } : {})}>Try again</button>
        </>
      ) : choices.length ? (
        <>
          <p className="text-sm text-muted">Choose a connected wallet to sign in.</p>
          {choices.map(w => <button key={w.topic} type="button" className={secondary}
            onClick={() => retry({ topic: w.topic })}>{short(w.address)}</button>)}
        </>
      ) : pair ? (
        <>
          <p className="text-sm leading-relaxed text-muted">Scan with WalletConnect in ORIEN Wallet or copy the link. If your version doesn’t support ORIEN sign-in, use email.</p>
          <img src={pair.qr} width={210} height={210} alt="Private WalletConnect sign-in code" className="max-w-full rounded-xl bg-white" />
          <div className="w-full space-y-2">
            {/Macintosh|iPhone|iPad|Android/.test(navigator.userAgent) && (
              <a className={primary} href={'orienwallet://wc?uri=' + encodeURIComponent(pair.uri)}>Open ORIEN Wallet</a>
            )}
            <button type="button" className={secondary} onClick={async () => {
              try { await navigator.clipboard.writeText(pair.uri); setCopy('Copied') }
              catch { setCopy('Copy unavailable') }
            }}>
              {copy === 'Copied' ? <Check size={16} /> : <Copy size={16} />} {copy}
            </button>
          </div>
        </>
      ) : (
        <div role="status" className="flex w-full flex-col items-center gap-3 py-6 text-sm text-muted">
          <LoaderCircle className="motion-safe:animate-spin text-pearl" aria-hidden />
          {labels[status]}
          {wallet && <span>Wallet {short(wallet.address)}</span>}
          {/* Brings the wallet forward, so the request shows even if it was in the background. */}
          {status === 'signing' && /Macintosh|iPhone|iPad|Android/.test(navigator.userAgent) && (
            <a className={secondary} href="orienwallet://wc">Open ORIEN Wallet</a>
          )}
        </div>
      )}
      {(wallet || choices.length > 0) && (error || status !== 'verifying') && (
        <button type="button" className={secondary} onClick={() => retry({ fresh: true })}>Connect another wallet</button>
      )}
      {(error || status !== 'verifying') && (
        <button type="button" className="text-sm font-semibold text-muted hover:text-ink" onClick={back}>Back to email sign-in</button>
      )}
    </div>
  )
}
