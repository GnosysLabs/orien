import type { Metadata } from 'next'
import { CrewJoin } from '@/components/market/CrewJoin'

export const metadata: Metadata = { title: 'Join a crew', robots: { index: false } }

/** Every /c/NAME/ address opens this page (the web server sends them here),
 * which reads the crew and invite code from the address. */
export default function CrewPage() {
  return (
    <div className="mx-auto max-w-[760px] pb-16 pt-5 sm:pt-7">
      <CrewJoin />
    </div>
  )
}
