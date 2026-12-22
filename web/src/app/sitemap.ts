import type { MetadataRoute } from 'next'
import { AI_AGENT_LIVE, MARKETPLACE_LIVE, SITE_URL } from '@/lib/brand'

export const dynamic = 'force-static'

/** Every page search engines should know about, most important first. */
export default function sitemap(): MetadataRoute.Sitemap {
  const pages: (readonly [string, number, MetadataRoute.Sitemap[number]['changeFrequency']])[] = [
    ['/', 1, 'weekly'],
    ['/try/', 0.9, 'weekly'],
    ['/how-it-works/', 0.9, 'monthly'],
    ...(MARKETPLACE_LIVE
      ? ([
        ] as const)
      : []),
    ['/paper/', 0.7, 'monthly'],
    ['/developers/', 0.7, 'monthly'],
    ['/developers/apps/', 0.7, 'monthly'],
    ['/developers/apps/submit/', 0.5, 'monthly'],
    ['/developers/exchanges/', 0.6, 'monthly'],
    ['/developers/validators/', 0.6, 'monthly'],
    ...(AI_AGENT_LIVE ? ([['/advanced/ai/', 0.6, 'monthly']] as const) : []),
    ['/news/randomx/', 0.6, 'yearly'],
    ['/articles/', 0.7, 'weekly'],
    ['/changelog/', 0.5, 'weekly'],
    ['/contact/', 0.4, 'yearly'],
    ['/brand/', 0.3, 'yearly'],
    ...(MARKETPLACE_LIVE ? ([['/privacy/', 0.2, 'yearly'], ['/terms/', 0.2, 'yearly']] as const) : []),
  ]
  return pages.map(([path, priority, changeFrequency]) => ({ url: `${SITE_URL}${path}`, priority, changeFrequency }))
}
