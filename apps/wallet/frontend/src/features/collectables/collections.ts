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
