'use client'

import { WalletNetworkGlyph } from '@/components/WalletNetworkGlyph'
import { useEffect, useRef, useState } from 'react'
import { MoreHorizontal, Wallet } from 'lucide-react'
import { Badge } from './Badges'
import { LinkWallet } from './LinkWallet'
import { ask, sentence, type Account, type WalletProof } from '@/lib/market'
import { Notice } from './Shell'

const short = (address: string) => `${address.slice(0, 8)}…${address.slice(-8)}`

/** The Verified mark, with its card saying what it means. */
export function VerifiedBadge({ className = 'h-4 w-4' }: { className?: string }) {
  return <Badge kind="verified" className={className} />
}

type Named = { address: string; name: string }

/** One row's place in the list: a proof (verified or waiting), or the wallet
 * paid at from before verifying existed. */
type Row = { address: string; name: string | null; proof: WalletProof | null }

/** Your wallets, in one place: which ones are proven yours, which one buyers
 * pay, and linking another by signature. */
export function YourWallets({ account, onChange, proofs, setProofs }: {
  account: Account
  onChange: () => void
  proofs: WalletProof[] | null
  setProofs: (wallets: WalletProof[]) => void
}) {
  const [named, setNamed] = useState<Named[]>([])
  const [trouble, setTrouble] = useState('')

  // A link to /account/#wallets: this section comes after the page loads,
  // too late for the browser to go to it by itself.
  useEffect(() => {
    if (window.location.hash === '#wallets') {
      requestAnimationFrame(() => document.getElementById('wallets')?.scrollIntoView({ behavior: 'smooth', block: 'start' }))
    }
  }, [])

  const previousProofs = useRef(proofs)
  const load = () =>
    ask<{ wallets: WalletProof[] }>('/me/wallet')
      .then((found) => {
        const newlyVerified = previousProofs.current !== null && found.wallets.some(w =>
          w.verified && !previousProofs.current?.find(before => before.address === w.address)?.verified)
        previousProofs.current = found.wallets
        setProofs(found.wallets)
        if (newlyVerified) onChange()
      })
      .catch(() => {})
  useEffect(() => {
    void load()
    ask<{ wallets: Named[] }>('/me/wallets')
      .then((found) => setNamed(found.wallets))
      .catch(() => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  // While a wallet's payment is awaited, look every few seconds.
  const waiting = proofs?.some((w) => !w.verified)
  useEffect(() => {
    if (!waiting) return
    const timer = setInterval(load, 5000)
    return () => clearInterval(timer)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [waiting])

  const act = async (run: () => Promise<unknown>) => {
    setTrouble('')
    try {
      await run()
      await load()
      onChange()
    } catch (error) {
      setTrouble(sentence((error as Error).message))
    }
  }

  const nameOf = (address: string, proof: WalletProof | null) =>
    proof?.name ?? named.find((n) => n.address === address)?.name ?? null
  const rows: Row[] = (proofs ?? []).map((p) => ({ address: p.address, name: nameOf(p.address, p), proof: p }))
  if (account.wallet && !rows.some((r) => r.address === account.wallet)) {
    rows.unshift({ address: account.wallet, name: nameOf(account.wallet, null), proof: null })
  }

  return (
    <section id="wallets" className="scroll-mt-24 space-y-4 rounded-2xl border border-line bg-surface p-6 sm:p-8">
      <div className="flex items-center gap-3">
        <Wallet className="h-5 w-5 text-pearl" strokeWidth={1.75} aria-hidden />
        <h2 className="text-lg font-bold tracking-tight text-ink">Your wallets</h2>
      </div>
      <p className="text-sm leading-relaxed text-muted">
        Verified wallets show your name and picture when people pay you in Orien Wallet.
      </p>

      {proofs !== null && rows.length > 0 && (
        <ul className="divide-y divide-line rounded-xl border border-line bg-bg">
          {rows.map((row) => (
            <WalletRow
              key={row.address}
              row={row}
              onRemove={() => act(() => ask('/me/wallet/remove', 'POST', { address: row.address }))}
            />
          ))}
        </ul>
      )}

      <LinkWallet key={account.id + ':' + account.name} account={account} linked={() => { void load(); onChange() }} />
      {trouble && <Notice tone="bad">{trouble}</Notice>}
    </section>
  )
}

function WalletRow({
  row,
  onRemove,
}: {
  row: Row
  onRemove: () => void
}) {
  const [menu, setMenu] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!menu) return
    const close = (event: MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) setMenu(false)
    }
    document.addEventListener('mousedown', close)
    return () => document.removeEventListener('mousedown', close)
  }, [menu])
  const verified = row.proof?.verified ?? false
  const waiting = row.proof !== null && !verified

  return (
    <li className={`space-y-3 px-4 py-3 ${row.proof?.solana_devnet ? 'network-wallet-pair' : ''}`}>
      <div className="flex flex-wrap items-center gap-3">
        <span className="font-semibold text-ink"><WalletNetworkGlyph />{row.name ?? 'Wallet'}</span>
        <code className="num text-xs text-muted">{short(row.address)}</code>
        {verified ? (
          <VerifiedBadge />
        ) : waiting ? (
          <span className="text-xs font-semibold text-muted">Link pending</span>
        ) : (
          <span className="text-xs font-semibold text-warn">Not verified yet</span>
        )}
        <span className="ml-auto flex items-center gap-3">
          {row.proof !== null && (
            <div ref={box} className="relative">
              <button
                type="button"
                aria-label="More"
                onClick={() => setMenu(!menu)}
                className="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition hover:bg-raised hover:text-ink"
              >
                <MoreHorizontal className="h-4 w-4" aria-hidden />
              </button>
              {menu && (
                <div className="absolute right-0 top-full z-10 mt-1 w-40 rounded-xl border border-line bg-surface p-1 shadow-2xl shadow-black/40">
                  <button
                    type="button"
                    onClick={() => {
                      setMenu(false)
                      onRemove()
                    }}
                    className="w-full rounded-lg px-3 py-2 text-left text-sm font-semibold text-ink transition hover:bg-raised"
                  >
                    Remove
                  </button>
                </div>
              )}
            </div>
          )}
        </span>
      </div>
      {row.proof?.solana_devnet && (
        <div className="flex flex-wrap items-center gap-3 border-t border-line pt-3">
          <span className="font-semibold text-ink"><WalletNetworkGlyph network="SOL" />{row.name ?? 'Wallet'}</span>
          <a href={`https://explorer.solana.com/address/${row.proof.solana_devnet}?cluster=devnet`} title={row.proof.solana_devnet} className="num text-xs text-muted hover:underline">{short(row.proof.solana_devnet)}</a>
          <VerifiedBadge />
        </div>
      )}
      {([['Bitcoin', row.proof?.bitcoin], ['EVM', row.proof?.evm]] as const).map(([network, address]) =>
        address && (
          <div key={network} className="flex flex-wrap items-center gap-3 border-t border-line pt-3">
            <span className="font-semibold text-ink">{network}</span>
            <code title={address} className="num text-xs text-muted">{short(address)}</code>
            <VerifiedBadge />
          </div>
        )
      )}
      {waiting && <p className="text-sm text-muted">You can finish linking for free with a wallet that supports profile signing.</p>}
    </li>
  )
}
