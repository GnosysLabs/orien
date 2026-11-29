import type { Metadata } from 'next'
import { Suspense } from 'react'
import { ArticleView } from './ArticleView'

export const metadata: Metadata = { title: 'Article' }

/** Every /articles/NAME/ address opens this page (the web server sends them
 * here), which reads the article's name from the address. */
export default function ArticlePage() {
  return (
    <div className="mx-auto max-w-[720px] pb-16 pt-5 sm:pt-7">
      <Suspense>
        <ArticleView />
      </Suspense>
    </div>
  )
}
