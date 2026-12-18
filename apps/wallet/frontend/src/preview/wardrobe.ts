import type { Look } from '../services/community.ts';
import { isOutfitSlot, outfitOf } from '../features/pets/outfits.ts';

// The sample Orien and what it wears, shared by the sample shop
// (community.ts) and the sample chats (messages.ts): the Market keeps one
// outfit, bought in the shop and seen wherever the Orien shows.
export const sampleOrien = { seed: 31337, stage: 'Local' as const, name: 'Nova' };
let worn: Look = { hat: 'hat-beanie', neck: 'neck-scarf' };
export const sampleOwned = ['hat-beanie', 'neck-scarf', 'aura-notes'];
export const outfitNow = () => outfitOf(worn);
/** Puts on (or takes off) an outfit piece. False for any other slot. */
export function dressSample(slot: string, id: string | null) {
  if (!isOutfitSlot(slot)) return false;
  worn = { ...worn, [slot]: id };
  return true;
}
/** The send effects rowan keeps. Bought in the sample shop and checked by
 *  the sample chats, which send only an owned one, as the Market does. */
export const sampleEffects = new Set(['send-confetti']);

/** The Orien sticker pack, shared by the sample shop and chats: rowan owns it,
 *  unless ?stickers=none shows the picker and shop before it's bought. */
export const stickerPack = {
  owned: typeof location === 'undefined' || new URLSearchParams(location.search).get('stickers') !== 'none',
};
