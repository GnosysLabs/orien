import assert from 'node:assert/strict';
import { test } from 'node:test';
import { excerpt, foundText, PastSearch, searchWords } from '../src/features/messages/search.ts';
import { searchPath } from '../src/portal/messages.ts';
import { matchesMessage, type Message } from '../src/services/messages.ts';

const m = (id: number, body: string, extra: Partial<Message> = {}): Message => ({ id, created: id, body, author: { id: 7, name: 'Mira' }, ...extra });
const find = (message: Message, term: string, others: string[] = []) => foundText(message, searchWords(term), 'Mira', message.body, others);

test('words are found in any order and case, in the words, the name or the translation', () => {
  const said = m(1, 'The Blue Train');
  for (const term of ['train blue', 'TRAIN', 'mira train', '@mir blue', '@mira']) assert.equal(find(said, term), 'The Blue Train', term);
  assert.equal(find(said, 'tren azul', ['El tren azul']), 'El tren azul');
  for (const term of ['train red', '@ira', '', '@', '@ana']) assert.equal(find(said, term), undefined, term);
  for (const kind of ['deleted', 'system', 'photo', 'gif']) assert.equal(find(m(1, 'Photo', { kind }), 'photo'), undefined, kind);
  assert(matchesMessage(said, 'train blue') && !matchesMessage(said, 'train red'));
});

test('an excerpt starts near the match and marks it', () => {
  assert.deepEqual(excerpt('Pay 1.5 (ORN) now', ['(orn)', 'pay']), ['', 'Pay', ' 1.5 ', '(ORN)', ' now']);
  const long = excerpt('word '.repeat(60) + 'needle here', ['needle']);
  assert(long[0]!.startsWith('…word') && long[0]!.length < 60);
  assert.equal(long[1], 'needle');
  assert.deepEqual(excerpt('今天的奖励', ['奖励']), ['今天的', '奖励', '']);
});

const pages = (last: number) => async (_: unknown, _chat: unknown, before = last + 1) => {
  const from = Math.max(1, before - 60);
  return { messages: Array.from({ length: before - from }, (_, i) => m(from + i, from + i === 5 ? 'a needle' : 'hay')), more: from > 1 };
};
const matches = (message: Message) => message.body.includes('needle');

test('the Market searches on while it finds nothing, and stops at a find', async () => {
  const asked: (number | undefined)[] = [];
  const search = async (_: unknown, _chat: unknown, _term: string, before?: number) => {
    asked.push(before);
    return before ? { messages: [m(5, 'a needle')], next: 5 } : { messages: [], next: 50 };
  };
  const found: number[] = [];
  const past = new PastSearch({ search, thread: () => { throw 'unavailable'; } }, 1, { kind: 'room' }, { messages: [m(100, 'hay')], more: true });
  const next = await past.run('needle', matches, () => true, step => found.push(...step.messages.map(x => x.id)));
  assert.deepEqual([asked, found, next], [[undefined, 50], [5], 5]);
});

test('a search asks for translations in the language they are read in', async () => {
  const asked: (string | undefined)[] = [];
  const search = async (_: unknown, _chat: unknown, _term: string, _before?: number, lang?: string) => { asked.push(lang); return { messages: [], next: null }; };
  const past = new PastSearch({ search, thread: () => { throw 'unavailable'; } }, 1, { kind: 'room' }, { messages: [], more: false });
  for (const lang of ['de', undefined]) await past.run('esel', matches, () => true, () => {}, undefined, lang);
  assert.deepEqual(asked, ['de', undefined]);
  assert.equal(searchPath({ kind: 'room' }, 'esel', 9, 'zh-TW'), 'room/search?q=esel&before=9&lang=zh-TW');
  assert.equal(searchPath({ kind: 'group', id: 7 }, 'esel'), 'groups/7/search?q=esel');
});

test('an older Market is read back page by page, once', async () => {
  let asks = 0, reads = 0;
  const thread = pages(400);
  const client = { search: async () => { ++asks; throw 'not-found'; }, thread: async (v: unknown, c: unknown, before?: number) => { ++reads; return thread(v, c, before); } };
  const past = new PastSearch(client, 1, { kind: 'room' }, { messages: [m(341, 'hay')], more: true });
  for (let i = 0; i < 2; ++i) {
    const found: number[] = [];
    let more = true;
    await past.run('needle', matches, () => true, step => { found.push(...step.messages.map(x => x.id)); more = step.more; });
    assert.deepEqual([found, more], [[5], false]);
  }
  assert.deepEqual([asks, reads], [1, 6]);
  // Typing on stops it before the next page.
  const stopped = new PastSearch(client, 1, { kind: 'room' }, { messages: [m(341, 'hay')], more: true });
  let alive = true;
  await stopped.run('needle', matches, () => alive, () => { alive = false; });
  assert.equal(reads, 7);
});
