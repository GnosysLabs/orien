import { countries, type Design } from './personal.ts';

export type Impression = { name: string; design: Design; note: string };
export type Partner = Impression & { key: string };
export type Encounter = { id: number; profile: string; mine: Impression; theirs: Partner; time: number };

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

export function region(stamp: Impression) {
  return countries.find(c => c.code === stamp.design.country)?.name;
}


export type StampRequest = {
  id: number; other: number; name: string; incoming: boolean; offer: Impression; expires: number;
};
export type Journal = {
  discoveries?: import('./achievements.ts').DiscoveryProgress;
  makers?: import('./achievements.ts').MakerProgress;
  orienverse?: import('./achievements.ts').OrienverseProgress;
  life?: import('./achievements.ts').LifeAwards;
  viewer: number; enabled: boolean; now: number; history: Encounter[]; requests: StampRequest[];
};
export type StampChange =
  | { action: 'send'; to: number; design: Design; note: string }
  | { action: 'accept'; id: number; design: Design; note: string }
  | { action: 'cancel' | 'decline'; id: number }
  | { action: 'saved_seal'; existing: boolean }
  | { action: 'night_shift'; district: number; ticket: string }
  | { action: 'preference'; enabled: boolean };
