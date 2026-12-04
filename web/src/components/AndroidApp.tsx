'use client'

import { useEffect, useState } from 'react'
import { Download } from 'lucide-react'
import { AndroidInstall } from '@/components/AndroidDownload'

/** On an Android phone only: a card offering Orien Wallet for Android, which
 * opens the window showing how to install it. Hidden on every other device,
 * and until the page knows which device it is on. */
export function AndroidApp() {
  const [android, setAndroid] = useState(false)
  const [open, setOpen] = useState(false)
  useEffect(() => {
    setAndroid(/Android/.test(navigator.userAgent))
  }, [])
  if (!android) return null
  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="mx-auto mt-8 flex w-full max-w-md items-center gap-3 rounded-2xl border border-pearl/40 bg-surface p-4 text-left transition hover:border-pearl"
      >
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/iphone-app-icon.png" alt="" className="h-12 w-12 shrink-0 rounded-[11px] ring-1 ring-white/15" />
        <span className="min-w-0 flex-1">
          <span className="block font-bold text-ink">Orien Wallet for Android</span>
          <span className="block text-sm text-muted">Free, straight from us</span>
        </span>
        <span className="pearl-fill flex h-10 shrink-0 items-center gap-1.5 rounded-xl px-4 text-sm font-bold">
          <Download className="h-4 w-4" aria-hidden /> Get it
        </span>
      </button>
      {open && <AndroidInstall onClose={() => setOpen(false)} />}
    </>
  )
}
