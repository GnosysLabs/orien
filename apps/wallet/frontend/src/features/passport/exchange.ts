import { countries, validDesign, type Design } from './personal.ts';

export type Impression = { name: string; design: Design; note: string };
export type Partner = Impression & { key: string };
export type Encounter = { mine: Impression; theirs: Partner; time: number };

function sample(name: string, picture: Design['picture'], shape: Design['shape'], ink: Design['ink'],
  country: string, motto: string, note: string): Partner {
  return { key: 'demo:' + name, name, design: { picture, shape, ink, country, motto }, note };
}

// Fictional exchange partners. No country or dedication is inferred from a profile.
export const partners = [
  sample('Sakura', 'Fox', 'Arch', 'Vermilion', 'JP', 'Under the maples', 'A little fox from Kyoto for your travels.'),
  sample('Inês', 'Sailboat', 'Round', 'Atlantic', 'PT', 'Follow the tide', 'For the day we watched the same sunset.'),
  sample('Rowan', 'Owl', 'Postage', 'Plum', 'IE', 'After hours', 'For a fellow night owl.'),
  sample('Elín', 'Whale', 'Parallelogram', 'Indigo', 'IS', 'North of the waves', 'May you spot a whale on your next crossing!'),
  sample('Noor', 'Compass', 'Octagon', 'Ochre', 'MA', 'Find your north', 'Here’s to getting a little lost.'),
  sample('Davi', 'Butterfly', 'Hexagon', 'Forest', 'BR', 'Take flight', 'A butterfly from the garden.'),
  sample('Alba', 'Poppy', 'Rectangle', 'Bordeaux', 'ES', 'In bloom', 'Something for your pressed flower collection.'),
  sample('Max', 'Planet', 'Round', 'Plum', '', 'Among the stars', 'See you at the observatory.'),
  sample('Lucía', 'Mountains', 'Postage', 'Atlantic', 'PE', 'One more peak', 'Greetings from the Andes!'),
  sample('Robin', 'Rabbit', 'Round', 'Forest', 'CA', 'Stay curious', 'Glad our paths crossed.'),
  sample('Remy', 'Hot air balloon', 'Hexagon', 'Vermilion', 'FR', 'Above the clouds', 'For the next adventure.'),
  sample('Ari', 'Moon cat', 'Arch', 'Indigo', '', 'Moonlit', 'A quiet night and a clear sky.'),
];

export function sampleForProfile(id: number, name: string): Partner {
  const { design } = partners[id % partners.length]!;
  return { key: 'member:' + id, name, design: { ...design, country: '', motto: 'Sample stamp' }, note: '' };
}

export function region(stamp: Impression) {
  return countries.find(c => c.code === stamp.design.country)?.name;
}

function valid(stamp: Impression) {
  return stamp && typeof stamp.name === 'string' && typeof stamp.note === 'string'
    && stamp.note.length <= 100 && validDesign(stamp.design);
}

function storageKey(viewer: number) { return 'passport:exchange-preview:v1:' + viewer; }

export function readEncounters(viewer?: number): Encounter[] {
  if (!viewer) return [];
  const records: Encounter[] = JSON.parse(localStorage.getItem(storageKey(viewer)) ?? '[]');
  if (!Array.isArray(records) || !records.every(item => item && valid(item.mine) && valid(item.theirs)
    && typeof item.theirs.key === 'string' && Number.isFinite(new Date(item.time).getTime()))) {
    throw Error('Unreadable preview history');
  }
  return records;
}

export function nextExchange(history: Encounter[], key: string) {
  const last = [...history].reverse().find(item => item.theirs.key === key);
  return last ? last.time + 365 * 86400000 : 0;
}

// One local write captures both impressions. Cancelled and declined requests never reach here.
export function acceptPreview(viewer: number | undefined, history: Encounter[], mine: Impression, theirs: Partner) {
  const records = viewer ? readEncounters(viewer) : history;
  const time = Date.now();
  if (nextExchange(records, theirs.key) > time) throw Error('Already exchanged');
  const next = [...records, { time, mine: { ...mine, design: { ...mine.design } },
    theirs: { ...theirs, design: { ...theirs.design } } }];
  if (viewer) localStorage.setItem(storageKey(viewer), JSON.stringify(next));
  return next;
}
