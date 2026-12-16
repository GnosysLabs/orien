'use client'

import { useEffect, useRef, useState } from 'react'
import { ask, type Account } from '@/lib/market'

const chainId = 'orien:mainnet'
const method = 'orien_linkProfile'
const projectId = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID || '7123402497972642469bc57e91876031'
type Challenge = { account: number; name: string; orn: string; nonce: string; expires: number }
type Publication = { challenge: Challenge; proof: unknown; signature: string }

async function start() {
  const { default: SignClient } = await import('@walletconnect/sign-client')
  return SignClient.init({
    projectId, customStoragePrefix: 'orien-profile-v1', logger: 'silent', telemetryEnabled: false,
    metadata: {
      name: 'ORIEN Network', url: location.origin, description: 'Link a wallet to your public profile',
      icons: [location.origin + '/icon-rounded-192.png'],
    },
  })
}

let opening: ReturnType<typeof start> | undefined
const secondary = 'rounded-xl border border-line px-4 py-2 text-sm font-semibold text-ink hover:border-pearl'

// This connection is only for the current link. Discard late approvals when
// the user cancels, switches profiles, or leaves the account page.
export function LinkWallet({ account, linked }: { account: Account; linked: () => void }) {
  const active = useRef<AbortController | null>(null)
  const [pair, setPair] = useState<{ uri: string; qr: string }>()
  const [status, setStatus] = useState('')
  const [success, setSuccess] = useState('')
  const [error, setError] = useState('')
  const [copy, setCopy] = useState('Copy link')
  const [publishing, setPublishing] = useState(false)

  useEffect(() => () => active.current?.abort(), [])

  function cancel() {
    active.current?.abort()
    active.current = null
    setPair(undefined)
    setStatus('')
  }

  async function link() {
    if (active.current) return
    const run = new AbortController()
    const { signal } = run
    active.current = run
    setError('')
    setSuccess('')
    setCopy('Copy link')
    setStatus('Creating a private connection…')
    try {
      if (location.origin !== 'https://orien.network') throw new Error('Open your account on orien.network to link a wallet.')
      const [client, { renderSVG }] = await Promise.all([
        opening ??= start().catch(e => { opening = undefined; throw e }),
        import('uqr'),
      ])
      if (signal.aborted) return
      const { uri, approval } = await client.connect({
        requiredNamespaces: { orien: { chains: [chainId], methods: [method], events: [] } },
      })
      if (uri && !signal.aborted) {
        setPair({ uri, qr: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(uri, { border: 4 })) })
        setStatus('Scan with WalletConnect in ORIEN Wallet, or open the link on this device.')
      }
      const session = await approval()
      let closed = false
      const close = () => {
        if (closed) return
        closed = true
        void client.disconnect({ topic: session.topic, reason: { code: 6000, message: 'Profile request ended' } }).catch(() => {})
      }
      signal.addEventListener('abort', close, { once: true })
      try {
        if (signal.aborted) return
        setPair(undefined)
        const ns = session.namespaces.orien
        const id = ns?.accounts[0]
        if (!id || ns.accounts.length !== 1 || !/^orien:mainnet:[0-9a-f]{64}$/.test(id) ||
            !ns.methods.includes(method) || session.expiry * 1000 <= Date.now())
          throw new Error('Use a version of ORIEN Wallet that supports profile linking.')
        const orn = id.slice(chainId.length + 1)
        setStatus('Preparing your profile link…')
        const challenge = await ask<Challenge>('/me/wallet/link/challenge', 'POST', { account: account.id, orn })
        if (signal.aborted) return
        if (challenge.account !== account.id || challenge.name !== account.name || challenge.orn !== orn)
          throw new Error('Your profile changed. Reload your account and try again.')
        setStatus('Review @' + account.name + ' and approve the link in ORIEN Wallet.')
        const signed = await client.request<Publication>({
          topic: session.topic, chainId, request: { method, params: challenge },
        })
        if (signal.aborted) return
        if (signed?.challenge?.nonce !== challenge.nonce || signed.challenge.orn !== orn || !signed.signature || !signed.proof)
          throw new Error('The wallet returned an invalid link. Try again.')
        setPublishing(true)
        setStatus('Publishing your receiving addresses…')
        const result = await ask<{ linked: boolean }>('/me/wallet/link/confirm', 'POST', signed)
        if (!result.linked) throw new Error('Check your profile before trying again.')
        if (!signal.aborted) {
          setSuccess('All receiving addresses are now public under @' + account.name + '.')
          linked()
        }
      } finally {
        signal.removeEventListener('abort', close)
        close()
      }
    } catch (error) {
      if (!signal.aborted) setError(error instanceof Error ? error.message : 'Link cancelled or expired. Try again.')
    } finally {
      if (!signal.aborted) {
        active.current = null
        setPair(undefined)
        setStatus('')
        setPublishing(false)
      }
    }
  }

  return (
    <div className="space-y-3 rounded-xl border border-line bg-bg p-4">
      <h3 className="font-semibold text-ink">Link a wallet to @{account.name}</h3>
      <p className="text-sm leading-relaxed text-muted">
        Your ORN, Solana, Bitcoin and shared EVM addresses will be public. Anyone can look up their balances.
        This wallet will also be able to sign in to your account. Each ORN address can be linked to one account at a time.
        Linking with WalletConnect is free and requires an ORIEN Wallet build with profile signing.
        If you have an older version, link from your wallet’s profile and review the verification payment there.
      </p>
      {status && <p className="text-sm text-ink" role="status">{status}</p>}
      {pair && (
        <div className="flex flex-wrap items-center gap-4">
          <img src={pair.qr} width={208} height={208} alt="Private WalletConnect pairing code" className="max-w-full rounded-xl bg-white" />
          <div className="flex flex-col gap-2">
            <a className={secondary} href={'orienwallet://wc?uri=' + encodeURIComponent(pair.uri)}>Open ORIEN Wallet</a>
            <button type="button" className={secondary} onClick={async () => {
              try { await navigator.clipboard.writeText(pair.uri); setCopy('Copied') }
              catch { setCopy('Copy unavailable') }
            }}>{copy}</button>
          </div>
        </div>
      )}
      {success && <p className="text-sm text-ink" role="status">{success}</p>}
      {error && <p className="text-sm text-warn" role="alert">{error}</p>}
      {!status ? (
        <button type="button" onClick={link} className="pearl-fill rounded-xl px-5 py-2.5 text-sm font-bold transition hover:brightness-105">
          Link with WalletConnect
        </button>
      ) : !publishing && <button type="button" className={secondary} onClick={cancel}>Cancel</button>}
    </div>
  )
}
