/** Synthrise's "Listed on synthrise" badge, linking to Orien's page there.
 * Shown in the site's footer and the explorer's. */
export function SynthriseBadge({ className = '' }: { className?: string }) {
  return (
    <a
      href="https://synthrise.xyz/coin/orien"
      target="_blank"
      rel="noopener"
      className={`inline-block opacity-90 transition-opacity hover:opacity-100 ${className}`}
    >
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src="https://synthrise.xyz/brand/synthrise-badge-dark.svg"
        alt="Listed on synthrise"
        height={44}
        style={{ height: 44, width: 'auto' }}
      />
    </a>
  )
}
