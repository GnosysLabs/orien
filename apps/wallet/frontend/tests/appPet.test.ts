import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';
import { drawOrien } from '../src/features/pets/orien.ts';
import { PIECES } from '../src/features/pets/outfits.ts';

// The script the wallet puts in apps with the "pet" permission, as built.
const script = readFileSync(new URL('../../src/miniapps/orien-pet.js', import.meta.url), 'utf8');
const built = vm.runInNewContext(script + ';OrienPet') as typeof import('../src/miniapps/pet.ts');
const plain = (svg: string) => svg.replace(/orien\d+/g, 'orien');

test('apps draw an Orien just as the wallet does (else run pnpm build:app-pet)', () => {
  const outfits = Object.entries(PIECES).map(([id, piece]) => ({ [piece.slot]: id }));
  let seed = 1;
  for (const outfit of [null, ...outfits]) for (const stage of ['Visitor', 'Legend'] as const) for (const evo of [0, 2] as const) {
    seed = (seed * 48271) % 2147483647;
    assert.equal(plain(built.markup({ seed, stage, evo, outfit })), plain(drawOrien(seed, { stage, evo, mood: 'fed', portrait: true, outfit })));
  }
  assert.equal(plain(built.markup({ seed: 5 }, { view: 'face', mood: 'asleep' })), plain(drawOrien(5, { mood: 'asleep', close: true })));
});

test('an Orien another player sent can only be drawn, never slip markup in', () => {
  const nasty = '"><img src=x onerror=alert(1)>';
  const svg = built.markup({ seed: 5, stage: nasty, evo: nasty as never, outfit: { hat: nasty, face: 'constructor', neck: '__proto__', back: 'hat-crown' } });
  assert.equal(plain(svg), plain(drawOrien(5, { mood: 'fed', portrait: true })));
  assert.throws(() => built.markup({ seed: nasty as never }), /needs an Orien/);
  assert.throws(() => built.markup(null as never), /needs an Orien/);
  assert.throws(() => built.markup({ seed: 5 }, { mood: 'constructor' as never }), /mood is/);
});

test('the script leaves nothing behind but its one name, and has no Svelte in it', () => {
  const page: Record<string, unknown> = {};
  vm.runInNewContext(script, page);
  assert.deepEqual(Object.keys(page), ['OrienPet']);
  assert.ok(script.includes('@keyframes') && !script.includes('__svelte'));
});
