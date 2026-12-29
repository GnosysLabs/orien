import type { AppsClient, Installed, Listing } from '../services/apps.ts';

const picture = (width: number, height: number, from: string, to: string, mark: string) => 'data:image/svg+xml,' + encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="100%" height="100%" fill="url(#g)"/><text x="50%" y="54%" font-size="${height / 2}" text-anchor="middle" dominant-baseline="middle">${mark}</text></svg>`);

/** Mini apps for the offline preview: a small Discover, and one of its apps already added. */
export function sampleApps(): AppsClient {
  const list = ([['voxel-racer', 'Voxel Racer', 'Race your friends over floating islands.', 'games', 'jules', '#ff9a5a', '#7a3cff', '🏎️'],
    ['tiny-tower', 'Tiny Tower', 'Stack floors as high as you can.', 'games', 'river', '#4fc3a1', '#1d4f7a', '🏗️']] as const)
    .map(([id, name, description, category, developer, from, to, mark]) => ({ from, to, mark, listing: { id, name, description, category, about: description, version: '1.2.0',
      permissions: ['pay'], servers: [], size: 2_400_000, developer: { name: developer },
      icon: `/api/market/apps/${id}/1.2.0/asset/icon.png`, screenshots: [`/api/market/apps/${id}/1.2.0/asset/shot.png`] } satisfies Listing }));
  const said: Record<string, string> = { 'voxel-racer': 'Fahre mit Freunden Rennen über schwebende Inseln.', 'tiny-tower': 'Staple Stockwerke, so hoch du kannst.' };
  let mine = ['tiny-tower'];
  const artwork = async (path: string) => {
    const found = list.find(app => path.includes(`/${app.listing.id}/`));
    if (!found) throw 'unavailable';
    return path.endsWith('icon.png') ? picture(128, 128, found.from, found.to, found.mark) : picture(960, 540, found.from, found.to, found.mark);
  };
  return {
    async library() {
      const apps: Installed[] = await Promise.all(mine.map(async id => {
        const { listing } = list.find(app => app.listing.id === id)!;
        return { ...listing, icon_data: await artwork(listing.icon), dev: false };
      }));
      return { apps, developer: false };
    },
    discover: async () => list.map(app => app.listing),
    artwork,
    // Only German is written here, to see a card change language.
    async words(lang, ids, about) {
      const words = (id: string) => lang === 'de' ? said[id] ?? null : null;
      return { descriptions: Object.fromEntries(ids.map(id => [id, words(id)])), about: about ? { [about]: words(about) } : {} };
    },
    sync: async () => false,
    async reorder(ids) { mine = ids; },
    folder: async () => null,
    async manage(kind, id) { if (kind === 'add') mine = [...new Set([...mine, id])]; else if (kind === 'remove') mine = mine.filter(app => app !== id); },
  };
}
