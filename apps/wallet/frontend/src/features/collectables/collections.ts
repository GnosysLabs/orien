// Collectables: short looping clips, grouped into collections. The files live on
// orien.network/media/collectables/<collection>/<number>.mp4,
// outside git, so a deploy of the site neither uploads nor keeps copies of them.

export const mediaBase = 'https://orien.network/media/collectables/';

export type Collection = {
  /** The folder name on the server. */
  id: string;
  name: string;
  about: string;
  count: number;
  /** The name of each piece, in order. */
  names: string[];
};

export const collections: Collection[] = [
  {
    id: '1', name: 'Genesis At The End', about: 'Thirty-five visions from the first light to the last.', count: 35,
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
export const clipUrl = (collection: string, n: number) => `${mediaBase}${collection}/large/${numbered(n)}.mp4`;
/** A piece's still: a small JPEG of its clip, for before the video comes and where nothing needs to move. */
export const stillUrl = (collection: string, n: number) => `${mediaBase}${collection}/${numbered(n)}.jpg`;
/** Animated previews use the image decoder even on phones with autoplay disabled. */
export const previewUrl = (collection: string, n: number, square: boolean, opening = false) =>
  `${mediaBase}${collection}/preview-v2/${opening ? 'start/' : ''}${square ? 'square' : 'wide'}/${numbered(n)}.webp`;
export const posterUrl = (collection: string, n: number, square: boolean) =>
  square ? `${mediaBase}${collection}/preview-v2/square/${numbered(n)}.jpg` : stillUrl(collection, n);
/** Small video used while opening the full piece or if the large video stalls. */
export const thumbUrl = (collection: string, n: number) => `${mediaBase}${collection}/small/${numbered(n)}.mp4`;
export const pieceName = (collection: Collection, n: number) => collection.names[n - 1] ?? '';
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
