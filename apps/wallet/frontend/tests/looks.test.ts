import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { beatOf, bubbleOf, byId, effectOf, emblemOf, envelopeOf, frameOf, items, kept, paintName, sendItems, sendOf, slots, tabs, wear, wearable, wheelOf } from '../src/features/looks/looks.ts';
import { sendEffectOf, sendEffects } from '../src/features/looks/sendEffects.ts';
import { CLASSIC_WHEEL, envelopeLook, envelopeSkins, miniWheel, slice, wheelSkin, wheelSkins } from '../src/features/looks/skins.ts';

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
  assert.equal(sendOf('send-starfall')?.send, 'starfall');
  assert.equal(sendOf('effect-starfall'), undefined);
  assert.equal(sendOf('send-from-the-future'), undefined);
  assert.equal(bubbleOf({ bubble: 'bubble-dawn' })?.style, '--look-tone:#ffbd50;--look-tone2:#ff6f91');
  assert.equal(frameOf({ frame: 'frame-seal' })?.shaped, true);
  assert.equal(frameOf({ frame: 'frame-halo' })?.shaped, false);
});

test('every slot has a tab, art, and items priced the same within a group where they should be', () => {
  assert.deepEqual([...slots].sort(), [...new Set(items.map(i => i.slot))].sort());
  assert.equal(tabs.flatMap(t => t.slots).length, slots.length);
  for (const item of items) {
    const drawn = { name: item.color ?? item.gradient, font: item.font, size: item.scale, frame: item.art, bubble: item.art, emblem: item.glyph, effect: item.effect,
      hat: item.outfit, face: item.outfit, neck: item.outfit, back: item.outfit, aura: item.outfit, send: item.send,
      wheel: item.skin && wheelSkins[item.skin]?.key, envelope: item.skin && envelopeSkins[item.skin]?.key,
      stickers: item.stickers }[item.slot];
    assert.ok(drawn, item.id + ' has nothing to draw');
  }
  // Fonts point at a face that looks.css declares.
  const css = readFileSync(new URL('../src/features/looks/looks.css', import.meta.url), 'utf8');
  for (const item of items.filter(i => i.font)) assert.ok(css.includes(`font-family: ${item.font!.replaceAll('"', "'")}`), item.id);
});

test('every profile effect in the shop is drawn, and nothing is drawn that the shop does not sell', async () => {
  const { effects } = await import('../src/features/looks/fx/index.ts');
  const sold = items.filter(i => i.slot === 'effect').map(i => i.effect!).filter(key => key !== 'data-rain').sort();
  assert.deepEqual(Object.keys(effects).sort(), sold);
  for (const [key, fx] of Object.entries(effects)) assert.ok(typeof fx.setup === 'function' && typeof fx.draw === 'function', key);
});

test('send effects are kept, one shop item for each effect a chat can play', () => {
  assert.deepEqual(sendItems.map(item => item.send), sendEffects);
  for (const item of sendItems) {
    assert.equal(sendEffectOf(item.id), item.send);
    assert.equal(item.price, 150);
    assert.ok(kept(item.slot));
  }
  assert.ok(!kept('effect'));
  assert.equal(sendEffectOf('effect-confetti'), undefined);
  assert.equal(sendEffectOf(null), undefined);
});

test('wheel and envelope skins paint from their ids, and anything else paints the classic ones', () => {
  assert.equal(wheelOf({ wheel: 'wheel-galaxy' })?.skin, 'galaxy');
  assert.equal(wheelOf({ wheel: 'envelope-galaxy' }), undefined);
  assert.equal(envelopeOf({ envelope: 'envelope-gold' })?.label, 'Gold foil');
  assert.equal(wheelSkin('wheel-neon').key, 'neon');
  assert.equal(wheelSkin('wheel-from-the-future'), CLASSIC_WHEEL);
  assert.equal(wheelSkin('constructor'), CLASSIC_WHEEL);
  assert.equal(wheelSkin(null), CLASSIC_WHEEL);
  // The last slice is always the jackpot, however many prizes there are.
  assert.equal(slice(CLASSIC_WHEEL, 5, 6), CLASSIC_WHEEL.jackpot);
  assert.equal(slice(CLASSIC_WHEEL, 7, 8), CLASSIC_WHEEL.jackpot);
  assert.equal(slice(CLASSIC_WHEEL, 5, 8), CLASSIC_WHEEL.slices[0]);
  // The plain red envelope leaves its stylesheet's colours alone.
  assert.deepEqual(envelopeLook(null), { key: 'classic', class: '', style: '' });
  assert.deepEqual(envelopeLook('envelope-unknown'), { key: 'classic', class: '', style: '' });
  const gold = envelopeLook('envelope-gold');
  assert.equal(gold.class, 'env-skin env-skin-gold env-fx-foil');
  assert.match(gold.style, /^--env-paper-1:#ffd56b;.*--env-soft:#6b4208$/);
  // The classic mini wheel is the one the chat always drew.
  const mini = miniWheel();
  for (const fill of ['#f2c94c', '#e8404a', '#4f8cff', '#3fbf7f', '#a66bff', '#0d0904', '#2a1d06']) assert.ok(mini.includes(`fill="${fill}"`), fill);
  assert.ok(!mini.includes('<title>'));
  assert.ok(miniWheel(wheelSkins.galaxy, { lights: true, pointer: true }).includes('data-skin="galaxy"'));
  for (const skin of [...Object.values(wheelSkins), CLASSIC_WHEEL]) assert.equal(skin.slices.length, 5, skin.key);
  assert.equal(Object.keys(envelopeSkins).length, items.filter(i => i.slot === 'envelope').length);
  assert.equal(Object.keys(wheelSkins).length, items.filter(i => i.slot === 'wheel').length);
});

test('trying on lays items over what is worn, and null takes one off', () => {
  const worn = { name: 'name-mint', frame: 'frame-iris' };
  assert.deepEqual(wear(worn, { frame: 'frame-eclipse', bubble: 'bubble-halo' }), { name: 'name-mint', frame: 'frame-eclipse', bubble: 'bubble-halo' });
  assert.deepEqual(wear(worn, { name: null }), { name: null, frame: 'frame-iris' });
  assert.deepEqual(wear(null, {}), {});
});

test('a sticker pack sells in its own tab and is never worn', () => {
  assert.equal(byId.get('stickers-orien')?.slot, 'stickers');
  assert.equal(byId.get('stickers-orien')?.stickers, 'orien');
  assert.deepEqual(tabs.find(t => t.slots.includes('stickers'))?.slots, ['stickers']);
  assert.equal(wearable('stickers'), false);
  assert.ok(slots.filter(s => s !== 'stickers' && s !== 'send').every(wearable));
  assert.deepEqual(wear({ name: 'name-mint' }, { stickers: 'stickers-orien', frame: 'frame-iris' }), { name: 'name-mint', frame: 'frame-iris' });
});

// Just enough of an element for paintName: classes, inline style and data-*.
function fakeName() {
  const classes = new Set<string>();
  const props = new Map<string, string>();
  return {
    classList: Object.assign(classes, {
      toggle: (name: string, on: boolean) => { if (on) classes.add(name); else classes.delete(name); },
      remove: (name: string) => classes.delete(name),
    }),
    style: { setProperty: (k: string, v: string) => props.set(k, v), removeProperty: (k: string) => props.delete(k) } as Record<string, unknown>,
    dataset: {} as Record<string, string>,
  };
}

test('a name tells the fitter the size it wants and how much of it was bought', () => {
  const node = fakeName();
  paintName(node as unknown as HTMLElement, { name: 'name-mint', font: 'font-caveat', size: 'size-largest' });
  assert.equal(node.style.fontSize, 1.3 * 1.3 + 'em');
  assert.equal(Number(node.dataset.fit), 1.3 * 1.3);
  assert.equal(node.dataset.fitSize, '1.3');
  // Taking the size off leaves only the font's own scale, and nothing bought.
  paintName(node as unknown as HTMLElement, { name: 'name-mint', font: 'font-caveat' });
  assert.equal(node.dataset.fit, '1.3');
  assert.equal(node.dataset.fitSize, undefined);
  // A plain name still fits its room, at the page's own size.
  paintName(node as unknown as HTMLElement, null);
  assert.equal(node.style.fontSize, '');
  assert.equal(node.dataset.fit, '1');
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

test('messages in a chat start their looks apart, and always at the same point', () => {
  assert.equal(beatOf(41), beatOf(41));
  assert.equal(beatOf('41'), beatOf(41));
  assert.match(beatOf(-3), /^-[\d.]+s$/);
  assert.equal(beatOf('new'), '0s');
  // The flickers are the ones people notice: neighbours never flicker together.
  for (const loop of [4.6, 5]) for (let id = 1; id < 90; id++) {
    const gap = Math.abs(parseFloat(beatOf(id)) - parseFloat(beatOf(id + 1))) % loop;
    assert.ok(Math.min(gap, loop - gap) > loop / 5, id + ' at ' + loop);
  }
});
