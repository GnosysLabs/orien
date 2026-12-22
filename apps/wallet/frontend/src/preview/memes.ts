import type { Post } from '../services/community.ts';
import type { Actor, Meme, NewMeme, Troupe } from '../features/memes/meme.ts';
import { template } from '../features/memes/templates.ts';
import { say } from '../features/memes/reader.ts';
import { outfitNow, sampleOrien } from './wardrobe.ts';

/** Sample Oriens: yours, then friends' to put in a meme beside it. */
export const troupe = (): Troupe => ({
  you: { seed: sampleOrien.seed, stage: sampleOrien.stage, outfit: outfitNow(), adopted: true },
  friends: [
    { id: 2, name: 'mira', seed: 4242, stage: 'Regular', outfit: { hat: 'hat-flowers', neck: 'neck-pearls' } },
    { id: 5, name: 'jules', seed: 2718, stage: 'Local', outfit: { hat: 'hat-party', face: 'face-shades' } },
    { id: 3, name: 'alex_m', seed: 9001, stage: 'Regular', outfit: { hat: 'hat-crown' } },
    { id: 7, name: 'liam', seed: 28, stage: 'Regular', outfit: { neck: 'neck-scarf' } },
  ],
});

/** What the Market makes of a posted meme: its Oriens as they are now, and whose it remixes. */
export function made({ friend, from: _, ...meme }: NewMeme, from?: Post): Meme {
  const { you, friends } = troupe();
  const other = friends.find(f => f.id === friend);
  return { ...meme, actors: other ? [you, other] : [you], from: from?.author ? { id: from.id, name: from.author.name } : null, remixes: 0 };
}

/** Captions someone typed, as only the Market can translate them (`spoken`, by language). */
export const typedMeme: Meme = { template: 'free-heating', lang: 'de', moods: [], remixes: 1, from: { id: 62, name: 'mira' },
  words: ['Meine Frau fragt, warum es so warm ist', 'Der Miner läuft wieder'],
  actors: troupe().friends.slice(2).map(({ id: _, name: __, ...actor }): Actor => actor) };
export const spoken: Record<string, string> = {
  en: 'My wife asks why it is so warm\nThe miner is running again',
  ja: '妻に「なんでこんなに暑いの？」と聞かれた\nまたマイナーが動いてる',
};

/** Memes from members who write in different languages. */
export function sampleMemes(make: (id: number, author: number, body: string, extra?: Partial<Post>) => Post, now: number): Post[] {
  const [mira, , alex, liam] = troupe().friends.map(({ id: _, name: __, ...actor }): Actor => actor) as [Actor, Actor, Actor, Actor];
  const post = (id: number, author: number, scene: string, idea: number, lang: string, extra: Partial<Post> & { remixes: number; from?: Meme['from'] }, ...actors: Actor[]) => {
    const { remixes, from, ...rest } = extra;
    const words = template(scene).ideas[idea]!.map(word => say(word, lang));
    return make(id, author, words.join('\n'), { ...rest, meme: { template: scene, words, lang, moods: [], actors, remixes, from } });
  };
  return [
    post(62, 2, 'rig-on-fire', 0, 'ru', { created: now - 27 * 3600, remixes: 6, replies: 0, rays: 6,
      reactions: [{ emoji: '😂', count: 14, me: false, names: ['jules', 'liam', 'river'] }, { emoji: '🔥', count: 5, me: false, names: ['alex_m'] }] }, mira),
    post(61, 7, 'the-talk', 0, 'de', { created: now - 29 * 3600, remixes: 3, rays: 4,
      reactions: [{ emoji: '😂', count: 9, me: false, names: ['mira', 'river'] }] }, liam, mira),
    post(60, 3, 'two-doors', 0, 'ja', { created: now - 30 * 3600, remixes: 2, from: { id: 62, name: 'mira' }, rays: 3,
      reactions: [{ emoji: '👏', count: 6, me: false, names: ['jules', 'lena'] }] }, alex),
  ];
}
