import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { bubbleOf, byId, emblemOf, frameOf, items, wear } from '../src/features/looks/looks.ts';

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
});

test('trying on lays items over what is worn, and null takes one off', () => {
  const worn = { name: 'name-mint', frame: 'frame-iris' };
  assert.deepEqual(wear(worn, { frame: 'frame-eclipse', bubble: 'bubble-halo' }), { name: 'name-mint', frame: 'frame-eclipse', bubble: 'bubble-halo' });
  assert.deepEqual(wear(worn, { name: null }), { name: null, frame: 'frame-iris' });
  assert.deepEqual(wear(null, {}), {});
});
