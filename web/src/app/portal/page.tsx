import { createHash } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Metadata } from 'next'
import { PortalFrame } from '@/components/PortalFrame'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Portal: Orien Network in your browser',
  description:
    'Community, chat, OrienTube, the Orienverse, crews, collectables and more: everything on Orien Network, in your browser, with nothing to install.',
  path: '/portal/',
})

/** A short mark of what the Portal's files hold, for their addresses: every
 * build is a new address, so no browser goes on with an older copy. */
function build() {
  const hash = createHash('sha256')
  for (const name of ['portal.js', 'portal.css']) {
    const file = join(process.cwd(), 'public', 'portal-app', name)
    if (existsSync(file)) hash.update(readFileSync(file))
  }
  return hash.digest('hex').slice(0, 12)
}

export default function PortalPage() {
  return <PortalFrame build={build()} />
}
