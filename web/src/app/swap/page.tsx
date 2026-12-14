import type { Metadata } from 'next'
import { MovedTo } from '@/components/MovedTo'

export const metadata: Metadata = { title: 'Exchange', robots: { index: false } }

/** Buying and selling ORN is the Exchange now; old links go there. */
export default function SwapMovedPage() {
  return <MovedTo href="/#exchanges" />
}
