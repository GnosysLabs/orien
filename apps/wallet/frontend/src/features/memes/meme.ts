import { drawOrien, type Evo, type Stage } from '../pets/orien.ts';
import type { Outfit } from '../pets/outfits.ts';
import type { StickerMood } from '../pets/stickers.ts';

// The meme maker's engine. A template is a scene drawn here (no photos, so
// nothing to license) with Oriens standing in it and places for words. It is
// one SVG, so it is sharp at any size. The Market's memes.rs lists the same
// templates and keeps a meme's parts beside its post.

/** An Orien in a meme, as it looked when the meme was made. */
export type Actor = { seed: number; stage?: string | null; evo?: Evo; outfit?: Outfit | null };
/** Who can be in your memes: you (a stand-in Orien until you adopt one) and friends. */
export type Troupe = { you: Actor & { adopted: boolean }; friends: (Actor & { id: number; name: string })[] };
/** Where an Orien stands, as the square its sticker drawing fills. The feet
 *  are at the bottom of the square; the body takes about its middle 60%.
 *  `who` 0 is the maker's own Orien, 1 and up are friends. */
export type Cast = { x: number; y: number; size: number; mood: StickerMood; who?: number; flip?: boolean; turn?: number };
/** A place for words. `meme` is white capitals with a black edge, `sign` is
 *  plain words in `color` for paper, screens and bubbles. */
export type Slot = {
  x: number; y: number; w: number; h: number; hint: string;
  look?: 'meme' | 'sign'; color?: string; max?: number; align?: 'top' | 'middle' | 'bottom'; turn?: number;
};
export type Template = {
  id: string; name: string; w: number; h: number;
  /** The scene behind and in front of the Oriens, as SVG markup. `id` starts every id used inside. */
  back: (id: string) => string; front?: (id: string) => string;
  cast: Cast[]; text: Slot[];
  /** Ready captions for the dice, one string for each place. */
  ideas: string[][];
};
/** A meme on a post. It is kept as its parts, never as a flat picture, so its
 *  words can be read in each person's own language and anyone can remix it. */
export type Meme = {
  template: string; words: string[];
  /** The language the words were written in. */
  lang: string;
  /** The mood of each Orien in the scene, where it was changed. */
  moods: (StickerMood | null)[];
  actors: Actor[];
  /** The meme this one was remixed from, and how many remixes it has. */
  from?: { id: number; name: string } | null; remixes?: number;
};
/** A meme about to be posted. The Market adds the Oriens itself. */
export type NewMeme = Omit<Meme, 'actors' | 'from' | 'remixes'> & { friend?: number; from?: number };
/** A meme to remix: its post and whose it is. */
export type Remix = { id: number; name: string; meme: Meme };

let serial = 0;
/** The whole picture without its words. */
export function scene(template: Template, actors: Actor[], moods: (StickerMood | null)[] = [], still = true) {
  const id = 'meme' + (++serial);
  const cast = template.cast.map((c, i) => {
    // With no friend in it, a stand-in takes their place, the same one for every reader.
    const actor = c.who && actors.length === 1 ? { seed: actors[0]!.seed + 1, stage: 'Regular' } : actors[(c.who ?? 0) % actors.length]!;
    const svg = drawOrien(actor.seed, { stage: (actor.stage ?? undefined) as Stage | undefined, evo: actor.evo, outfit: actor.outfit,
      expression: moods[i] ?? c.mood, portrait: true, still })
      .replace('<svg ', `<svg width="${c.size}" height="${c.size}" overflow="visible" `);
    const mid = c.size / 2;
    return `<g data-cast="${i}" transform="translate(${c.x} ${c.y})${c.turn ? ` rotate(${c.turn} ${mid} ${mid})` : ''}${c.flip ? ` translate(${c.size} 0) scale(-1 1)` : ''}">${svg}</g>`;
  }).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${template.w} ${template.h}">${template.back(id)}${cast}${template.front?.(id) ?? ''}</svg>`;
}
