import type { Metadata } from 'next'
import { MovedTo } from '@/components/MovedTo'

export const metadata: Metadata = { title: 'Exchanges', robots: { index: false } }

/** The old Exchange page is gone: the list of exchanges is a pop-up now. */
export default function ExchangeMovedPage() {
  return <MovedTo href="/#exchanges" />
}
