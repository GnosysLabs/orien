import { drawOrien, type Evo, type Stage } from './orien.ts';
import type { Outfit } from './outfits.ts';

// Orien stickers: the owner's own Orien in 8 moods, drawn from its seed in
// whatever it wore when the sticker was sent. A pack is a Rays shop item
// (slot "stickers"), kept for good and never worn. The Market checks the
// sender owns the pack and has an Orien, and puts the Orien's seed, level
// and outfit on the message (stickers.rs), so every app draws the same
// sticker. Apps from before stickers show the message's words instead:
// the mood's emoji and "Orien sticker".

/** The shop item that unlocks the pack. */
export const PACK = 'stickers-orien';
/** The moods, in the picker's order. The Market's stickers.rs has the same ids. */
export const MOODS = ['happy', 'love', 'haha', 'sad', 'angry', 'wow', 'sleepy', 'cool'] as const;
export type StickerMood = typeof MOODS[number];
export const isMood = (mood: unknown): mood is StickerMood => (MOODS as readonly unknown[]).includes(mood);
/** Each mood's emoji: the start of the words older apps show. */
export const EMOJI: Record<StickerMood, string> = {
  happy: '😊', love: '🥰', haha: '😂', sad: '😢', angry: '😠', wow: '😮', sleepy: '😴', cool: '😎',
};
/** Each mood's name (a label in labels.ts, translated in every pack). */
export const MOOD_NAME: Record<StickerMood, string> = {
  happy: 'Happy', love: 'Love', haha: 'Haha', sad: 'Sad', angry: 'Grumpy', wow: 'Wow', sleepy: 'Sleepy', cool: 'Cool',
};

/** A sticker as the Market sends it on a message. */
export type Sticker = { pack: 'orien'; mood: StickerMood; seed: number; stage?: string | null; evo?: Evo; outfit?: Outfit | null };

/** A sticker's SVG markup: the whole Orien (portrait framing) showing `mood`,
 *  its face and props drawn by expressions.ts. Sticker.svelte moves it. */
export function drawSticker(seed: number, mood: StickerMood, options: { stage?: Stage | string | null; evo?: Evo; outfit?: Outfit | null; still?: boolean } = {}) {
  return drawOrien(seed, { stage: (options.stage ?? undefined) as Stage | undefined, evo: options.evo, expression: mood, portrait: true, still: options.still, outfit: options.outfit });
}
