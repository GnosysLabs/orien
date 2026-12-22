import type { Post } from '../services/community.ts';
import type { Actor, Meme } from '../features/memes/meme.ts';
import { templates } from '../features/memes/templates.ts';
import { say } from '../features/memes/reader.svelte.ts';
import { outfitNow, sampleOrien } from './wardrobe.ts';

/** Sample Oriens: yours, then friends' to put in a meme beside it. */
export const mine = (): Actor => ({ name: 'You', seed: sampleOrien.seed, stage: sampleOrien.stage, outfit: outfitNow() });
export const friends: Actor[] = [
  { name: 'mira', seed: 4242, stage: 'Regular', outfit: { hat: 'hat-flowers', neck: 'neck-pearls' } },
  { name: 'jules', seed: 2718, stage: 'Local', outfit: { hat: 'hat-party', face: 'face-shades' } },
  { name: 'alex_m', seed: 9001, stage: 'Regular', outfit: { hat: 'hat-crown' } },
  { name: 'liam', seed: 28, stage: 'Regular', outfit: { neck: 'neck-scarf' } },
];

/** Memes from members who write in different languages. */
export function sampleMemes(make: (id: number, author: number, body: string, extra?: Partial<Post>) => Post, now: number): Post[] {
  const meme = (id: string, idea: number, lang: string, actors: Actor[], remixes: number, from?: string): Meme => ({
    template: id, lang, moods: [], actors, remixes, from,
    words: (templates.find(t => t.id === id)!.ideas[idea] ?? []).map(word => say(word, lang)),
  });
  const [mira, jules, alex, liam] = friends as [Actor, Actor, Actor, Actor];
  return [
    make(114, 2, '', { created: now - 90, meme: meme('rig-on-fire', 0, 'ru', [mira], 6), replies: 0, rays: 6,
      reactions: [{ emoji: '😂', count: 14, me: false, names: ['jules', 'liam', 'river'] }, { emoji: '🔥', count: 5, me: false, names: ['alex_m'] }] }),
    make(113, 5, '', { created: now - 420, meme: meme('one-more-block', 0, 'en', [jules], 11), rays: 9,
      reactions: [{ emoji: '😂', count: 21, me: false, names: ['mira', 'liam', 'jonah'] }, { emoji: '❤️', count: 8, me: false, names: ['lena'] }] }),
    make(112, 7, '', { created: now - 1500, meme: meme('the-talk', 0, 'de', [liam, mira], 3), rays: 4,
      reactions: [{ emoji: '😂', count: 9, me: false, names: ['mira', 'river'] }] }),
    make(111, 3, '', { created: now - 2600, meme: meme('two-doors', 0, 'ja', [alex], 2, 'mira'), rays: 3,
      reactions: [{ emoji: '👏', count: 6, me: false, names: ['jules', 'lena'] }] }),
  ];
}
