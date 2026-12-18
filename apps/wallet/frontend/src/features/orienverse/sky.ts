import { turnSeconds, type Weather } from './world.ts';

// How much of each ingredient the sky holds, from 0 to 1. Weather is still
// chosen per turn, but the picture eases between turns like real weather:
// clouds gather before the first drops, rain starts light and gets heavier,
// lightning waits until a storm is established, and fog rolls in slowly.
export type Sky = { cloud: number; rain: number; storm: number; fog: number; snow: number; wind: number };
const calm: Sky = { cloud: 0, rain: 0, storm: 0, fog: 0, snow: 0, wind: 0 };
export const skies: Record<Weather, Sky> = {
  clear: calm,
  wind: { ...calm, cloud: 0.1, wind: 1 },
  rain: { ...calm, cloud: 0.7, rain: 0.65, wind: 0.15 },
  storm: { ...calm, cloud: 1, rain: 1, storm: 1, wind: 1 },
  snow: { ...calm, cloud: 0.25, snow: 1 },
  fog: { ...calm, cloud: 0.15, fog: 1 },
};
// Seconds either side of a turn boundary that a change takes.
export const transition = 30;
type Span = readonly [number, number];
const arriving: Record<keyof Sky, Span> = {
  cloud: [0, 0.6],
  wind: [0.1, 0.7],
  fog: [0, 1],
  rain: [0.3, 1],
  snow: [0.25, 1],
  storm: [0.55, 1],
};
const leaving: Record<keyof Sky, Span> = {
  rain: [0, 0.7],
  snow: [0, 0.7],
  storm: [0, 0.45],
  wind: [0.3, 0.9],
  cloud: [0.4, 1],
  fog: [0, 1],
};
const ease = (v: number) => {
  const t = Math.max(0, Math.min(1, v));
  return t * t * (3 - 2 * t);
};
export function blend(from: Weather, to: Weather, progress: number): Sky {
  const a = skies[from],
    b = skies[to];
  if (from === to || progress <= 0) return a;
  if (progress >= 1) return b;
  const sky = { ...calm };
  for (const key of Object.keys(calm) as (keyof Sky)[]) {
    const [start, end] = (b[key] > a[key] ? arriving : leaving)[key];
    sky[key] = a[key] + (b[key] - a[key]) * ease((progress - start) / (end - start));
  }
  return sky;
}

// `weatherOf` returns undefined for a turn that isn't known yet. A change into
// an unannounced turn then starts at the boundary instead of jumping halfway.
export function skyAt(
  seconds: number,
  weatherOf: (turn: number) => Weather | undefined,
  announced: (turn: number) => boolean = () => true,
): Sky {
  const turn = Math.floor(seconds / turnSeconds);
  const t = seconds - turn * turnSeconds;
  const now = weatherOf(turn) ?? 'clear';
  if (t < transition) {
    const before = weatherOf(turn - 1);
    if (!before) return skies[now];
    return announced(turn)
      ? blend(before, now, (t + transition) / (2 * transition))
      : blend(before, now, t / transition);
  }
  if (t > turnSeconds - transition) {
    const next = weatherOf(turn + 1);
    if (next) return blend(now, next, (t - turnSeconds + transition) / (2 * transition));
  }
  return skies[now];
}
