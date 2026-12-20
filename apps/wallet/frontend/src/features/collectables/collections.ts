// Collectables: short looping clips, grouped into collections. The files live on
// orien.network/media/collectables/<collection>/<number>.mp4,
// outside git, so a deploy of the site neither uploads nor keeps copies of them.
// Owner and price arrive with the buy and sell step; for now this is a gallery.

export const mediaBase = 'https://orien.network/media/collectables/';

export type Collection = {
  /** The folder name on the server. */
  id: string;
  name: string;
  about: string;
  count: number;
};

export const collections: Collection[] = [
  { id: '1', name: 'Collection 1', about: 'Thirty-five short loops of light, wings and wonder.', count: 35 },
];

export const numbered = (n: number) => String(n).padStart(2, '0');
export const clipUrl = (collection: string, n: number) => `${mediaBase}${collection}/large/${numbered(n)}.mp4`;
/** The small 600-wide loop used in the grid, so the page fills fast. */
export const thumbUrl = (collection: string, n: number) => `${mediaBase}${collection}/small/${numbered(n)}.mp4`;
export const itemsOf = (collection: Collection) => Array.from({ length: collection.count }, (_, i) => i + 1);

/** ORN's smallest units as a plain amount: 5000000000 is "5", 1500000000 is "1.5". */
export function toOrn(units: number) {
  const whole = Math.floor(units / 1e9);
  const fraction = String(units % 1e9).padStart(9, '0').replace(/0+$/, '');
  return fraction ? `${whole}.${fraction}` : String(whole);
}

/** An amount typed in ORN, as smallest units, or undefined when it isn't a price. */
export function fromOrn(text: string) {
  const match = /^(\d{1,7})(?:\.(\d{1,9}))?$/.exec(text.trim());
  if (!match) return undefined;
  const units = Number(match[1]) * 1e9 + Number((match[2] ?? '').padEnd(9, '0'));
  return units > 0 && units <= 1e6 * 1e9 ? units : undefined;
}
