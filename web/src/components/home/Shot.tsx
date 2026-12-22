type Crop = [number, number, number, number]

/** A real picture of Orien Wallet, whole or one part of it. `crop` is the part to show, in the
 * wallet window's own points: the window is 1360 by 850. `small` is a closer part for phones,
 * where the whole would be too small to read. */
export function Shot({ name, alt, crop = [0, 0, 1360, 850], small, className = '' }: {
  name: string; alt: string; crop?: Crop; small?: Crop; className?: string
}) {
  const picture = ([x, y, w, h]: Crop, show: string) => (
    <div className={`relative overflow-hidden ${show} ${className}`} style={{ aspectRatio: `${w} / ${h}` }}>
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src={`/home/${name}.webp`}
        alt={alt}
        width={1360}
        height={850}
        loading="lazy"
        className="absolute h-auto max-w-none"
        style={{ width: `${(1360 / w) * 100}%`, left: `${(-x / w) * 100}%`, top: `${(-y / h) * 100}%` }}
      />
    </div>
  )
  return small ? <>{picture(small, 'sm:hidden')}{picture(crop, 'max-sm:hidden')}</> : picture(crop, '')
}

/** The phone app, in a plain dark frame. The whole screen has an iPhone's shape, 393 by 852: a
 * 59 point band where the phone keeps its clock, then the picture of the app, 393 by 793. */
export function Phone({ name, alt, className = '' }: { name: string; alt: string; className?: string }) {
  return (
    <div className={`rounded-[15.4%/7.25%] bg-[#26262e] p-[5px] shadow-[0_40px_80px_-20px_rgb(0_0_0/0.9)] ring-1 ring-white/15 ${className}`}>
      <div className="relative aspect-[393/852] overflow-hidden rounded-[14%/6.46%] bg-black">
        <span className="absolute left-1/2 top-[1.4%] aspect-[125/37] w-[31.8%] -translate-x-1/2 rounded-full bg-[#141418]" aria-hidden />
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src={`/home/phone-${name}.webp`} alt={alt} width={786} height={1586} loading="lazy" className="absolute inset-x-0 bottom-0 block h-auto w-full" />
      </div>
    </div>
  )
}
