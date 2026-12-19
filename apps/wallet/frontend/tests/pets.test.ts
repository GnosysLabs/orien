import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { labels } from '../src/labels.ts';
import { chatKey, rows, type Inbox } from '../src/services/messages.ts';
import { drawOrien, level, looks } from '../src/features/pets/orien.ts';
import { raysCost, raysShort } from '../src/features/pets/pay.ts';
import { orbitFrames, OUTFIT_SLOTS, outfitOf, PIECES } from '../src/features/pets/outfits.ts';
import { items } from '../src/features/looks/looks.ts';
import type { PetState } from '../src/services/pets.ts';
import { remembered } from '../src/features/pets/memory.ts';

test('an Orien looks the same from its seed, every time and on every computer', () => {
  // Pinned: changing the draws would change every Orien already hatched.
  assert.deepEqual({ ...looks(31337), pal: looks(31337).pal.b }, {
    seed: 31337, pal: '#9d86ff', shape: 'bun', eyes: 'cyclops', mouth: 'cat', ears: 'none', mark: 'spots', tail: 'leaf',
  });
  assert.equal(drawOrien(2718, { stage: 'Local' }).replace(/orien\d+/g, ''), drawOrien(2718, { stage: 'Local' }).replace(/orien\d+/g, ''));
  assert.notEqual(looks(1).shape + looks(1).pal.b + looks(1).eyes, looks(2).shape + looks(2).pal.b + looks(2).eyes);
});

test('your Orien sits right under the group chat, or its egg until you adopt one', () => {
  const room = { messages: [] };
  const base: Inbox = { me: 1, name: 'rowan', room, conversations: [], groups: [] };
  assert.deepEqual(rows(base, 'Group', 'Adopt').map(r => chatKey(r.chat)), ['room']);
  const egg = rows({ ...base, pet: null }, 'Group', 'Adopt');
  assert.deepEqual(egg.map(r => [chatKey(r.chat), r.name]), [['room', 'Group'], ['pet', 'Adopt']]);
  const named = rows({ ...base, pet: { name: 'Nova', seed: 5, stage: 'Visitor', mood: 'fed', unread: true,
    last: { id: 9, mine: false, body: 'Hi', kind: 'text', at: 100 } } }, 'Group', 'Adopt');
  assert.equal(named[1]!.name, 'Nova');
  assert.equal(named[1]!.last?.created, 100);
  // Signed out: no Orien.
  assert.equal(rows({ ...base, me: null, pet: null }, 'Group', 'Adopt').length, 1);
});

test('an Orien and its food are paid in Rays only, from the Rays prices alone', () => {
  // The Market still sends ORN prices for older apps; this app reads only the Rays ones.
  const sent = { pet: null, free: false, pay_to: 'f'.repeat(64), wallets: [], waiting: null,
    prices: { adopt: '10', meal: '1', packs: [{ meals: 1, orn: '1', rays: 1 }, { meals: 7, orn: '7', rays: 7 }, { meals: 30, orn: '30', rays: 30 }],
      rays: { adopt: 10, meal: 1 } }, rays: { balance: 8.5, on_hold: 3, reason: null } };
  const state: PetState = sent;
  assert.deepEqual([raysCost(state, 'adopt', 3), raysCost(state, 'food', 7), raysCost(state, 'food', 5)], [10, 7, undefined]);
  assert.equal(raysShort(state, 10), 2, 'settled Rays only, rounded up');
  assert.equal(raysShort(state, 7), 0);
  // A Market from before names no Rays prices: nothing can be paid, and never in ORN.
  const before: PetState = { ...state, rays: undefined, prices: { packs: [{ meals: 7 }] } };
  assert.equal(raysCost(before, 'adopt', 3), undefined);
  assert.equal(raysCost(before, 'food', 7), undefined);
  // Nothing in the pet screens or their requests pays in ORN any more.
  for (const name of ['features/pets/Pet.svelte', 'features/pets/PetPay.svelte', 'features/pets/pay.ts', 'v1/pets.ts']) {
    const source = readFileSync(new URL('../src/' + name, import.meta.url), 'utf8');
    assert.doesNotMatch(source, /\bORN\b|petpaid|payments\.submit|\bseq\b/, name);
  }
});

// The Market writes an Orien's temperaments, interests and unfed-morning
// notes in English; the app shows them translated, so each must be a label.
test('every word the Market sends about an Orien is translated', () => {
  const server = readFileSync(new URL('../../../../crates/market/src/pets.rs', import.meta.url), 'utf8');
  const list = (name: string) => server.slice(server.indexOf('pub const ' + name), server.indexOf('];', server.indexOf('pub const ' + name)));
  const words = [
    ...[...list('TRAITS').matchAll(/\("([^"]+)", "/g)].map(m => m[1]!),
    ...[...list('LIKES').matchAll(/"([^"]+)"/g)].map(m => m[1]!),
    ...[...list('NOTES').matchAll(/\(\d, "([^"]+)"\)/g)].map(m => m[1]!),
  ];
  assert.ok(words.length >= 35, String(words.length));
  const known = new Set<string>(labels);
  for (const word of words) assert.ok(known.has(word), 'not a label: ' + word);
  const levels = [...server.slice(server.indexOf('pub fn stage'), server.indexOf('fn today')).matchAll(/\("([A-Z]\w+)"/g)].map(m => m[1]!);
  assert.deepEqual([...new Set(levels)], ['Visitor', 'Local', 'Regular', 'Legend']);
  for (const stage of levels) assert.ok(known.has(stage), 'not a label: ' + stage);
});

test('levels the Market named before the rename still show under their new names', () => {
  assert.deepEqual(['Baby', 'Young', 'Grown', 'Radiant'].map(level), ['Visitor', 'Local', 'Regular', 'Legend']);
  assert.equal(level('Legend'), 'Legend');
  assert.equal(drawOrien(9, { stage: 'Baby' as never }).replace(/orien\d+/g, ''), drawOrien(9, { stage: 'Visitor' }).replace(/orien\d+/g, ''));
});

test('every outfit the shop sells is drawn on an Orien, in its own slot, and only there', () => {
  const sold = items.filter(item => (OUTFIT_SLOTS as readonly string[]).includes(item.slot));
  assert.equal(sold.length, 29);
  assert.deepEqual(sold.map(item => item.id).sort(), Object.keys(PIECES).sort());
  for (const item of sold) assert.equal(PIECES[item.id]!.slot, item.slot, item.id);
  const bare = drawOrien(2718).replace(/orien\d+/g, '');
  for (const item of sold) {
    const worn = drawOrien(2718, { outfit: { [item.slot]: item.id } }).replace(/orien\d+/g, '');
    assert.notEqual(worn, bare, item.id + ' draws nothing');
    const avatar = (outfit = {}) => drawOrien(2718, { close: true, outfit }).replace(/orien\d+/g, '');
    assert.notEqual(avatar({ [item.slot]: item.id }), avatar(), item.id + ' missing from avatar');
    // On the wrong slot, or unknown to this app: nothing changes.
    const elsewhere = OUTFIT_SLOTS.find(slot => slot !== item.slot)!;
    assert.equal(drawOrien(2718, { outfit: { [elsewhere]: item.id } }).replace(/orien\d+/g, ''), bare, item.id + ' worn elsewhere');
  }
  assert.equal(drawOrien(2718, { outfit: { hat: 'hat-from-the-future' } }).replace(/orien\d+/g, ''), bare);
  // Small faces keep the full outfit in frame.
  const view = (svg: string) => svg.match(/viewBox="([^"]+)"/)![1]!.split(' ').map(Number);
  const [, top] = view(drawOrien(31337, { close: true })), [, hatted] = view(drawOrien(31337, { close: true, outfit: { hat: 'hat-wizard' } }));
  assert.ok(hatted! < top!, 'the frame grows upward for a tall hat');
  for (const close of [true, false]) {
    const svg = drawOrien(31337, { close, outfit: { back: 'back-feathers', aura: 'aura-moon', face: 'face-glasses' } });
    const glasses = svg.indexOf('#2a2236');
    assert.ok(svg.includes('#c9c0ff') && glasses > 0);
    assert.ok(svg.indexOf('#f4f1d0') < glasses && svg.lastIndexOf('#f4f1d0') > glasses);
    if (close) assert.ok(view(svg)[2]! >= 220);
  }
  assert.equal(outfitOf({ aura: 'aura-sunrays' }), null);
  // Both passes have the same phase. Reduced motion has no moving parts.
  const orbit = { aura: 'aura-moon', back: 'back-fairy' };
  assert.equal(drawOrien(31337, { outfit: orbit }).match(/data-orbit="94 26 11 0"/g)?.length, 2);
  const path = orbitFrames(94, 26);
  assert.deepEqual(path[0], path.at(-1));
  assert.doesNotMatch(drawOrien(31337, { still: true, outfit: orbit }), /data-orbit|<animate/);
  assert.deepEqual(outfitOf({ frame: 'frame-halo', hat: 'hat-crown', aura: null }), { hat: 'hat-crown' });
  assert.equal(outfitOf({ frame: 'frame-halo' }), null);
});

test('portraits frame the complete outfit at full size without changing normal growth', () => {
  const outfit = { hat: 'hat-wizard', back: 'back-feathers', aura: 'aura-moon' };
  const frame = (svg: string) => svg.match(/viewBox="([^"]+)"/)![1]!.split(' ').map(Number);
  const seed = 83560;
  const expected = frame(drawOrien(seed, { portrait: true, outfit }));
  for (const stage of ['Visitor', 'Local', 'Regular', 'Legend'] as const) {
    const svg = drawOrien(seed, { portrait: true, stage, outfit });
    assert.match(svg, /translate\(100 196\) scale\(1\)/);
    assert.deepEqual(frame(svg), expected);
    assert.ok(svg.includes('class="glow"') && svg.includes('data-orbit'));
  }
  const [left, top, width, height] = expected;
  assert.equal(left! + width! / 2, 100);
  assert.ok(width! >= 220 && top! + height! >= 201);
  assert.match(drawOrien(seed, { stage: 'Visitor', outfit }), /scale\(0.64\)/);
});

test('what an Orien remembers reads as headings with their points', () => {
  assert.deepEqual(remembered(''), []);
  assert.deepEqual(remembered('About you\n- Rowan, a nurse\n- Has a dog called Pepper\n\nLately:\r\n- Night shifts\n\n\n## Between us\n* Short after a shift'), [
    { head: 'About you', lines: ['Rowan, a nurse', 'Has a dog called Pepper'] },
    { head: 'Lately', lines: ['Night shifts'] },
    { head: 'Between us', lines: ['Short after a shift'] },
  ]);
  // Points before any heading, a heading straight after points, and a long line that is no heading.
  const long = 'Rowan works nights at the hospital and sleeps through most afternoons, so mornings are a bad time.';
  assert.deepEqual(remembered('- First\nÜber dich\n- Zweiter\n' + long + '\n-\n'), [
    { lines: ['First'] }, { head: 'Über dich', lines: ['Zweiter', long] },
  ]);
});
