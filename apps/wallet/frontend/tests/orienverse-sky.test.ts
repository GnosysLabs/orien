import assert from 'node:assert/strict';
import { test } from 'node:test';
import { blend, skies, skyAt, transition } from '../src/features/orienverse/sky.ts';
import { turnSeconds, type Weather } from '../src/features/orienverse/world.ts';

const plan: Record<number, Weather> = { 10: 'clear', 11: 'storm', 12: 'clear' };
const of = (turn: number) => plan[turn];

test('weather eases across a turn boundary instead of switching', () => {
  const boundary = 11 * turnSeconds;
  assert.deepEqual(skyAt(boundary - transition - 1, of), skies.clear);
  assert.deepEqual(skyAt(boundary + transition + 1, of), skies.storm);
  let last = skyAt(boundary - transition, of);
  for (let t = boundary - transition; t <= boundary + transition; t += 0.5) {
    const sky = skyAt(t, of);
    for (const key of Object.keys(sky) as (keyof typeof sky)[]) {
      assert.ok(sky[key] >= last[key] - 1e-9, `${key} only grows as a storm arrives`);
      assert.ok(sky[key] - last[key] < 0.08, `${key} never jumps`);
    }
    last = sky;
  }
});

test('clouds gather before the rain, and lightning waits for the storm', () => {
  const early = blend('clear', 'rain', 0.3);
  assert.ok(early.cloud > 0.3 && early.rain === 0);
  const mid = blend('clear', 'storm', 0.6);
  assert.ok(mid.rain > 0.2 && mid.rain < 0.8 && mid.storm < 0.1);
  const clearing = blend('rain', 'clear', 0.6);
  assert.ok(clearing.rain < 0.15 && clearing.cloud > 0.4, 'rain stops before the clouds clear');
});

test('an unannounced change starts at the boundary instead of halfway', () => {
  const boundary = 11 * turnSeconds;
  assert.ok(skyAt(boundary + 0.01, of, () => false).cloud < 0.01);
  assert.ok(skyAt(boundary + transition / 2, of, () => false).cloud > 0.5);
  assert.deepEqual(skyAt(boundary + 5, (t) => (t === 11 ? 'storm' : undefined)), skies.storm);
});
