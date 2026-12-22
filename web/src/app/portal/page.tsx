import type { Metadata } from 'next'
import { PortalFrame } from '@/components/PortalFrame'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Portal: Orien Network in your browser',
  description:
    'Community, chat, OrienTube, the Orienverse, crews, collectables and more: everything on Orien Network, in your browser, with nothing to install.',
  path: '/portal/',
})

export default function PortalPage() {
  return <PortalFrame />
}
