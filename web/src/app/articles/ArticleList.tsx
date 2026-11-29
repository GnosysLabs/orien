'use client'

import { useEffect, useState } from 'react'
import { articleDate, articleHref, pictureOf, type ArticleCard } from '@/lib/articles'

/** Every article, newest first: the newest large, the rest in a grid. */
export function ArticleList() {
  const [articles, setArticles] = useState<ArticleCard[] | null>(null)
  const [trouble, setTrouble] = useState('')
  useEffect(() => {
    fetch('/api/market/articles')
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`The articles didn't load (${r.status}).`))))
      .then((d: { articles: ArticleCard[] }) => setArticles(d.articles))
      .catch((e: Error) => setTrouble(e.message))
  }, [])

  if (trouble) return <p className="text-sm text-muted">{trouble} Try again in a moment.</p>
  if (!articles) return <div className="aspect-[5/2] animate-pulse rounded-2xl bg-surface" />
  if (articles.length === 0) return <p className="text-muted">No articles yet. The first one is on its way.</p>

  const [first, ...rest] = articles
  return (
    <div className="flex flex-col gap-10">
      <a href={articleHref(first.slug)} className="group block overflow-hidden rounded-2xl border border-line bg-surface transition hover:border-pearl/40">
        {first.cover && (
          // eslint-disable-next-line @next/next/no-img-element
          <img src={pictureOf(first.cover)} alt="" className="aspect-[5/2] w-full object-cover" />
        )}
        <div className="p-6 sm:p-8">
          <p className="text-sm text-muted">{articleDate(first.published)}</p>
          <h2 className="mt-3 text-balance text-2xl font-bold leading-tight tracking-tight text-ink group-hover:text-pearl sm:text-3xl">{first.title}</h2>
          {first.summary && <p className="mt-4 leading-relaxed text-muted">{first.summary}</p>}
        </div>
      </a>
      {rest.length > 0 && (
        <ul className="grid gap-6 sm:grid-cols-2">
          {rest.map((a) => (
            <li key={a.id}>
              <a href={articleHref(a.slug)} className="group flex h-full flex-col overflow-hidden rounded-2xl border border-line bg-surface transition hover:border-pearl/40">
                {a.cover && (
                  // eslint-disable-next-line @next/next/no-img-element
                  <img src={pictureOf(a.cover)} alt="" loading="lazy" className="aspect-[5/2] w-full object-cover" />
                )}
                <div className="flex flex-1 flex-col p-5 sm:p-6">
                  <p className="text-sm text-muted">{articleDate(a.published)}</p>
                  <h2 className="mt-2 text-balance text-lg font-bold leading-snug text-ink group-hover:text-pearl">{a.title}</h2>
                  {a.summary && <p className="mt-3 line-clamp-3 text-sm leading-relaxed text-muted">{a.summary}</p>}
                </div>
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
