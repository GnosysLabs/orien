import { dice, districtOf, size, type Resident } from './world.ts';

type Area = 'bedroom' | 'lounge' | 'workshop';
export type Bay = {
  area: Area;
  wall: 'gallery' | 'window' | 'hearth';
  left: number;
  width: number;
  top: number;
  floor: number;
  bottom: number;
  center: number;
};

const areas: Area[] = ['bedroom', 'lounge', 'workshop'];

// Use the permanent plot, never a resident's index in a viewer's filtered list.
// A stride coprime to 40 gives every cottage in a district a different
// combination of area order and bedroom width, even for identical seeds.
export function cottagePlan({ plot, seed }: Pick<Resident, 'plot' | 'seed'>) {
  const district = districtOf(plot);
  const rank = ((plot - 1) * 7 + dice(district * 7919).r(size)) % size;
  const order = areas.slice();
  const first = order.splice(rank % 3, 1)[0]!;
  if (rank % 6 >= 3) order.reverse();
  order.unshift(first);

  const mixed = Math.imul(seed ^ Math.imul(plot, 0x45d9f3b), 0x85ebca6b);
  const { r, pick } = dice(mixed ^ (mixed >>> 16));
  const widths = { bedroom: 100 + 2 * Math.floor(rank / 6), lounge: 122 + 2 * r(10), workshop: 82 + 2 * r(9) };
  const hearth = pick(['lounge', 'workshop'] as const);
  const window = pick(areas.filter((area) => area !== hearth));
  const recess = r(3);
  let width = 0;
  const bays = order.map((area, i): Bay => {
    const left = width;
    width += widths[area];
    const top = i === recess ? 0 : 6 + 2 * r(9);
    const floor = top + 72 + 2 * r(4);
    const depth = area === 'lounge' ? 90 : area === 'workshop' ? 74 : 68;
    return {
      area,
      left,
      top,
      floor,
      width: widths[area],
      center: left + widths[area] / 2,
      bottom: floor + depth + 2 * r(7),
      wall: area === hearth ? 'hearth' : area === window ? 'window' : 'gallery',
    };
  });
  const bedroom = bays.find((b) => b.area === 'bedroom')!;
  const lounge = bays.find((b) => b.area === 'lounge')!;
  const workshop = bays.find((b) => b.area === 'workshop')!;
  const side = r(2) ? 1 : -1;
  const bedX = bedroom.center - side * (12 + r(3));
  const seat = 30 + r(5);
  const rugX = lounge.center + r(7) - 3;
  const rugY = lounge.bottom - 36 - r(4);
  const seatSkew = r(13) - 6;
  return {
    bays,
    width,
    height: Math.max(...bays.map((b) => b.bottom)),
    bed: { x: bedX, y: bedroom.bottom - 20 - r(5), lampX: bedX + side * 47 },
    bench: { x: workshop.center + (r(2) ? 1 : -1) * (5 + r(4)), y: workshop.bottom - 10 - r(6) },
    rug: { x: rugX, y: rugY, radius: lounge.width / 2 - 6, shape: pick(['oval', 'runner', 'diamond'] as const) },
    seats: [
      { x: rugX - seat, y: rugY + seatSkew },
      { x: rugX + seat, y: rugY - seatSkew },
    ],
    quilt: r(3),
    wood: r(3),
    panes: 2 + r(3),
    wallpaper: r(3),
    readingSeat: r(2),
  };
}
