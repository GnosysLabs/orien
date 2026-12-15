// What the Market needs to draw Oriens the way this app does (see
// scripts/pet-faces.ts and crates/market/src/pet_face.rs).
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { drawOrien, looks, type Stage } from '../src/features/pets/orien.ts';
import { PIECES, type Outfit } from '../src/features/pets/outfits.ts';

export const MARKET = new URL('../../../../crates/market/src/', import.meta.url);
const PETS = new URL('../src/features/pets/', import.meta.url);

/** orien.ts and outfits.ts as one plain script that gives `orien`, with
 *  its `drawOrien` and `looks`. */
export function drawScript() {
  const plain = (file: string) => (stripTypeScriptTypes(readFileSync(new URL(file, PETS), 'utf8'), { mode: 'strip' }) as string)
    .replace(/^import .*$/gm, '')
    .replace(/^export /gm, '')
    .replace(/[ \t]+$/gm, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  return '// Made by apps/wallet/frontend/scripts/pet-faces.ts from the app\'s orien.ts\n'
    + '// and outfits.ts, types taken out. Never edit it here: change those, then run\n'
    + '// the script. The Market runs it to draw Orien faces (pet_face.rs).\n'
    + 'var orien = (() => {\nconst { dress } = (() => {\n'
    + plain('outfits.ts')
    + '\nreturn { dress };\n})();\n'
    + plain('orien.ts')
    + '\nreturn { drawOrien, looks };\n})();\n';
}

const STAGES: Stage[] = ['Visitor', 'Regular', 'Local', 'Legend'];

/** A face as the Market asks for it: close up, still, its gradients'
 *  names made "orien" (they count up as faces are drawn). */
export const faceSvg = (seed: number, stage: Stage, outfit: Outfit | null) =>
  drawOrien(seed, { stage, close: true, still: true, outfit }).replace(/orien\d+/g, 'orien');

/** Seeds spread over every coat, shape, eyes, mouth, ears and mark, and
 *  every hat, face and neck piece, each close up at a stage, with the
 *  SHA-256 of the markup. */
export function faceCases() {
  const seeds: number[] = [];
  const seen = new Set<string>();
  let x = 0x2545f491;
  const next = () => (x = (Math.imul(x, 1103515245) + 12345) >>> 0);
  for (let i = 0; i < 4000; i++) {
    const seed = next(), t = looks(seed);
    const kinds = [`pal ${t.pal.rare ?? t.pal.b}`, `shape ${t.shape}`, `eyes ${t.eyes}`, `mouth ${t.mouth}`, `ears ${t.ears}`, `mark ${t.mark}`];
    if (seeds.length < 120 || kinds.some(k => !seen.has(k))) {
      kinds.forEach(k => seen.add(k));
      seeds.push(seed);
    }
  }
  seeds.push(0, 1, 7, 4294967295);
  // Every piece, on Oriens of each shape, alone and together.
  const ids = Object.keys(PIECES);
  const slotOf = (id: string) => PIECES[id]!.slot;
  const outfits: (Outfit | null)[] = seeds.map(() => null);
  ids.forEach((id, i) => { seeds.push(seeds[i * 3]!); outfits.push({ [slotOf(id)]: id }); });
  const pick = (slot: string, n: number) => ids.filter(id => slotOf(id) === slot)[n % ids.filter(id => slotOf(id) === slot).length]!;
  for (let n = 0; n < 12; n++) {
    seeds.push(seeds[n * 5 + 1]!);
    outfits.push({ hat: pick('hat', n), face: pick('face', n + 1), neck: pick('neck', n + 2), back: pick('back', n), aura: pick('aura', n) });
  }
  return seeds.map((seed, i) => {
    const stage = STAGES[i % STAGES.length]!, outfit = outfits[i] ?? null;
    return { seed, stage, outfit, sha256: createHash('sha256').update(faceSvg(seed, stage, outfit)).digest('hex') };
  });
}
