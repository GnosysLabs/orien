// The Market draws each Orien's face as a profile picture, for wallets that
// can't draw Oriens, by running orien.ts and outfits.ts (types stripped) as
// crates/market/src/pet_draw.js. When this fails, run scripts/pet-faces.ts.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { drawScript, faceCases, faceSvg, MARKET } from './pet-face-cases.ts';

const kept = (file: string) => readFileSync(new URL(file, MARKET), 'utf8');

test("the Market runs this app's current drawing code", () => {
  assert.equal(kept('pet_draw.js'), drawScript(), 'run scripts/pet-faces.ts');
  assert.deepEqual(JSON.parse(kept('pet_faces.json')).cases, faceCases(), 'run scripts/pet-faces.ts');
});

test('the script draws what the app draws', () => {
  const { drawOrien } = new Function(kept('pet_draw.js') + '\nreturn orien;')();
  for (const { seed, stage, outfit } of JSON.parse(kept('pet_faces.json')).cases.slice(0, 40)) {
    const svg = drawOrien(seed, { stage, close: true, still: true, outfit }).replace(/orien\d+/g, 'orien');
    assert.equal(svg, faceSvg(seed, stage, outfit));
  }
});
