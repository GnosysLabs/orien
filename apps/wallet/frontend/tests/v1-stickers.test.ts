import assert from 'node:assert/strict';
import { test } from 'node:test';
import { forgetStickerShop, knownSticker, stickerShop, type Invoke } from '../src/v1/stickers.ts';

// The 1.x phone chats draw a message's sticker only when it's one this app
// knows; any other shows the message's words, as older apps do.
test('phones draw only stickers of a mood they know', () => {
  const sticker = { pack: 'orien', mood: 'love', seed: 4242, stage: 'Regular', outfit: { hat: 'hat-beanie' } };
  assert.equal(knownSticker(sticker), sticker);
  assert.ok(knownSticker({ ...sticker, seed: '4242' }));
  assert.equal(knownSticker({ ...sticker, mood: 'robot' }), undefined);
  assert.equal(knownSticker({ ...sticker, seed: 'x' }), undefined);
  assert.equal(knownSticker(null), undefined);
  assert.equal(knownSticker('love'), undefined);
});

// The picker reads the pack, its price and your Orien from /me/shop once per
// account, until the shop closes (forgetStickerShop).
test('the phone picker reads the Rays shop once per account', async () => {
  forgetStickerShop();
  const asked: string[] = [];
  let shop: unknown = {
    items: [{ id: 'hat-beanie', slot: 'hat', price: 120, owned: true }, { id: 'stickers-orien', slot: 'stickers', price: 300, owned: false }],
    free: false, orien: { seed: 4242, stage: 'Regular', name: 'Pip' }, outfit: { hat: 'hat-beanie', bubble: 'bubble-x' },
  };
  const invoke: Invoke = async (cmd, args) => { asked.push(`${cmd} ${(args as { path: string }).path}`); return shop; };
  const first = await stickerShop(1, invoke);
  assert.deepEqual(first, { owned: false, price: 300, orien: { seed: 4242, stage: 'Regular', outfit: { hat: 'hat-beanie' } } });
  assert.equal(await stickerShop(1, invoke), first);
  assert.deepEqual(asked, ['market_call /me/shop']);
  // Another account asks again; so does the same one once the shop has closed.
  shop = { items: [], free: true, orien: null, outfit: null };
  assert.deepEqual(await stickerShop(2, invoke), { owned: true, price: null, orien: null });
  forgetStickerShop();
  shop = { items: [{ id: 'stickers-orien', slot: 'stickers', price: 300, owned: true }], free: false };
  // An older Market says nothing of the Orien: the chats' own summary stands in.
  assert.deepEqual(await stickerShop(2, invoke), { owned: true, price: 300, orien: undefined });
  assert.equal(asked.length, 3);
});

test('a shop that can’t be read leaves it to the Market, and is asked again', async () => {
  forgetStickerShop();
  let calls = 0;
  const failing: Invoke = async () => { calls++; throw 'Can’t reach Orien Network right now.'; };
  assert.deepEqual(await stickerShop(1, failing), { owned: true, price: null, orien: undefined });
  await stickerShop(1, failing);
  assert.equal(calls, 2);
  forgetStickerShop();
});
