import type { Pet } from '../services/pets.ts';
import { size, type World, type Resident } from '../features/orienverse/world.ts';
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
export function sampleWorld(pet: Pet | null, district = 0, people: NonNullable<Resident['owner']>[] = []): World {
  const residents: Resident[] = [];
  const mine = pet ? 1 : null;
  for (let i = 0; i < (district ? 13 : size); ++i) {
    const plot = district * size + i + 1;
    const person = people[plot - 1];
    const owner = person ? { name: person.name, picture: person.picture, look: person.look } : { name: 'neighbor_' + plot };
    if (plot === 1) {
      if (pet) residents.push({ plot, name: pet.name, owner, seed: pet.seed, stage: pet.stage, outfit: outfitNow() });
      continue;
    }
    const outfit: Outfit = {};
    for (const item of styles[i]!.split(' ')) outfit[PIECES[item]!.slot] = item;
    residents.push({ plot, seed: plot, name: names[plot - 1]!, owner, stage: i % 7 ? 'Regular' : 'Legend', outfit });
  }
  return { layout: 1, time: Date.now(), district, districts: 2, mine, residents };
}
