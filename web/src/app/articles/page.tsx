import type { Metadata } from 'next'
import { pageMeta } from '@/lib/seo'
import { ArticleList } from './ArticleList'

export const metadata: Metadata = pageMeta({
  title: 'Articles',
  description: 'News, guides and what is new in Orien Wallet, from the Orien team.',
  path: '/articles/',
})

export default function ArticlesPage() {
  return (
    <div className="mx-auto max-w-[920px] pb-16">
      <header className="pb-10 pt-5 sm:pt-7">
        <p className="mb-4 text-xs font-semibold uppercase tracking-[0.2em] text-muted">Articles</p>
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">News from Orien</h1>
        <p className="mt-6 text-lg leading-relaxed text-muted">What&rsquo;s new in Orien Wallet and on the network, and how to get the most from it.</p>
      </header>
      <ArticleList />
    </div>
  )
}
