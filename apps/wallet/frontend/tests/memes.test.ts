import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { scene, type Meme } from '../src/features/memes/meme.ts';
import { read, say, typed } from '../src/features/memes/reader.ts';
import { drawable, templates } from '../src/features/memes/templates.ts';

const file = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
const words = '../src/features/memes/words/';
const languages = readdirSync(new URL(words, import.meta.url)).map(name => name.replace('.json', ''));
const actors = [{ seed: 9 }, { seed: 28, stage: 'Legend', outfit: { hat: 'hat-crown' } }];

test('the Market knows every scene, with its places for words and Oriens', () => {
  const server = [...file('../../../../crates/market/src/memes.rs').matchAll(/^ {4}\("([a-z0-9-]+)", (\d+), (\d+)\),$/gm)]
    .map(([, id, places, cast]) => [id, Number(places), Number(cast)]);
  assert.deepEqual(server, templates.map(t => [t.id, t.text.length, t.cast.length]));
});

test('scenes are sound: ideas fill every place and the picture is well formed', () => {
  for (const t of templates) {
    assert.ok(t.ideas.length > 3, t.id);
    for (const idea of t.ideas) assert.equal(idea.length, t.text.length, t.id);
    assert.doesNotMatch(scene(t, actors), /NaN|undefined|\[object/, t.id);
  }
});

test('every caption, name and hint is in every language, each its own words', () => {
  const english = new Set(templates.flatMap(t => [t.name, ...t.text.map(s => s.hint), ...t.ideas.flat()]));
  assert.equal(languages.length, 14);
  for (const lang of languages) {
    const pack: Record<string, string> = JSON.parse(file(words + lang + '.json'));
    assert.deepEqual(new Set(Object.keys(pack)), english, lang);
    const said = Object.values(pack);
    assert.ok(said.every(word => word.trim() && !word.includes('—')), lang);
    // Looked up backwards when a meme was written in this language.
    assert.equal(new Set(said).size, said.length, lang);
  }
});

test('nothing mentions blocks: Orien has none, only shares and checkpoints', () => {
  const block = /block|blok|bloc|bloque|bloğ|khối|блок|ब्लॉक|ブロック|블록|区块|區塊|个块|個塊/i;
  for (const t of templates) for (const word of [t.name, ...t.text.map(s => s.hint), ...t.ideas.flat()])
    for (const lang of ['en', ...languages]) assert.doesNotMatch(say(word, lang), block, lang);
});

test('a ready meme is read in any language without the Market', () => {
  const [first, second] = templates[1]!.ideas[0] as [string, string];
  for (const from of ['en', ...languages]) for (const to of ['en', ...languages]) {
    const meme = { lang: from, words: [say(first, from), say(second, from)] };
    assert.equal(typed(meme, to), false);
    assert.deepEqual(read(meme, to).words, [say(first, to), say(second, to)]);
  }
});

test('typed words come from the Market’s translation, line by line', () => {
  const ready = templates[1]!.ideas[0]![0]!;
  const meme = { lang: 'en', words: ['My cat unplugged it', '', ready] };
  assert.ok(typed(meme, 'de'));
  assert.deepEqual(read(meme, 'de').words, ['My cat unplugged it', '', say(ready, 'de')]);
  assert.deepEqual(read(meme, 'de', 'Meine Katze war’s\nirgendwas'), { words: ['Meine Katze war’s', '', say(ready, 'de')], translated: true });
  // One that lost a line can't be placed, so the words stay as written.
  assert.equal(read(meme, 'de', 'Meine Katze war’s').words[0], 'My cat unplugged it');
});

test('a scene from a newer app is left to its words', () => {
  const t = templates[0]!;
  const meme = { template: t.id, lang: 'en', words: t.text.map(() => 'hi'), moods: [], actors } as Meme;
  assert.ok(drawable(meme));
  assert.ok(!drawable({ ...meme, template: 'from-the-future' }));
  assert.ok(!drawable({ ...meme, words: ['hi'] }));
  assert.ok(!drawable(undefined));
});

test('a scene for two has a stand-in when no friend is in it', () => {
  const talk = templates.find(t => t.id === 'the-talk')!;
  // Ids inside a drawing count up, so they differ each time.
  const oriens = (cast: Meme['actors']) => scene(talk, cast).split('<g data-cast="').slice(1).map(g => g.slice(1).replace(/(orien|meme)\d+/g, ''));
  const [me, other] = oriens([{ seed: 5 }]);
  assert.ok(me && other);
  assert.equal(other, oriens([{ seed: 5 }, { seed: 6, stage: 'Regular' }])[1]);
  assert.equal(other, oriens([{ seed: 5 }])[1]);
});
