// Every canvas profile effect, by its shop key (the part after "effect-").
// Data rain isn't here: it's drawn by Rain.svelte, which bubbles share.
import type { Fx } from './engine.ts';
import aurora from './aurora.ts';
import blackHole from './black-hole.ts';
import bubbles from './bubbles.ts';
import caustics from './caustics.ts';
import confetti from './confetti.ts';
import constellations from './constellations.ts';
import diamondDust from './diamond-dust.ts';
import embers from './embers.ts';
import fireflies from './fireflies.ts';
import fireworks from './fireworks.ts';
import galaxy from './galaxy.ts';
import goldDust from './gold-dust.ts';
import hellfire from './hellfire.ts';
import leaves from './leaves.ts';
import nebula from './nebula.ts';
import neonHorizon from './neon-horizon.ts';
import petals from './petals.ts';
import rayShower from './ray-shower.ts';
import snowfall from './snowfall.ts';
import starfall from './starfall.ts';
import storm from './storm.ts';
import sunbeams from './sunbeams.ts';
import warp from './warp.ts';
import wisps from './wisps.ts';

export const effects: Record<string, Fx> = {
  aurora, 'black-hole': blackHole, bubbles, caustics, confetti, constellations, 'diamond-dust': diamondDust, embers,
  fireflies, fireworks, galaxy, 'gold-dust': goldDust, hellfire, leaves, nebula, 'neon-horizon': neonHorizon, petals,
  'ray-shower': rayShower, snowfall, starfall, storm, sunbeams, warp, wisps,
};
