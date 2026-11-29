'use client'

import { useEffect, useRef, useState } from 'react'
import { articleDate, articleHref, pictureName, pictureOf, type Article } from '@/lib/articles'
import { Action, call, count, usePoll } from '../admin-client'

// Articles: paste an X article's link, check what came in, fix anything the
// import missed, and post it to orien.network/articles/ and the wallet.

type Draft = { title: string; cover: string | null; body: string; x_url: string | null }

const EMPTY: Draft = { title: '', cover: null, body: '', x_url: null }

const field = 'w-full rounded-xl border border-line bg-bg px-4 text-sm text-ink placeholder:text-muted/70 focus:border-pearl/60 focus:outline-none'
const button = 'inline-flex h-10 shrink-0 items-center justify-center rounded-[10px] px-4 text-sm font-semibold transition disabled:opacity-50'
const plain = `${button} border border-line text-ink hover:bg-raised`
const primary = `${button} pearl-fill pearl-sheen font-bold hover:brightness-105`

/** A picture from the computer, as base64 for the server. */
function readPicture(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(new Error('That picture could not be read.'))
    reader.readAsDataURL(file)
  })
}

async function upload(file: File): Promise<string> {
  const found = await call<{ name: string }>('/articles/picture', 'POST', { data: await readPicture(file) })
  return found.name
}

function Editor({ start, editing, problems, onDone, onCancel }: { start: Draft; editing: Article | null; problems: string[]; onDone: (a: Article) => void; onCancel: () => void }) {
  const [draft, setDraft] = useState<Draft>(start)
  const [preview, setPreview] = useState('')
  const [busy, setBusy] = useState('')
  const [trouble, setTrouble] = useState('')
  const words = useRef<HTMLTextAreaElement>(null)
  const coverInput = useRef<HTMLInputElement>(null)
  const pictureInput = useRef<HTMLInputElement>(null)
  const set = (change: Partial<Draft>) => setDraft((d) => ({ ...d, ...change }))

  // The preview, made by the server exactly as the pages will show it.
  useEffect(() => {
    const timer = setTimeout(() => {
      call<{ html: string }>('/articles/preview', 'POST', { body: draft.body })
        .then((p) => setPreview(p.html))
        .catch(() => {})
    }, 300)
    return () => clearTimeout(timer)
  }, [draft.body])

  const addPicture = async (file: File | undefined) => {
    if (!file) return
    setBusy('picture')
    setTrouble('')
    try {
      const name = await upload(file)
      const box = words.current
      const at = box ? box.selectionStart : draft.body.length
      const insert = `\n\n![Caption](/api/market/images/${name})\n\n`
      set({ body: draft.body.slice(0, at) + insert + draft.body.slice(at) })
    } catch (e) {
      setTrouble((e as Error).message)
    }
    setBusy('')
  }

  const changeCover = async (file: File | undefined) => {
    if (!file) return
    setBusy('cover')
    setTrouble('')
    try {
      set({ cover: await upload(file) })
    } catch (e) {
      setTrouble((e as Error).message)
    }
    setBusy('')
  }

  const post = async () => {
    setBusy('post')
    setTrouble('')
    try {
      const saved = await call<Article>(editing ? `/articles/${editing.id}` : '/articles', 'POST', draft)
      onDone(saved)
    } catch (e) {
      setTrouble((e as Error).message)
    }
    setBusy('')
  }

  return (
    <section className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
      <div className="mb-6 flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-base font-bold text-ink">{editing ? `Editing “${editing.title}”` : 'New article'}</h2>
          <p className="mt-1 text-xs leading-relaxed text-muted">
            The words are Markdown: <code>## Heading</code>, <code>**bold**</code>, <code>*italic*</code>, <code>`code`</code>, a line in <code>```</code> fences for a command, <code>- </code> for a list, and <code>[words](https://…)</code> for a link. The preview shows it as the website and the app will.
          </p>
        </div>
      </div>

      {problems.length > 0 && (
        <ul className="mb-6 space-y-1 rounded-xl border border-warn/40 bg-warn/10 px-4 py-3 text-sm text-ink">
          {problems.map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      )}

      <div className="flex flex-col gap-6">
        <label className="flex flex-col gap-2">
          <span className="text-sm font-semibold text-ink">Title</span>
          <input value={draft.title} onChange={(e) => set({ title: e.target.value })} className={`${field} h-11 text-base font-semibold`} placeholder="What the article is called" />
        </label>

        <div className="flex flex-col gap-2">
          <span className="text-sm font-semibold text-ink">Cover picture</span>
          <div className="flex flex-wrap items-center gap-4">
            {draft.cover ? (
              // eslint-disable-next-line @next/next/no-img-element
              <img src={`/api/market/images/${draft.cover}`} alt="Cover" className="aspect-[5/2] w-64 rounded-xl border border-line object-cover" />
            ) : (
              <div className="flex aspect-[5/2] w-64 items-center justify-center rounded-xl border border-dashed border-line px-4 text-center text-xs text-muted">Every article needs a cover: it’s the banner on each card and atop the article</div>
            )}
            <div className="flex flex-wrap gap-3">
              <button type="button" className={plain} disabled={!!busy} onClick={() => coverInput.current?.click()}>
                {busy === 'cover' ? 'Saving…' : draft.cover ? 'Change cover' : 'Add a cover'}
              </button>
              {draft.cover && (
                <button type="button" className={plain} disabled={!!busy} onClick={() => set({ cover: null })}>
                  Remove cover
                </button>
              )}
            </div>
            <input ref={coverInput} type="file" accept="image/*" hidden onChange={(e) => void changeCover(e.target.files?.[0])} />
          </div>
        </div>

        <div className="grid gap-6 xl:grid-cols-2">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-3">
              <span className="text-sm font-semibold text-ink">Words</span>
              <button type="button" className={plain} disabled={!!busy} onClick={() => pictureInput.current?.click()}>
                {busy === 'picture' ? 'Saving…' : 'Add a picture'}
              </button>
              <input ref={pictureInput} type="file" accept="image/*" hidden onChange={(e) => void addPicture(e.target.files?.[0])} />
            </div>
            <textarea
              ref={words}
              value={draft.body}
              onChange={(e) => set({ body: e.target.value })}
              spellCheck
              className={`${field} min-h-[640px] resize-y py-3 font-mono text-[13px] leading-relaxed`}
              placeholder="Write the article here, or import it from X above."
            />
          </div>
          <div className="flex flex-col gap-2">
            <span className="text-sm font-semibold text-ink">Preview</span>
            <div className="min-h-[640px] rounded-xl border border-line bg-bg px-6 py-6">
              {draft.title && <h1 className="mb-8 text-balance text-3xl font-bold leading-tight tracking-tight text-ink">{draft.title}</h1>}
              <div className="article-body" dangerouslySetInnerHTML={{ __html: preview }} />
            </div>
          </div>
        </div>

        <label className="flex flex-col gap-2">
          <span className="text-sm font-semibold text-ink">On X</span>
          <input
            value={draft.x_url ?? ''}
            onChange={(e) => set({ x_url: e.target.value || null })}
            className={`${field} h-11`}
            placeholder="https://x.com/OrienNetwork/status/… (shown as “Also on X”; leave empty if it isn’t on X)"
          />
        </label>

        {trouble && (
          <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">
            {trouble}
          </p>
        )}

        <div className="flex flex-wrap items-center justify-end gap-3 border-t border-line pt-6">
          <button type="button" className={plain} disabled={busy === 'post'} onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className={primary} disabled={!!busy || !draft.title.trim() || !draft.body.trim() || !draft.cover} onClick={() => void post()}>
            {busy === 'post' ? 'Posting…' : editing ? 'Save changes' : 'Post'}
          </button>
        </div>
      </div>
    </section>
  )
}

export default function AdminArticlesPage() {
  const found = usePoll<{ articles: Article[] }>('/articles', 60_000)
  const [link, setLink] = useState('')
  const [importing, setImporting] = useState(false)
  const [importTrouble, setImportTrouble] = useState('')
  const [open, setOpen] = useState<{ draft: Draft; editing: Article | null; problems: string[]; key: number } | null>(null)
  const [posted, setPosted] = useState<Article | null>(null)
  const articles = found.data?.articles ?? []

  const startImport = async () => {
    setImporting(true)
    setImportTrouble('')
    setPosted(null)
    try {
      const got = await call<{ draft: Draft; problems: string[] }>('/articles/import', 'POST', { url: link.trim() })
      setOpen({ draft: got.draft, editing: null, problems: got.problems, key: Date.now() })
      setLink('')
    } catch (e) {
      setImportTrouble((e as Error).message)
    }
    setImporting(false)
  }

  return (
    <div className="mx-auto flex max-w-[1400px] flex-col gap-6 pb-16 pt-10">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-ink">Articles</h1>
          <p className="mt-1 text-xs text-muted">
            Posted to <a href="/articles/" target="_blank" rel="noopener noreferrer" className="text-ink underline underline-offset-2">orien.network/articles</a> and the wallet’s Articles.
            {found.data && ` ${count(articles.length)} posted.`}
          </p>
        </div>
      </header>

      {!open && (
        <section className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
          <h2 className="text-base font-bold text-ink">Import from X</h2>
          <p className="mt-1 text-xs leading-relaxed text-muted">Paste the link to the article’s post on X. Its title, cover, words and pictures come in for you to check; nothing is posted until you press Post.</p>
          <form
            className="mt-5 flex flex-wrap gap-3"
            onSubmit={(e) => {
              e.preventDefault()
              if (link.trim() && !importing) void startImport()
            }}
          >
            <input value={link} onChange={(e) => setLink(e.target.value)} className={`${field} h-10 min-w-[280px] flex-1`} placeholder="https://x.com/OrienNetwork/status/…" />
            <button type="submit" className={primary} disabled={importing || !link.trim()}>
              {importing ? 'Importing…' : 'Import'}
            </button>
            <button type="button" className={plain} disabled={importing} onClick={() => setOpen({ draft: EMPTY, editing: null, problems: [], key: Date.now() })}>
              Write one instead
            </button>
          </form>
          {importTrouble && (
            <div role="alert" className="mt-5 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-stop/40 bg-stop/10 px-4 py-3 text-sm text-ink">
              <span>{importTrouble}</span>
              <button type="button" className={plain} onClick={() => setOpen({ draft: { ...EMPTY, x_url: link.trim() || null }, editing: null, problems: [], key: Date.now() })}>
                Open the editor anyway
              </button>
            </div>
          )}
          {posted && (
            <p role="status" className="mt-5 rounded-xl border border-go/40 bg-go/10 px-4 py-3 text-sm text-ink">
              Posted: <a href={articleHref(posted.slug)} target="_blank" rel="noopener noreferrer" className="font-semibold underline underline-offset-2">{posted.title}</a>
            </p>
          )}
        </section>
      )}

      {open && (
        <Editor
          key={open.key}
          start={open.draft}
          editing={open.editing}
          problems={open.problems}
          onCancel={() => setOpen(null)}
          onDone={(a) => {
            setOpen(null)
            setPosted(a)
            void found.reload()
          }}
        />
      )}

      <section className="rounded-2xl border border-line bg-surface p-5 sm:p-6">
        <h2 className="mb-5 text-base font-bold text-ink">Posted</h2>
        {found.error && <p role="alert" className="text-sm text-stop">{found.error}</p>}
        {found.data && articles.length === 0 && <p className="text-sm text-muted">Nothing posted yet.</p>}
        <ul className="flex flex-col gap-4">
          {articles.map((a) => (
            <li key={a.id} className="flex flex-wrap items-center gap-5 rounded-xl border border-line bg-bg p-4">
              {a.cover ? (
                // eslint-disable-next-line @next/next/no-img-element
                <img src={pictureOf(a.cover)} alt="" className="aspect-[5/2] w-40 shrink-0 rounded-lg object-cover" />
              ) : (
                <div className="aspect-[5/2] w-40 shrink-0 rounded-lg bg-raised" />
              )}
              <div className="min-w-0 flex-1">
                <p className="truncate font-semibold text-ink">{a.title}</p>
                <p className="mt-1 text-xs text-muted">
                  {articleDate(a.published)}
                  {a.updated > a.published + 60 && ` · edited ${articleDate(a.updated)}`}
                  {a.x_url && ' · also on X'}
                </p>
              </div>
              <div className="flex shrink-0 flex-wrap gap-3">
                <a href={articleHref(a.slug)} target="_blank" rel="noopener noreferrer" className="inline-flex h-8 items-center rounded-lg border border-line px-3 text-xs font-semibold text-ink transition hover:bg-raised">
                  Open
                </a>
                <button
                  type="button"
                  className="h-8 rounded-lg border border-line px-3 text-xs font-semibold text-ink transition hover:bg-raised"
                  onClick={() => {
                    setPosted(null)
                    setOpen({ draft: { title: a.title, cover: pictureName(a.cover), body: a.markdown, x_url: a.x_url }, editing: a, problems: [], key: Date.now() })
                    window.scrollTo({ top: 0, behavior: 'smooth' })
                  }}
                >
                  Edit
                </button>
                <Action label="Remove" danger sure={`Take down “${a.title}”? It leaves the website and the app.`} path={`/articles/${a.id}/remove`} onDone={() => void found.reload()} />
              </div>
            </li>
          ))}
        </ul>
      </section>
    </div>
  )
}
