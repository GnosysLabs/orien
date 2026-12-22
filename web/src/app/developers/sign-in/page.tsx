import type { Metadata } from 'next'
import { MovedTo } from '@/components/MovedTo'

export const metadata: Metadata = { title: 'Developers', robots: { index: false } }

/** Sign in with Orien Wallet is no longer offered; old links go to Developers. */
export default function SignInMovedPage() {
  return <MovedTo href="/developers/" />
}
