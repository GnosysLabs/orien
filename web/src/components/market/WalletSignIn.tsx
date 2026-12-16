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

let opening: ReturnType<typeof start> | undefined
const primary = 'pearl-fill flex h-11 w-full items-center justify-center rounded-xl px-4 text-sm font-bold transition hover:brightness-105'
const secondary = 'flex h-11 w-full items-center justify-center gap-2 rounded-xl border border-line text-sm font-semibold text-ink hover:border-pearl'
const labels = {
  opening: 'Starting WalletConnect…',
  connecting: 'Checking your wallet link…',
  signing: 'Approve the sign-in in ORIEN Wallet.',
  verifying: 'Verifying your signature…',
}

// Mounted only after the visitor chooses wallet sign-in. Each attempt gets a
// new session, isolated from the account page's profile-publication permission.
export function WalletSignIn({ onDone, back }: { onDone: () => void; back: () => void }) {
  const [attempt, setAttempt] = useState(0)
  const [pair, setPair] = useState<Pair>()
  const [status, setStatus] = useState<Status>('opening')
  const [error, setError] = useState('')
  const [copy, setCopy] = useState('Copy link')
  const complete = useEffectEvent(onDone)

  useEffect(() => {
    const run = new AbortController()
    const { signal } = run
    const expire = () => {
      run.abort()
      setPair(undefined)
      setError('Sign-in timed out. Start again to get a new code.')
    }
    let timer = window.setTimeout(expire, 300_000)
    async function signIn() {
      if (location.origin !== SITE_URL) throw new MarketError('Open orien.network to sign in with your wallet.', 403)
      const [client, { renderSVG }] = await Promise.all([
        opening ??= start().catch(e => { opening = undefined; throw e }),
        import('uqr'),
      ])
      if (signal.aborted) return
      const { uri, approval } = await client.connect({
        requiredNamespaces: { orien: { chains: [chainId], methods: [method], events: [] } },
      })
      // Even after cancellation, disconnect a session that arrives late.
      const approved = approval()
      if (uri && !signal.aborted) {
        setPair({ uri, qr: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(uri, { border: 4 })) })
      }
      const session = await approved
      let closed = false
      function close() {
        if (closed) return
        closed = true
        void client.disconnect({ topic: session.topic, reason: { code: 6000, message: 'Sign-in ended' } }).catch(() => {})
      }
      signal.addEventListener('abort', close, { once: true })
      try {
        if (signal.aborted) return
        setPair(undefined)
        setStatus('connecting')
        const ns = session.namespaces.orien
        const id = ns?.accounts[0]
        if (!id || ns.accounts.length !== 1 || !/^orien:mainnet:[0-9a-f]{64}$/.test(id) ||
            !ns.methods.includes(method) || !(session.expiry * 1000 > Date.now())) {
          throw new MarketError('Choose a wallet that supports ORIEN sign-in.', 400)
        }
        const address = id.slice(chainId.length + 1)
        const challenge = await ask<Challenge>('/wallet/sign-in/challenge', 'POST', { address }, signal)
        if (signal.aborted) return
        if (challenge.address !== address || !/^[0-9a-f]{64}$/.test(challenge.nonce)) {
          throw new MarketError('Could not start sign-in. Try again.', 400)
        }
        window.clearTimeout(timer)
        timer = window.setTimeout(expire, 120_000)
        const { nonce } = challenge
        setStatus('signing')
        const signed = await client.request<Signature>({
          topic: session.topic, chainId, request: { method, params: { account: address, nonce } },
        })
        if (signal.aborted) return
        if (signed?.address !== address || typeof signed.proof !== 'string' || !signed.proof || signed.proof.length > 65536) {
          throw new MarketError('The wallet response did not match this sign-in. Try again.', 400)
        }
        setStatus('verifying')
        const result = await ask<{ signedIn: boolean }>('/wallet/sign-in/finish', 'POST',
          { address, nonce, proof: signed.proof }, signal)
        if (signal.aborted) return
        if (result.signedIn !== true) throw new MarketError('Could not confirm sign-in. Try again.', 400)
        complete()
      } finally {
        signal.removeEventListener('abort', close)
        close()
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
      <h1 className="text-xl font-bold tracking-tight text-ink">Sign in with ORIEN</h1>
      {error ? (
        <>
          <p role="alert" className="text-sm leading-relaxed text-warn">{error}</p>
          <button type="button" className={primary} onClick={() => {
            setError('')
            setStatus('opening')
            setCopy('Copy link')
            setAttempt(i => i + 1)
          }}>Try again</button>
        </>
      ) : pair ? (
        <>
          <p className="text-sm leading-relaxed text-muted">Scan with WalletConnect in ORIEN Wallet using a wallet linked to your account.</p>
          <img src={pair.qr} width={210} height={210} alt="Private WalletConnect sign-in code" className="max-w-full rounded-xl bg-white" />
          <div className="w-full space-y-2">
            <a className={primary} href={'orienwallet://wc?uri=' + encodeURIComponent(pair.uri)}>Open ORIEN Wallet</a>
            <button type="button" className={secondary} onClick={async () => {
              try { await navigator.clipboard.writeText(pair.uri); setCopy('Copied') }
              catch { setCopy('Copy unavailable') }
            }}>
              {copy === 'Copied' ? <Check size={16} /> : <Copy size={16} />} {copy}
            </button>
          </div>
        </>
      ) : (
        <div role="status" className="flex flex-col items-center gap-3 py-6 text-sm text-muted">
          <LoaderCircle className="motion-safe:animate-spin text-pearl" aria-hidden />
          {labels[status]}
        </div>
      )}
      {(error || status !== 'verifying') && (
        <button type="button" className="text-sm font-semibold text-muted hover:text-ink" onClick={back}>Back to email sign-in</button>
      )}
    </div>
  )
}
