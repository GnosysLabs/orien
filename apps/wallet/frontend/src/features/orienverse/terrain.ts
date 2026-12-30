import { landscape } from './landscape.ts';
import { homeOfPlot, pathKey, type Layout, type Season, type World } from './world.ts';

type Drawing = ReturnType<typeof landscape>;
export type Land = Drawing extends Generator<unknown, infer L> ? L : never;
/** A finished drawing, and how many scenes show it. */
export interface Terrain { land: Land; key: string; keep: boolean; users: number; timer?: ReturnType<typeof setTimeout> }

/** How long a drawing nobody shows is kept for the next visit. It takes up to 58 MB. */
const KEEP = 10 * 60_000;
/** Longest stretch of drawing before the page gets a turn, in ms. */
const SLICE = 10;
/** Turns after which a home and the trees around it have stopped changing (see `growth` in landscape.ts). */
const GROWN = 44;

// One drawing a level of detail: the Orienverse page's, and the smaller one on Nexus.
const kept = new Map<number, Terrain>();

/** Everything a drawing depends on, and nothing else: the same key is the same picture. */
export function terrainKey(map: Layout, world: World, season: Season, wear: ReadonlyMap<number, number>, turn: number, detail: number) {
  const homes = world.village?.homes;
  const age = (born: number) => Math.min(turn - born, GROWN);
  const born = Object.values(homes ?? {}).map(h => h.born);
  return JSON.stringify([world.district, detail, season, !!world.village, born.length ? age(Math.min(...born)) : null,
    world.residents.map(r => [homeOfPlot(r.plot), r.plot, r.seed, homes?.[r.plot] ? age(homes[r.plot]!.born) : null]),
    // A path widens in steps, not with each walk along it.
    map.paths.map(([a, b]) => { const count = wear.get(pathKey(a, b)) ?? 0; return count < 2 ? 0 : Math.floor(Math.sqrt(count)); })]);
}

function free(terrain: Terrain) {
  clearTimeout(terrain.timer);
  for (const [detail, one] of kept) if (one === terrain) kept.delete(detail);
  // Release the large backing buffer even when WebKit delays GC.
  terrain.land.land.width = terrain.land.land.height = 0;
}

/** Shows a drawing. It stays whole until as many `leave` it. */
export function take(terrain: Terrain) {
  clearTimeout(terrain.timer);
  ++terrain.users;
  return terrain;
}
export function leave(terrain: Terrain) {
  if (--terrain.users > 0) return;
  if (![...kept.values()].includes(terrain)) free(terrain);
  else idle(terrain);
}
function idle(terrain: Terrain) {
  clearTimeout(terrain.timer);
  terrain.timer = setTimeout(() => free(terrain), terrain.keep ? KEEP : 0);
}

/** Lets the page draw and answer clicks. Unlike a timer, it isn't slowed down in between. */
const pause = () => new Promise<void>(done => {
  const { port1, port2 } = new MessageChannel();
  port1.onmessage = () => { port1.close(); done(); };
  port2.postMessage(0);
});

/**
 * The neighborhood's drawing: the one from last time where nothing in it has
 * changed, or a new one, drawn a little at a time so the page never stops.
 * Nothing if `alive` says it isn't wanted any more.
 */
export async function terrain(map: Layout, world: World, season: Season, wear: Map<number, number>, turn: number, detail: number,
  alive: () => boolean, keep: boolean): Promise<Terrain | undefined> {
  const key = terrainKey(map, world, season, wear, turn, detail);
  const last = kept.get(detail);
  if (last?.key === key) return last;
  // Two at once only where the old one is still on screen.
  if (last && !last.users) free(last);
  const drawing = landscape(map, world, season, wear, turn, detail);
  for (let step = drawing.next(), until = performance.now() + SLICE; ; step = drawing.next()) {
    if (step.done) {
      const made: Terrain = { land: step.value, key, keep, users: 0 };
      const before = kept.get(detail);
      kept.set(detail, made);
      if (before && !before.users) free(before);
      idle(made);
      return made;
    }
    if (performance.now() < until) continue;
    await pause();
    if (!alive()) { step.value.width = step.value.height = 0; return; }
    until = performance.now() + SLICE;
  }
}
