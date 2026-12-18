import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { drawOrien, looks, type Mood, type Stage } from '../src/features/pets/orien.ts';
import { drawSticker, MOODS } from '../src/features/pets/stickers.ts';

const plain = (svg: string) => svg.replace(/orien\d+/g, 'orien');
// Oriens with one big eye, eyes of two sizes, a dark coat, a rainbow coat, a wide body and long ears.
const SEEDS = [1, 7, 9, 28, 39, 46, 79, 12345];
const DRESSED = { hat: 'hat-wizard', face: 'face-glasses', back: 'back-bat', neck: 'neck-bow', aura: 'aura-hearts' };

/** Is it well formed: every tag closed in order, and every url(#id) drawn here? */
function wellFormed(svg: string) {
  const open: string[] = [];
  for (const [, close, name, self] of svg.matchAll(/<(\/?)([a-zA-Z]+)[^>]*?(\/?)>/g)) {
    if (close) assert.equal(open.pop(), name, 'closed out of order: ' + name);
    else if (!self) open.push(name!);
  }
  assert.deepEqual(open, []);
  const ids = [...svg.matchAll(/ id="([^"]+)"/g)].map(m => m[1]!);
  assert.equal(new Set(ids).size, ids.length, 'an id drawn twice');
  for (const [, ref] of svg.matchAll(/url\(#([^)]+)\)/g)) assert.ok(ids.includes(ref!), 'nothing drawn as #' + ref);
  return ids;
}

test('every mood draws a whole sticker for every Orien, at every level and dressed', () => {
  assert.equal(looks(9).eyes, 'cyclops');
  assert.equal(looks(7).eyes, 'mismatch');
  assert.equal(looks(39).pal.rare, 'cosmic');
  for (const seed of SEEDS) for (const stage of ['Visitor', 'Local', 'Regular', 'Legend', null]) for (const outfit of [null, DRESSED]) {
    for (const still of [false, true]) for (const mood of MOODS) {
      const svg = drawSticker(seed, mood, { stage, outfit, still });
      assert.match(svg, /^<svg class="pet [^"]* mood-\w+" viewBox="-?[\d.]+ -?[\d.]+ [\d.]+ [\d.]+"/);
      assert.ok(svg.endsWith('</svg>'));
      assert.doesNotMatch(svg, /NaN|undefined|Infinity|null|\[object/);
      wellFormed(svg);
      // Reduced motion: nothing moves.
      if (still) assert.doesNotMatch(svg, /class="[^"]*\bsk-/);
    }
  }
});

test('each mood looks different, and the same sticker draws the same every time', () => {
  for (const seed of SEEDS) {
    const drawn = MOODS.map(mood => plain(drawSticker(seed, mood)));
    assert.equal(new Set(drawn).size, MOODS.length);
    for (const [i, mood] of MOODS.entries()) assert.equal(plain(drawSticker(seed, mood)), drawn[i]);
    // One Orien's stickers are all framed alike, so the pack is one size.
    assert.equal(new Set(drawn.map(svg => svg.match(/viewBox="([^"]+)"/)![1])).size, 1);
  }
});

test('stickers side by side on a page never share an id', () => {
  const a = wellFormed(drawSticker(9, 'sad', { outfit: DRESSED })), b = wellFormed(drawSticker(9, 'sad', { outfit: DRESSED }));
  assert.ok(a.length > 5);
  assert.equal(a.filter(id => b.includes(id)).length, 0);
});

test('Cool wears shades only when no face piece is on', () => {
  assert.match(drawSticker(1, 'cool'), /id="orien\d+sh"/);
  const glasses = drawSticker(1, 'cool', { outfit: { face: 'face-glasses' } });
  assert.doesNotMatch(glasses, /id="orien\d+sh"/);
  assert.match(glasses, /stroke="#2a2236"/, 'the glasses stay on');
  // An id this app doesn't know is no face piece.
  assert.match(drawSticker(1, 'cool', { outfit: { face: 'face-from-the-future' } }), /id="orien\d+sh"/);
});

test('an Orien without an expression draws exactly as before stickers', () => {
  // Pinned from drawOrien before expressions were added: every pet in
  // Messages, the wardrobe and avatars draws from it.
  const sets: { stage?: Stage; mood?: Mood; eat?: boolean; close?: boolean; portrait?: boolean; still?: boolean }[] = [{}, { stage: 'Visitor', mood: 'hungry' }, { stage: 'Local', mood: 'asleep' },
    { stage: 'Legend', mood: 'missed', eat: true }, { close: true }, { portrait: true, stage: 'Legend' }, { portrait: true, still: true, mood: 'sleepy', stage: 'Baby' as Stage }];
  const all: string[] = [];
  for (let seed = 0; seed < 40; seed++) for (const options of sets) all.push(plain(drawOrien(seed, options)));
  assert.equal(createHash('sha256').update(all.join('\n')).digest('hex').slice(0, 16), 'd6b9ca6cf084491b');
  assert.equal(plain(drawOrien(5, { portrait: true, expression: undefined })), plain(drawOrien(5, { portrait: true })));
});
