import type { MetadataRoute } from 'next'
import { SITE_URL } from '@/lib/brand'

export const dynamic = 'force-static'

export default function robots(): MetadataRoute.Robots {
  return {
    rules: {
      userAgent: '*',
      allow: '/',
      // Private pages: your account, your messages, the admin dashboard.
      disallow: ['/admin/', '/api/', '/account/', '/marketplace/account/', '/marketplace/messages/', '/messages/', '/marketplace/sell/'],
    },
    // The articles' pages come and go, so the server lists them itself.
    sitemap: [`${SITE_URL}/sitemap.xml`, `${SITE_URL}/sitemap-articles.xml`],
    host: SITE_URL,
  }
}
