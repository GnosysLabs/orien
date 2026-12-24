'use client'

import { useEffect, useState } from 'react'

/** Orien Wallet's files. Each has an address without a version, which always
 * leads to the newest one, and one inside its version's folder. */
export type WalletFile = 'Orien-Wallet.dmg' | 'Orien-Wallet-setup.exe' | 'Orien-Wallet.AppImage' | 'Orien-Wallet.apk'

export type WalletLink = {
  href: string
  /** The name the file is saved under. */
  download: string
}

/** The versions out now. Android's can differ from the computers'. */
type Versions = { computer: string | null; android: string | null }

const FRESH_FOR = 5 * 60_000
let asked: { at: number; versions: Promise<Versions> } | null = null

async function version(feed: string): Promise<string | null> {
  try {
    const answer = await fetch(feed, { cache: 'no-store' })
    const found = answer.ok ? (await answer.json()).version : null
    return typeof found === 'string' && /^\d+\.\d+\.\d+$/.test(found) ? found : null
  } catch {
    return null
  }
}

function versions(): Promise<Versions> {
  if (!asked || Date.now() - asked.at > FRESH_FOR) {
    const both = Promise.all([version('/wallet/latest.json'), version('/wallet/android/current/latest.json')])
    asked = { at: Date.now(), versions: both.then(([computer, android]) => ({ computer, android })) }
  }
  return asked.versions
}

function link(file: WalletFile, out: Versions | null): WalletLink {
  const android = file === 'Orien-Wallet.apk'
  const found = out && (android ? out.android : out.computer)
  if (!found) return { href: `/wallet/${file}`, download: file }
  return {
    href: `/wallet/${android ? 'android/' : ''}${found}/${file}`,
    // The AppImage updates itself in place, so a version in its name would soon be wrong.
    download: file === 'Orien-Wallet.AppImage' ? file : file.replace('Orien-Wallet', `Orien-Wallet-${found}`),
  }
}

/** Links to the newest wallet files, with the version in the address and the
 * file's name. Browsers keep a download for hours, and phones reopen an older
 * file of the same name, so one address for every version gave people the old
 * wallet after a release. Until the version is known, the plain address.
 * With `wanted` false it doesn't ask yet, for links that aren't open. */
export function useWalletFile(wanted = true): (file: WalletFile) => WalletLink {
  const [out, setOut] = useState<Versions | null>(null)
  useEffect(() => {
    if (!wanted) return
    let gone = false
    const ask = () => versions().then((found) => !gone && setOut(found))
    ask()
    // A page left open over a release asks again when it is looked at.
    const seen = () => document.visibilityState === 'visible' && ask()
    document.addEventListener('visibilitychange', seen)
    return () => {
      gone = true
      document.removeEventListener('visibilitychange', seen)
    }
  }, [wanted])
  return (file) => link(file, out)
}
