import type { Metadata } from 'next'
import { EarnView } from '@/components/market/EarnView'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Earn 10 free ORN',
  description:
    'Post about Orien on X and get 10 ORN, the quantum-proof cryptocurrency you can mine on your own computer, in your verified wallet.',
  path: '/xpromo/',
  image: { url: '/og-earn-coins.jpg', width: 1200, height: 630, alt: 'Earn 10 free ORN' },
})

export default function EarnPage() {
  return (
    <div className="mx-auto max-w-[760px] pb-16">
      <EarnView />
    </div>
  )
}
