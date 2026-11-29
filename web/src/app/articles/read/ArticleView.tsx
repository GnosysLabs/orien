'use client'

import Link from 'next/link'
import { useSearchParams } from 'next/navigation'
import { useEffect, useState } from 'react'
import { articleDate, pictureOf, type Article } from '@/lib/articles'

/** One article: its cover, title and date, the words, and its X link. */
export function ArticleView() {
  // /articles/NAME/, read from the browser's own address (the web server
  // sends every such address to this one page), or ?a=NAME.
  const params = useSearchParams()
  const [slug, setSlug] = useState<string | null>(null)
  const [article, setArticle] = useState<Article | null>(null)
  const [trouble, setTrouble] = useState('')
  useEffect(() => {
    const path = window.location.pathname.replace(/\/$/, '')
    const fromPath = path.startsWith('/articles/') && path !== '/articles/read' ? decodeURIComponent(path.slice('/articles/'.length)) : ''
    setSlug(fromPath || params.get('a') || '')
  }, [params])

  useEffect(() => {
    if (slug === null) return
    if (!slug) return setTrouble('There is no article here.')
    fetch(`/api/market/articles/${encodeURIComponent(slug)}`)
      .then((r) => (r.status === 404 ? Promise.reject(new Error('This article isn’t here. It may have been taken down.')) : r.ok ? r.json() : Promise.reject(new Error(`The article didn't load (${r.status}). Try again in a moment.`))))
      .then((a: Article) => {
        setArticle(a)
        document.title = `${a.title} · Orien`
      })
      .catch((e: Error) => setTrouble(e.message))
  }, [slug])

  const back = (
    <Link href="/articles/" className="inline-flex h-9 items-center rounded-lg border border-line px-3 text-sm font-semibold text-muted transition hover:bg-raised hover:text-ink">
      ← All articles
    </Link>
  )
  if (trouble)
    return (
      <div className="flex flex-col items-start gap-6">
        {back}
        <p className="text-muted">{trouble}</p>
      </div>
    )
  if (!article) return <div className="aspect-[2/1] animate-pulse rounded-2xl bg-surface" />

  return (
    <article>
      {back}
      <header className="mt-8">
        <p className="text-sm text-muted">{articleDate(article.published)}</p>
        <h1 className="mt-3 text-balance text-3xl font-bold leading-[1.15] tracking-tight text-ink sm:text-[42px]">{article.title}</h1>
      </header>
      {article.cover && (
        // eslint-disable-next-line @next/next/no-img-element
        <img src={pictureOf(article.cover)} alt="" className="mt-8 w-full rounded-2xl border border-line" />
      )}
      <div className="article-body mt-10" dangerouslySetInnerHTML={{ __html: article.html }} />
      {article.x_url && (
        <div className="mt-12 flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-line bg-surface p-5">
          <p className="text-sm text-muted">Also on X, to like, repost or reply.</p>
          <a
            href={article.x_url}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex h-10 items-center gap-2 rounded-[10px] border border-line bg-raised px-4 text-sm font-semibold text-ink transition hover:brightness-110"
          >
            <svg viewBox="0 0 24 24" className="h-4 w-4" aria-hidden fill="currentColor">
              <path d="M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-5.214-6.817L4.99 21.75H1.68l7.73-8.835L1.254 2.25H8.08l4.713 6.231zm-1.161 17.52h1.833L7.084 4.126H5.117z" />
            </svg>
            Open on X
          </a>
        </div>
      )}
    </article>
  )
}
