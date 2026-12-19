import { level, type Evo, type Stage } from '../features/pets/orien.ts';
import { outfitOf, type Outfit } from '../features/pets/outfits.ts';
import { isMood, PACK, type Sticker } from '../features/pets/stickers.ts';
import type { Shop } from '../services/community.ts';

// The 1.x chats' sticker picker reads three things from the Rays shop
// (/me/shop): whether the pack is yours, its price, and your Orien as the
// stickers draw it. Loaded once for each account and kept, until the shop
// (or your Orien's wardrobe) closes or the Market turns a sticker away.

export type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<any>;
/** Your Orien for the stickers: null without one, undefined when the shop didn't say. */
export type StickerOrien = { seed: number; stage: Stage; evo?: Evo; outfit: Outfit | null };
export type StickerShop = { owned: boolean; price: number | null; orien: StickerOrien | null | undefined };

let kept: { viewer: number | null; shop: Promise<StickerShop> } | undefined;

export function stickerShop(viewer: number | null, invoke: Invoke): Promise<StickerShop> {
  if (kept && kept.viewer === viewer) return kept.shop;
  const mine: NonNullable<typeof kept> = { viewer, shop: Promise.resolve({ owned: true, price: null, orien: undefined }) };
  mine.shop = (async (): Promise<StickerShop> => {
    try {
      const shop = await invoke('market_call', { method: 'GET', path: '/me/shop', body: null }) as Shop;
      const sold = shop.items?.find(item => item.id === PACK);
      const known = shop.orien;
      return {
        owned: !!shop.free || !!sold?.owned,
        price: sold ? Number(sold.price) : null,
        orien: known ? { seed: Number(known.seed), stage: level(known.stage), ...(known.evo != null ? { evo: known.evo } : {}), outfit: outfitOf(shop.outfit) } : known === null ? null : undefined,
      };
    } catch {
      // Ask again next time. Meanwhile the Market decides when one is sent.
      if (kept === mine) kept = undefined;
      return { owned: true, price: null, orien: undefined };
    }
  })();
  kept = mine;
  return mine.shop;
}

export function forgetStickerShop() { kept = undefined; }

/** A message's sticker, when it is one this app can draw. */
export function knownSticker(value: unknown): Sticker | undefined {
  const s = value as Sticker | null | undefined;
  return s && typeof s === 'object' && isMood(s.mood) && Number.isFinite(Number(s.seed)) ? s : undefined;
}
