'use client'

import { useEffect, useState } from 'react'
import { ChevronLeft, Plus, Upload, Check, Film } from 'lucide-react'
import { call } from '../admin-client'

type Data = { name: string; about: string; names: string[]; covers: number[]; limit: number }
type Entry = { id?: string; data: Data; opens: number | null; revision: number; ready: number[]; versions?: Record<number, number> }
const empty: Entry = { data: { name: '', about: '', names: [], covers: [], limit: 3 }, opens: null, revision: 0, ready: [] }
const field = 'mt-1 w-full rounded-lg border border-line bg-raised/50 px-3 py-2 text-sm text-ink focus:outline-2 focus:outline-current'
const button = 'inline-flex min-h-10 items-center justify-center gap-2 rounded-xl border border-line px-4 py-2 text-sm font-semibold hover:bg-raised disabled:opacity-50'
const primary = 'inline-flex min-h-10 items-center justify-center gap-2 rounded-xl bg-ink px-4 py-2 text-sm font-semibold text-bg disabled:opacity-40'
const path = '/collectables'
const label = (n: number) => '#' + String(n).padStart(2, '0')
const errorText = (error: unknown) => error instanceof Error ? error.message : String(error)
const media = (entry: Entry, n: number, file = 'still.jpg') =>
  entry.id === '1' ? `https://orien.network/media/collectables/1/${String(n).padStart(2,'0')}.jpg` :
    `/api/admin/collectables/${entry.id}/${n}/preview/${file}?v=${entry.versions?.[n] ?? 0}`

function Cover({entry}: {entry: Entry}) {
  return (
    <div className="relative isolate flex min-h-56 items-end overflow-hidden rounded-2xl border border-line bg-zinc-900 text-white">
      <div className="absolute inset-0 -z-20 grid grid-cols-3 gap-px" aria-hidden="true">
        {[0,1,2].map(i => {
          const n = entry.data.covers[i]
          return n && entry.ready.includes(n)
            ? <img key={i} alt="" src={media(entry,n)} className="h-full min-h-0 w-full object-cover" />
            : <span key={i} className="flex justify-center bg-zinc-800 pt-9 text-white/60">{n ? label(n) : <Film size={26}/>}</span>
        })}
      </div>
      <div className="absolute inset-0 -z-10 bg-linear-to-t from-black via-black/40 to-transparent"/>
      <div className="min-w-0 p-5 wrap-anywhere">
        <h2 className="text-xl font-bold">{entry.data.name || 'Untitled collection'}</h2>
        <p className="mt-1 text-sm text-white/80">{entry.data.about}</p>
        <p className="mt-3 text-xs font-medium">{entry.data.names.length} {entry.data.names.length === 1 ? 'piece' : 'pieces'}</p>
      </div>
    </div>
  )
}

export default function Collections() {
  const [entries, setEntries] = useState<Entry[]>()
  const [draft, setDraft] = useState<Entry>()
  const [files, setFiles] = useState<Record<number, File>>({})
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [date, setDate] = useState('')
  const [dirty, setDirty] = useState(false)
  const [playing, setPlaying] = useState<number>()
  const reload = () => call<Entry[]>(path).then(setEntries).catch(e => setError(errorText(e)))
  useEffect(() => { void reload() }, [])

  function edit(entry?: Entry) {
    setDraft(entry)
    setDirty(false)
    setFiles({})
    setDate('')
    setError('')
    setPlaying(undefined)
  }
  function patch(change: Partial<Data>) {
    if (!draft) return
    setDraft({...draft, data: {...draft.data,...change}})
    setDirty(true)
  }
  function addClips(list: FileList | null) {
    if (!draft || !list?.length || busy) return
    const { data } = draft
    const offset = data.names.length
    if (offset + list.length > 999) return setError(`You can add up to ${999 - offset} more pieces.`)
    const sorted = Array.from(list).sort((a,b) => a.name.localeCompare(b.name,'en',{numeric:true}))
    const invalid = sorted.find(f => !/\.mp4$/i.test(f.name) || !f.size || f.size > 64*1024*1024)
    if (invalid) return setError(`${invalid.name} must be a non-empty MP4 up to 64 MB.`)
    const titles = sorted.map(f => f.name.replace(/\.mp4$/i,'').replace(/^\d+[-_. ]+(?=.)/,'').replaceAll('_',' '))
    const names = [...data.names, ...titles]
    // Smaller drafts repeat a cover. Fill only duplicate positions as new pieces become available.
    const covers = offset ? [...data.covers] : [1, Math.ceil((names.length+1)/2), names.length]
    let next = offset + 1
    if (offset && offset < 3) {
      covers.forEach((n,i) => {
        if (covers.indexOf(n) < i && next <= names.length) covers[i] = next++
      })
    }
    setFiles({...files, ...Object.fromEntries(sorted.map((f,i) => [offset+i+1,f]))})
    patch({ names, covers, limit: offset ? data.limit : Math.min(3,names.length) })
    setError('')
  }
  async function save() {
    if (!draft || busy) return
    setBusy('Saving draft…')
    setError('')
    try {
      const {id,revision,data} = draft
      const saved = await call<{id:string;revision:number}>(path,'POST',{id,revision,data})
      let next = {...draft,...saved}
      setDraft(next)
      setDirty(false)
      for (const [number,file] of Object.entries(files)) {
        const n = Number(number)
        setBusy(`Encoding ${label(n)} of ${data.names.length}…`)
        if (file.size > 64*1024*1024) throw new Error(`${file.name} exceeds 64 MB. Choose a smaller file.`)
        const response = await fetch(`/api/admin/collectables/${next.id}/${n}/${next.revision}`, {method:'POST',headers:{'Content-Type':'video/mp4'},body:file})
        const result = await response.json().catch(()=>({}))
        if (!response.ok || !result.revision) throw new Error(`${label(n)} · ${result.error || 'Upload failed. Reload the draft to check progress.'}`)
        next = {...next, revision:result.revision, versions:{...next.versions,[n]:result.revision}, ready:[...new Set([...next.ready,n])]}
        setDraft(next)
        setFiles(rest => { const copy = {...rest}; delete copy[n]; return copy })
      }
    } catch (e) { setError(errorText(e)) }
    finally { setBusy(''); void reload() }
  }
  async function publish() {
    if (!draft?.id || busy) return
    const opens = date ? Math.floor(Date.parse(date)/1000) : null
    if (opens !== null && (!Number.isFinite(opens) || opens <= Date.now()/1000)) return setError('Choose a future time or clear the date.')
    const when = opens ? 'on ' + new Date(opens*1000).toLocaleString() : 'now'
    if (!window.confirm(`Publish “${draft.data.name}” ${when}? The cover will be public immediately. Artwork, numbering, limit and release time will be locked.`)) return
    setBusy('Publishing…')
    setError('')
    try {
      await call(`${path}/${draft.id}/publish`,'POST',{revision:draft.revision,opens})
      edit()
      await reload()
    } catch(e) { setError(errorText(e)) }
    finally { setBusy('') }
  }

  const unsaved = dirty || Object.keys(files).length > 0
  const data = draft?.data
  const ready = draft?.ready.length ?? 0
  return (
    <main className="mx-auto max-w-[1160px] space-y-6 pb-24 pt-9 text-ink">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight">{draft ? draft.id ? 'Edit draft' : 'New collection' : 'Collectables'}</h1>
        {draft ? <button className={button} disabled={!!busy} onClick={() => { if (!unsaved || window.confirm('Leave without saving these changes?')) edit() }}><ChevronLeft size={16}/> Collections</button>
          : <button className={primary} onClick={() => edit(empty)}><Plus size={16}/> New collection</button>}
      </header>
      {error && <p role="alert" className="rounded-xl border border-stop/40 bg-stop/10 p-3 text-sm">{error}</p>}
      {draft && data ? (
        <fieldset disabled={!!busy} className="grid min-w-0 gap-7 lg:grid-cols-[1.2fr_1fr]">
          <div className="min-w-0 space-y-5">
            <label className="block text-sm">Collection name<input className={field} maxLength={90} value={data.name} onChange={e => patch({name:e.target.value})}/></label>
            <label className="block text-sm">Description<textarea className={field} maxLength={320} rows={2} value={data.about} onChange={e=>patch({about:e.target.value})}/></label>
            {data.names.length < 999 && <label className="flex cursor-pointer flex-col items-center gap-2 rounded-2xl border border-dashed border-line p-5 text-center text-sm hover:bg-raised focus-within:outline">
              <span className="inline-flex items-center gap-2 font-semibold"><Upload size={18}/> {data.names.length ? 'Add clips' : 'Choose MP4 files'}</span>
              <span className="text-xs text-muted">
                {data.names.length ? `New clips start at ${label(data.names.length+1)} in filename order. Existing pieces keep their numbers.` : 'Clips are numbered in filename order.'}
              </span>
              <span className="text-xs text-muted">MP4 · 1–30 seconds each · up to 64 MB per clip</span>
              <input className="sr-only" type="file" multiple accept="video/mp4,.mp4" onChange={e => { addClips(e.target.files); e.target.value = '' }}/>
            </label>}
            {!!data.names.length && <>
              <h2 className="font-semibold">Pieces <span className="text-sm font-normal text-muted"> · {ready}/{data.names.length} ready</span></h2>
              {data.names.map((name,i) => {
                const n=i+1
                const done=draft.ready.includes(n)
                return <div key={n} className="flex items-center gap-3">
                  <span className="text-xs text-muted">{label(n)}</span>
                  {done && <button type="button" aria-label={`Preview ${name}`} onClick={()=>setPlaying(n)}><img src={media(draft,n)} alt="" className="h-10 w-16 rounded-lg object-cover" loading="lazy"/></button>}
                  <div className="min-w-0 flex-1">
                    <input className={field} aria-label={`Piece ${n} title`} maxLength={90} value={name} onChange={e=>patch({names:data.names.map((v,j)=>j===i?e.target.value:v)})}/>
                    {files[n] && <p className="truncate pt-1 text-xs text-muted">{files[n].name}</p>}
                  </div>
                  <label className="cursor-pointer text-xs underline focus-within:outline">{done?'Replace':'Choose'}
                    <input type="file" className="sr-only" accept="video/mp4" onChange={e=>{const file=e.target.files?.[0];if(file)setFiles({...files,[n]:file})}}/>
                  </label>
                </div>
              })}
            </>}
          </div>
          <aside className="space-y-4 self-start lg:sticky lg:top-20">
            <Cover entry={draft}/>
            {playing && <video controls autoPlay muted playsInline className="aspect-video max-h-52 w-full rounded-xl bg-black" src={media(draft,playing,'large.mp4')}/>}
            {!!data.names.length && <>
              <div className="grid grid-cols-3 gap-2">
                {['Left','Center','Right'].map((caption,i)=><label className="min-w-0 text-xs" key={caption}>{caption}
                  <select value={data.covers[i]} className={field} onChange={e=>patch({covers:data.covers.map((v,j)=>i===j?Number(e.target.value):v)})}>
                    {data.names.map((name,j)=><option key={j} value={j+1}>{label(j+1)} {name}</option>)}
                  </select>
                </label>)}
              </div>
              <label className="block text-sm">Pieces per collector<input className={field} type="number" min={1} max={data.names.length} value={data.limit} onChange={e=>patch({limit:Number(e.target.value)})}/></label>
            </>}
            <button className={primary} disabled={!unsaved || !data.name.trim() || !data.names.length} onClick={save}><Check size={16}/>{busy || (Object.keys(files).length ? 'Save draft and process videos' : 'Save draft')}</button>
            {draft.id && ready===data.names.length && !unsaved && !busy && <div className="space-y-3 border-t border-line pt-4">
              <label className="block text-sm">Release time (local) · optional<input className={field} type="datetime-local" value={date} onChange={e=>setDate(e.target.value)}/></label>
              <p className="text-xs text-muted">Leave the date blank to publish immediately. Scheduling shows the cover now and opens the gallery at launch. The owner sets prices in the wallet after launch.</p>
              <button className={button} onClick={publish}>{date?'Schedule release':'Publish now'}</button>
            </div>}
          </aside>
        </fieldset>
      ) : (
        <div className="grid gap-5 md:grid-cols-2">
          {!entries && !error && <p role="status">Loading collections…</p>}
          {entries?.map(entry => <article key={entry.id}>
            <Cover entry={entry}/>
            <div className="flex min-h-14 items-center justify-between gap-3 text-sm text-muted">
              {entry.opens===null ? <><span>Draft · {entry.ready.length}/{entry.data.names.length} ready</span><button className={button} onClick={()=>edit(entry)}>Edit draft</button></>
                : <span>{entry.opens>Date.now()/1000?'Scheduled · '+new Date(entry.opens*1000).toLocaleString():'Published'} · {entry.data.limit} per collector</span>}
            </div>
          </article>)}
        </div>
      )}
    </main>
  )
}
