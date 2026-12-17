import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import { WalletSignIn } from '@/components/market/WalletSignIn'
import { ask, me, MarketError } from '@/lib/market'

const root = createRoot(document.getElementById('login')!)
const primary = 'pearl-fill flex h-11 w-full items-center justify-center rounded-xl px-4 text-sm font-bold transition hover:brightness-105'

function Card({ title, detail, start, signedIn }: { title: string; detail: string; start?: () => void; signedIn?: boolean }) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState(false)
  async function signOut() {
    setBusy(true)
    setError(false)
    try {
      await ask('/signout', 'POST')
      await checkAccount(false)
    } catch {
      setError(true)
      setBusy(false)
    }
  }

  return (
    <div className="flex flex-col items-center gap-4 text-center">
      <h1 className="text-xl font-bold tracking-tight text-ink">{title}</h1>
      <p className="text-sm leading-relaxed">{detail}</p>
      {start ? <>
        <button className={primary} onClick={start}>Sign in with ORIEN</button>
        <a className="text-sm font-semibold text-muted hover:text-ink" href="/account/">Use email instead</a>
      </> : <a className={primary} href="/account/">Go to account</a>}
      {signedIn && <button className="text-sm font-semibold text-muted hover:text-ink" disabled={busy}
        onClick={signOut}>{busy ? 'Signing out…' : 'Sign out'}</button>}
      {error && <p role="alert">Couldn’t sign out. Please try again.</p>}
    </div>
  )
}

function SignIn() {
  const [started, setStarted] = useState(false)
  if (started) return <WalletSignIn onDone={() => void checkAccount(true)} back={() => location.assign('/account/')} />
  return <Card title="Sign in to ORIEN Network" detail="Approve a sign-in request in ORIEN Wallet using a wallet already linked to your account." start={() => setStarted(true)} />
}

async function checkAccount(afterApproval: boolean) {
  root.render(<p role="status">Checking your account…</p>)
  try {
    const session = await me()
    if (session) {
      root.render(<Card signedIn title={'Signed in as @' + session.account.name} detail={afterApproval
        ? 'Your wallet is connected. Next time, just approve a new sign-in request.'
        : 'Signing out here keeps your WalletConnect connection available in this browser.'} />)
    } else if (!afterApproval) {
      root.render(<SignIn />)
    } else {
      root.render(<Card title="Couldn’t confirm sign-in" detail="Check that your browser allows cookies and reopen your invitation." />)
    }
  } catch {
    root.render(<Card title="Couldn’t check your account" detail="Reload this page to try again." />)
  }
}

async function openPreview() {
  const ticket = location.hash.slice(1)
  if (location.hash) history.replaceState(null, '', location.pathname)
  try {
    const grant = await ask<{ access: boolean }>('/wallet/sign-in/preview', 'POST', ticket ? { ticket } : {})
    if (grant.access !== true) throw new Error()
  } catch (error) {
    root.render(error instanceof MarketError && error.status === 404
      ? <Card title="Invitation required" detail="Open a valid invitation link to try wallet sign-in." />
      : <Card title="Preview unavailable" detail="Open the original invitation again in a moment." />)
    return
  }
  await checkAccount(false)
}

void openPreview()
