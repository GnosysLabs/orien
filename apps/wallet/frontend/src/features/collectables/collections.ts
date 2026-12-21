// Genesis media retains its original static URLs. New releases use the Market media endpoint.

export const mediaBase = 'https://orien.network/media/collectables/';

export type Collection = {
  /** The folder name on the server. */
  id: string;
  name: string;
  about: string;
  count: number;
  covers: [number, number, number];
  limit: number;
  opensAt: number;
  forSale?: number;
  floor?: number | null;
  mine?: number;
  /** The name of each piece, in order. */
  names: string[];
};

// Drafts only live in the signed-in session. Never persist them with the public catalog.
export type Draft = Collection & { revision: number; ready: number[] };
export type Review = Draft & { posters: Record<number, string>; read: (n: number, file: string) => Promise<ArrayBuffer | number[]> };

// Fallback for a first offline launch or a Market that predates the catalog.
export const collections: Collection[] = [
  {
    id: '1', name: 'Genesis At The End', about: 'Thirty-five visions from the first light to the last.', count: 35, covers: [11, 20, 29], limit: 3, opensAt: 0,
    names: [
      'Contact', 'Sovereign', 'Aurelian', 'Gilded Lament', 'Release', 'Small Worlds', 'Convocation',
      'Chrysalis', 'Ember Grove', 'Afterglow', 'Velocity', 'Violet Hour', 'Inward', 'Strata', 'Borrowed Time',
      'Resonance', 'Ruin', 'Threshold', 'Soft Blindness', 'The Vessels', 'Spectrum',
      'Eclipse', 'Nocturne', 'Exhale', 'Follow', 'Haze', 'Kindling', 'Procession',
      'Custodian', 'Primordial', 'Vesper', 'Chorus of Ash', 'Union', 'Lift', 'Return',
    ],
  },
];

export const numbered = (n: number) => String(n).padStart(2, '0');
// Only server-assigned IDs and fixed file names are ever used in a media URL.
function media(id: string, n: number, file: string, genesis: string) {
  if (!Number.isInteger(n) || n < 1 || n > 999) return '';
  if (id === '1') return mediaBase + '1/' + genesis;
  return /^c[0-9a-f]{16}$/.test(id) ? `https://orien.network/api/market/collectables/media/${id}/${n}/${file}` : '';
}
export const clipUrl = (collection: string, n: number) => media(collection, n, 'large.mp4', `large/${numbered(n)}.mp4`);
/** A piece's still: a small JPEG of its clip, for before the video comes and where nothing needs to move. */
export const stillUrl = (collection: string, n: number) => media(collection, n, 'still.jpg', `${numbered(n)}.jpg`);
/** Animated previews use the image decoder even on phones with autoplay disabled. */
export const previewUrl = (collection: string, n: number, square: boolean) =>
  media(collection, n, square ? 'square.webp' : 'wide.webp', `preview-v2/${square ? 'square' : 'wide'}/${numbered(n)}.webp`);
export const posterUrl = (collection: string, n: number, square: boolean) =>
  media(collection, n, square ? 'square.jpg' : 'wide.jpg', `preview-v2/first/${square ? 'square' : 'wide'}/${numbered(n)}.webp`);
/** Small video used while opening the full piece or if the large video stalls. */
export const thumbUrl = (collection: string, n: number) => media(collection, n, 'small.mp4', `small/${numbered(n)}.mp4`);
export const pieceName = (collection: Collection, n: number) => collection.names[n - 1] ?? '';
export const itemsOf = (collection: Collection) => Array.from({ length: collection.count }, (_, i) => i + 1);

// The desktop bridge protects integer prices by sending decimal strings.
// Phones send JSON numbers. Both are already in the smallest ORN units.
const maxPrice = 1_000_000 * 1e9;
export function priceUnits(value: unknown): number | undefined {
  const units = typeof value === 'string' && /^[1-9][0-9]{0,15}$/.test(value) ? Number(value) : value;
  return typeof units === 'number' && Number.isSafeInteger(units) && units > 0 && units <= maxPrice ? units : undefined;
}

/** ORN's smallest units as a plain amount: 5000000000 is "5", 1500000000 is "1.5". */
export function toOrn(value: number | string) {
  const units = priceUnits(value);
  if (units === undefined) return '—';
  const whole = Math.floor(units / 1e9);
  const fraction = String(units % 1e9).padStart(9, '0').replace(/0+$/, '');
  return fraction ? `${whole}.${fraction}` : String(whole);
}

/** An amount typed in ORN, as smallest units, or undefined when it isn't a price. */
export function fromOrn(text: string) {
  const match = /^(\d{1,7})(?:\.(\d{1,9}))?$/.exec(text.trim());
  if (!match) return undefined;
  const units = Number(match[1]) * 1e9 + Number((match[2] ?? '').padEnd(9, '0'));
  return priceUnits(units);
}
