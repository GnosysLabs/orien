// Articles: Orien's posts, written on X and posted from the dashboard (see
// crates/market/src/articles.rs). The same API feeds the wallet's reader.

export type ArticleCard = {
  id: number
  slug: string
  title: string
  summary: string
  /** The cover's full address (https://orien.network/api/market/images/NAME). */
  cover: string | null
  /** When it was posted, in seconds since 1970. */
  published: number
  x_url: string | null
}

export type Article = ArticleCard & {
  updated: number
  url: string
  /** The words as HTML, made by the server from the Markdown. */
  html: string
  markdown: string
}

export const articleHref = (slug: string) => `/articles/${encodeURIComponent(slug)}/`

/** "28 November 2026". */
export const articleDate = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' })

/** A picture's address on this site, from the full one the API gives. */
export const pictureOf = (url: string | null) => (url ? url.replace(/^https?:\/\/[^/]+(?=\/api\/market\/images\/)/, '') : '')

/** A picture's name, from its full address. */
export const pictureName = (url: string | null) => (url ? (url.split('/').pop() ?? null) : null)
