/** MiningChamp's "Tracked on MiningChamp" badge, linking to Orien's page
 * there. Shown beside the Synthrise badge in the site's footer and the
 * explorer's. */
export function MiningChampBadge({ className = '' }: { className?: string }) {
  return (
    <a
      href="https://miningchamp.com/pool/orien-network"
      target="_blank"
      rel="noopener noreferrer"
      className={`inline-block opacity-90 transition-opacity hover:opacity-100 ${className}`}
    >
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img
        src="https://miningchamp.com/brand/badge-tracked-dark.svg"
        alt="Tracked on MiningChamp"
        height={44}
        style={{ height: 44, width: 'auto' }}
      />
    </a>
  )
}
