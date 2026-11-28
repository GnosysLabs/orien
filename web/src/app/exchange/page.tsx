import type { Metadata } from 'next'
import { SwapBoard } from '@/components/market/SwapBoard'
import { MarketBar } from '@/components/market/Shell'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Exchange: buy and sell ORN with SOL',
  description:
    'Live ORN / SOL order book and price chart. Buy ORN with SOL, or sell ORN for SOL, directly with another person through a trustless swap in Orien Wallet that takes about a minute.',
  path: '/exchange/',
})

export default function ExchangePage() {
  return (
    <div className="mx-auto max-w-[1100px] pb-16">
      <MarketBar />
      <SwapBoard />
    </div>
  )
}
