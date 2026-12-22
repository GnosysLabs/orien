'use client'

import { useEffect, useRef } from 'react'

/** The Orienverse as it moves in the wallet, recorded from it. Plays only while on screen, and
 * stays a picture for anyone who asked for less motion. */
export function VillageVideo({ className = '' }: { className?: string }) {
  const video = useRef<HTMLVideoElement>(null)
  useEffect(() => {
    const el = video.current
    if (!el || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const seen = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) void el.play().catch(() => {})
      else el.pause()
    }, { rootMargin: '200px' })
    seen.observe(el)
    return () => seen.disconnect()
  }, [])
  return (
    <video ref={video} muted loop playsInline preload="none" poster="/home/orienverse-first.webp" width={1600} height={900}
      aria-label="The Orienverse: Oriens gathered under lanterns by the river" className={className}>
      <source src="/home/orienverse.mp4" type="video/mp4" />
    </video>
  )
}
