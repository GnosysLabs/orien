import type { HomePet, Pet } from '../services/pets.ts';
import {
  sites,
  localPeriod,
  type Chronicle,
  type Projects,
  type Project,
  size,
  type World,
  type Resident,
} from '../features/orienverse/world.ts';
import { outfitNow } from './wardrobe.ts';
import { PIECES, type Outfit } from '../features/pets/outfits.ts';

const names =
  'Pip Moss Lulu Sol Boba Wren Nori Fig LyraBlue Taro Sunny Kiki Mio Plum Maple Pebble Poppy Finn Coco Kiwi Basil Fennel Dot Rain Puck Miso Hazel Mochi Peach Olive Clover Blue Bean Honey Acorn Milo Lark Gem Fizz Snow Echo Pearl Jelly Dew Pudding Lily Ash Biscuit Moon Oat Ivy Ember Bud Sprig Fern Skip Koi Bee Lyra Orbit Dune Rue Mist Star'.split(
    ' ',
  );
const styles = [
  'neck-scarf back-backpack',
  'face-glasses neck-bow',
  'hat-wizard neck-pendant aura-sparkles',
  'hat-crown back-cape',
  'hat-party aura-notes',
  'hat-beanie neck-scarf',
  'neck-pearls back-feathers',
  'back-jetpack face-visor',
  'hat-flowers aura-hearts',
  'face-shades neck-medal',
  'face-mask back-cape',
  'hat-halo back-feathers',
  'hat-crown back-cape neck-medal',
  'hat-flowers neck-bow back-fairy',
  'neck-bell',
  'hat-beanie face-glasses neck-scarf',
  'face-stars aura-notes',
  'back-bat neck-pendant',
  'neck-pearls aura-moon',
  'face-monocle neck-bow',
  'back-backpack hat-party',
  'hat-wizard aura-moon',
  'neck-scarf back-jetpack',
  'hat-flowers aura-hearts',
  'back-fairy neck-pendant',
  'neck-medal aura-blocks',
  'hat-party neck-bow',
  'back-feathers neck-bell',
  'neck-scarf',
  'hat-halo face-visor back-jetpack',
  'back-bat neck-pearls',
  'face-glasses back-backpack',
  'neck-bell aura-hearts',
  'face-shades',
  'hat-crown neck-pearls',
  'face-stars back-fairy',
  'neck-bow hat-beanie',
  'neck-pendant aura-sparkles',
  'hat-wizard back-bat',
  'hat-flowers',
];

// Offline preview only. Nova follows the preview owner's wardrobe in Messages.
export function sampleWorld(pet: Pet | null, district = 0, people: NonNullable<Resident['owner']>[] = [], home: HomePet[] = []): World {
  const residents: Resident[] = [];
  const mine = pet ? 1 : null;
  // As the Market does: three Oriens to a house, the one in Messages first,
  // and each house on its own spot. A second house goes on plot 7.
  const yours = pet ? [{ name: pet.name, seed: pet.seed, stage: pet.stage, outfit: outfitNow() as Outfit | undefined }, ...home] : [];
  const houses = [1, 7, 12, 19].slice(0, Math.max(pet ? 1 : 0, Math.ceil(yours.length / 3)));
  for (let i = 0; i < (district ? 13 : size); ++i) {
    const plot = district * size + i + 1;
    const person = people[plot - 1];
    const owner = person
      ? { name: person.name, picture: person.picture, look: person.look }
      : { name: 'neighbor_' + plot };
    const house = district ? -1 : houses.indexOf(plot);
    if (plot === 1 || house > 0) {
      const [first, ...mates] = yours.slice(house * 3, house * 3 + 3);
      const me = people[0] ? { name: people[0].name, picture: people[0].picture, look: people[0].look } : owner;
      if (first) residents.push({ plot, house, name: first.name, owner: me, seed: first.seed, stage: first.stage, outfit: first.outfit,
        housemates: mates.map(h => ({ name: h.name, seed: h.seed, stage: h.stage, outfit: h.outfit })) });
      continue;
    }
    const outfit: Outfit = {};
    for (const item of styles[i]!.split(' ')) outfit[PIECES[item]!.slot] = item;
    // A few neighbours have more than one Orien at home.
    const housemates = i % 4 === 2 ? [{ name: names[(plot + 20) % names.length]!, seed: plot * 97, stage: 'Local' as const }]
      : i % 9 === 4 ? [{ name: names[(plot + 9) % names.length]!, seed: plot * 61, stage: 'Visitor' as const },
        { name: names[(plot + 30) % names.length]!, seed: plot * 13, stage: 'Regular' as const }] : undefined;
    residents.push({ plot, seed: plot, name: names[plot - 1]!, owner, stage: i % 7 ? 'Regular' : 'Legend', outfit, ...housemates && { housemates } });
  }
  const time = Date.now(),
    turn = Math.floor(time / 90000);
  const homes: Chronicle['homes'] = {};
  const trails: Chronicle['trails'] = [];
  const [a, b, c, d, e] = residents;
  if (a && b) {
    a.friends = [{ kind: 'best', plot: b.plot }];
    b.friends = [{ kind: 'best', plot: a.plot }];
  }
  for (const p of residents) {
    const n = p.plot % 5;
    homes[p.plot] = {
      born: turn - (p === d ? 1 : 42 + n * 4),
      collection:
        p === d
          ? {}
          : {
              festival: n + 1,
              derby: n + 1,
              garden: n,
              music: n + 1,
              meteors: 4,
              flowers: n + 2,
              bakery: n,
              mill: n + 1,
            },
    };
  }
  for (let i = 1; i <= 8; i++)
    for (const p of localPeriod(turn - i, residents).plans)
      if (p.plot !== d!.plot && p.kind !== 'sleep' && p.kind !== 'shelter')
        trails.push([turn - i, p.plot, p.kind, null]);
  const news: Chronicle['news'] = [
    { kind: 'arrival', plot: d!.plot, turn: turn - 1 },
    { kind: 'best', plot: a!.plot, peer: b!.plot, turn: turn - 2 },
    { kind: 'catch', plot: c!.plot, turn: turn - 3 },
    { kind: 'festival', plot: e!.plot, turn: turn - 5 },
    { kind: 'derby', plot: b!.plot, turn: turn - 8 },
    { kind: 'meteors', plot: c!.plot, turn: turn - 10 },
    { kind: 'chase', plot: a!.plot, peer: b!.plot, turn: turn - 14 },
  ];
  const projects: Projects = {
    day: Math.floor(turn / 8),
    helped: false,
    items: (Object.keys(sites) as Project[]).map((kind, i) => {
      const goal = [6, 8, 10, 12, 16][i]!,
        progress = [6, 7, 10, 5, 16][i]!;
      return { kind, goal, progress, finished: progress === goal ? turn - 12 : null };
    }),
  };
  return { layout: 1, time, district, districts: 2, mine, houses, residents, village: { homes, trails, news, projects } };
}
