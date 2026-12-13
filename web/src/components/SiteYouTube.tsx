'use client'

import { useState } from 'react'
import { Play } from 'lucide-react'
import { send } from './Analytics'

/** A YouTube video on the site, shown like SiteVideo: the video's picture with
 * a play button until pressed, then YouTube's own player (without its cookies)
 * starts in its place. Nothing from youtube.com loads until then; the press
 * is counted (see Analytics). */
export function SiteYouTube({
  id,
  label,
  poster,
  className = '',
}: {
  id: string
  label: string
  /** Our own picture to show before play; YouTube's thumbnail when left out. */
  poster?: string
  className?: string
}) {
  const [playing, setPlaying] = useState(false)
  return (
    <div
      className={`relative aspect-video w-full overflow-hidden rounded-2xl border border-line bg-surface shadow-2xl shadow-black/40 ${className}`}
    >
      {playing ? (
        <iframe
          src={`https://www.youtube-nocookie.com/embed/${id}?autoplay=1&rel=0&modestbranding=1&playsinline=1`}
          title={label}
          allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share"
          allowFullScreen
          referrerPolicy="strict-origin-when-cross-origin"
          className="absolute inset-0 h-full w-full"
        />
      ) : (
        <button
          type="button"
          aria-label={`Play: ${label}`}
          onClick={() => {
            setPlaying(true)
            send({ t: 'play', p: `/youtube/${id}` })
          }}
          className="group absolute inset-0 h-full w-full cursor-pointer"
        >
          <img
            src={poster ?? `https://i.ytimg.com/vi/${id}/maxresdefault.jpg`}
            alt=""
            loading="lazy"
            className="absolute inset-0 h-full w-full object-cover"
          />
          <span className="absolute left-1/2 top-1/2 flex h-16 w-16 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full bg-black/55 text-white ring-1 ring-white/30 backdrop-blur-sm transition group-hover:scale-105 group-hover:bg-black/70">
            <Play className="ml-1 h-7 w-7 fill-current" aria-hidden />
          </span>
        </button>
      )}
    </div>
  )
}
