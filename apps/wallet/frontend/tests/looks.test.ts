import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { bubbleOf, byId, effectOf, emblemOf, frameOf, items, slots, tabs, wear } from '../src/features/looks/looks.ts';

test('the app draws every item the Market sells, at the same price', () => {
  const server = readFileSync(new URL('../../../../crates/market/src/shop.rs', import.meta.url), 'utf8');
  const sold = [...server.matchAll(/item\("([a-z0-9-]+)", "([a-z]+)", (\d+)\)/g)].map(([, id, slot, price]) => ({ id, slot, price: Number(price) }));
  assert.ok(sold.length > 40);
  assert.deepEqual(sold, items.map(({ id, slot, price }) => ({ id, slot, price })));
});

test('unknown or misplaced ids draw nothing', () => {
  assert.equal(frameOf({ frame: 'frame-from-the-future' }), undefined);
  assert.equal(frameOf({ frame: 'name-prism' }), undefined);
  assert.equal(bubbleOf({ bubble: 'frame-eclipse' }), undefined);
  assert.equal(emblemOf({ emblem: 'sign-leo' })?.label, 'Leo');
  assert.equal(bubbleOf({ bubble: 'bubble-sweep' })?.class, 'look-bubble look-sweep');
  assert.equal(byId.get('frame-eclipse')?.price, 400);
  assert.equal(byId.get('frame-orbit')?.price, 250);
  assert.equal(effectOf({ effect: 'effect-warp' })?.effect, 'warp');
  assert.equal(effectOf({ effect: 'frame-eclipse' }), undefined);
  assert.equal(bubbleOf({ bubble: 'bubble-dawn' })?.style, '--look-tone:#ffbd50;--look-tone2:#ff6f91');
  assert.equal(frameOf({ frame: 'frame-seal' })?.shaped, true);
  assert.equal(frameOf({ frame: 'frame-halo' })?.shaped, false);
});

test('every slot has a tab, art, and items priced the same within a group where they should be', () => {
  assert.deepEqual([...slots].sort(), [...new Set(items.map(i => i.slot))].sort());
  assert.equal(tabs.flatMap(t => t.slots).length, slots.length);
  for (const item of items) {
    const drawn = { name: item.color ?? item.gradient, font: item.font, size: item.scale, frame: item.art, bubble: item.art, emblem: item.glyph, effect: item.effect }[item.slot];
    assert.ok(drawn, item.id + ' has nothing to draw');
  }
  // Fonts point at a face that looks.css declares.
  const css = readFileSync(new URL('../src/features/looks/looks.css', import.meta.url), 'utf8');
  for (const item of items.filter(i => i.font)) assert.ok(css.includes(`font-family: ${item.font!.replaceAll('"', "'")}`), item.id);
});

test('trying on lays items over what is worn, and null takes one off', () => {
  const worn = { name: 'name-mint', frame: 'frame-iris' };
  assert.deepEqual(wear(worn, { frame: 'frame-eclipse', bubble: 'bubble-halo' }), { name: 'name-mint', frame: 'frame-eclipse', bubble: 'bubble-halo' });
  assert.deepEqual(wear(worn, { name: null }), { name: null, frame: 'frame-iris' });
  assert.deepEqual(wear(null, {}), {});
});

test('looks the Market sends in lists are remembered for everyone named there', async () => {
  const { harvest, lookOf, forget } = await import('../src/features/looks/known.svelte.ts');
  forget();
  harvest({
    conversations: [{ id: 1, with: 7, with_name: 'Maya', with_look: { frame: 'frame-eclipse' } }],
    notices: [{ kind: 'follow', people: [{ name: 'sam', picture: null, look: null }] }],
  });
  assert.deepEqual(lookOf({ id: 7 }), { frame: 'frame-eclipse' });
  assert.deepEqual(lookOf('maya'), { frame: 'frame-eclipse' });
  assert.equal(lookOf('sam'), null, 'wears nothing');
  assert.equal(lookOf('nobody'), undefined, 'not seen yet');
  forget();
});
