import type { Metadata } from 'next'
import { MovedTo } from '@/components/MovedTo'

export const metadata: Metadata = { title: 'Orien Wallet', robots: { index: false } }

/** The Portal closed: everything it showed is in Orien Wallet. Old links go to the download. */
export default function PortalPage() {
  return <MovedTo href="/try/" />
}
