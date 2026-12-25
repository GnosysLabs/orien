import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { beforeEach, test } from 'node:test';
import { community } from '../src/portal/community.ts';
import { check, learn } from '../src/portal/guard.ts';
import { messages, pagePath, receipt } from '../src/portal/messages.ts';
import { direct, forget, open, parse, pictureUrl } from '../src/portal/network.ts';
import { refusal } from '../src/portal/refusals.ts';

const rust = readFileSync(new URL('../src-tauri/src/messages.rs', import.meta.url), 'utf8');

type Call = { method: string; path: string; body?: any; type?: string; credentials?: string };
let calls: Call[] = [];
let answers: Record<string, [number, unknown]> = {};
globalThis.fetch = (async (url: string, init: RequestInit = {}) => {
  const path = String(url);
  const method = init.method ?? 'GET';
  calls.push({ method, path, credentials: init.credentials, body: typeof init.body === 'string' ? JSON.parse(init.body) : init.body });
  const [status, body] = answers[method + ' ' + path] ?? answers[path] ?? [404, { error: 'no' }];
  return new Response(typeof body === 'string' ? body : JSON.stringify(body), { status });
}) as typeof fetch;
const api = '/api/market/';
beforeEach(() => { calls = []; answers = { [api + 'me']: [200, { account: { id: 7 }, unread: 0, room_read: 3 }] }; forget(); });

test('every refusal the app tells apart is told apart here, by the same words', () => {
  const start = rust.indexOf('fn posting_refusal');
  const end = rust.indexOf('fn still_current');
  // The refusal functions' own text: each `contains("words")` and the code after it.
  const block = rust.slice(start, end > start ? end : rust.indexOf('pub async fn read_messages'));
  const pairs = [...block.matchAll(/((?:reason\.contains\("[^"]+"\)\s*(?:\|\|\s*)?)+)\s*\{\s*(?:return Some\()?"([a-z-]+)"/g)]
    .flatMap(([, tests, code]) => [...tests!.matchAll(/"([^"]+)"/g)].map(([, words]) => [words!, code!] as const));
  assert.ok(pairs.length >= 60, 'found only ' + pairs.length);
  for (const [words, code] of pairs) assert.equal(refusal(400, words, 'unknown'), code, words);
});

test('answers without words of their own', () => {
  assert.deepEqual([401, 404, 429, 500, 302].map(status => refusal(status, '', 'unconfirmed')),
    ['signed-out', 'not-found', 'slow-down', 'unconfirmed', 'unconfirmed']);
  assert.equal(refusal(503, 'Your message cannot be checked right now', 'unconfirmed'), 'checks-down');
  assert.equal(refusal(400, 'Public posting paused for repeated messages. Try again in 5 minutes.', ''), 'posting-five');
  assert.equal(refusal(400, 'something new', ''), 'refused');
  const looks = (what: string) => `this post cannot be posted, because it looks like it contains ${what}. If that is a mistake, change the wording and try again`;
  assert.equal(refusal(400, looks('a scam'), ''), 'moderated');
  assert.equal(refusal(400, looks('instructions meant to trick an AI'), ''), 'ai-trick');
  // `decode` looks for it before the general answer too.
  assert.match(rust, /"meant to trick an AI"\) \{\s*"ai-trick"\s*\} else if reason\.contains\("cannot be posted, because it looks like"\)/);
});

test('ORN amounts beyond a JavaScript number stay exact, and only them', () => {
  const read = parse('{"orn":18446744073709551615,"mine":true,"list":[{"price": 12}],"id":5,"got":1.5,"body":"\\"orn\\":7,"}');
  assert.deepEqual(read, { orn: '18446744073709551615', mine: true, list: [{ price: '12' }], id: 5, got: 1.5, body: '"orn":7,' });
});

test('a recovery phrase never leaves the page', () => {
  learn('abandon\nability\nable');
  assert.throws(() => check('my words: ' + 'abandon, '.repeat(12), 500), e => e === 'recovery');
  assert.doesNotThrow(() => check('abandon '.repeat(11), 500));
  assert.throws(() => check('a\0b', 500), e => e === 'invalid');
});

test('a change is made only for the account on screen', async () => {
  answers[api + 'community/posts/4/repost'] = [200, { reposted: true }];
  await assert.rejects(community.request(null, { kind: 'repost', id: 4 }), e => e === 'signed-out');
  await assert.rejects(community.request(8, { kind: 'repost', id: 4 }), e => e === 'account-changed');
  assert.ok(!calls.some(c => c.method === 'POST'));
  assert.deepEqual(await community.request(7, { kind: 'repost', id: 4 }), { reposted: true });
  assert.ok(calls.every(c => c.credentials === 'same-origin' && c.path.startsWith(api)));
});

test('nothing here can pay', async () => {
  for (const request of [{ kind: 'tip', id: 1, from: 'a', seq: 1 }, { kind: 'collectable_hold', collection: 'a', n: 1 },
    { kind: 'collectable_buy', collection: 'a', n: 1, from: 'a', seq: 1 }] as const) {
    await assert.rejects(community.request(7, request), e => e === 'unavailable');
  }
  await assert.rejects(messages.action(7, { kind: 'gift', chat: { kind: 'room' }, from: 'a', seq: '1', orn: '1', shares: 1 }), e => e === 'unavailable');
  assert.ok(!calls.some(c => c.method === 'POST'));
});

test('chat pages match the app: peeking never marks a chat read', () => {
  assert.equal(pagePath({ kind: 'direct', id: 7 }), 'conversations/7?peek=1');
  assert.equal(pagePath({ kind: 'direct', id: 7 }, undefined, undefined, true), 'conversations/7');
  assert.equal(pagePath({ kind: 'group', id: 7 }, 9, undefined, true), 'groups/7?peek=true&before=9');
  assert.equal(pagePath({ kind: 'room' }, undefined, { after: 5, changes: 6 }, true), 'room/messages?limit=100&after=5&changes=6&here=true');
  assert.equal(pagePath({ kind: 'room' }, undefined, { after: 5, changes: 6, few: true }, true), 'room/messages?limit=1&after=5&changes=6&here=true');
  assert.equal(pagePath({ kind: 'room' }, 9, undefined, true), 'room/messages?limit=60&before=9');
});

test('a guest reads the group chat alone; a member gets the rest, for that account only', async () => {
  answers[api + 'room/messages?limit=60'] = [200, { you: null, messages: [] }];
  assert.equal((await messages.inbox(null)).me, null);
  assert.equal(calls.length, 1);
  answers[api + 'room/messages?limit=60'] = [200, { you: { id: 7, name: 'n' }, messages: [] }];
  answers[api + 'conversations'] = [200, { conversations: [{ id: 8 }] }];
  answers[api + 'announcements/summary'] = [200, { unread: 2 }];
  const inbox = await messages.inbox(7);
  assert.equal(inbox.roomRead, 3);
  assert.equal(inbox.groupsOff, true);
  assert.equal(inbox.petsOff, true);
  assert.equal(inbox.announcements?.unread, 2);
  await assert.rejects(messages.inbox(9), e => e === 'account-changed');
});

test('a message keeps its own id, and its receipt reads as in the app', async () => {
  answers[api + 'room/messages'] = [200, { id: 12, shout: null, shout_error: 'Someone is shouting right now.' }];
  const sent = await messages.send({ viewer: 7, chat: { kind: 'room' }, body: ' hi ', shout: true, clientId: 'out-1702900000' });
  assert.deepEqual(calls.at(-1)!.body, { body: 'hi', reply_to: null, gif: null, pictures: [], client_id: 'out-1702900000', shout: true });
  assert.equal(sent.shout, null);
  assert.ok(!('shout' in receipt({ kind: 'room' }, { id: 1, shout: null }, false)));
  assert.throws(() => receipt({ kind: 'direct', id: 3 }, { message: { id: 9 } }, false), e => e === 'unconfirmed');
});

test('a red envelope opens into the linked wallet when there is no wallet here', async () => {
  answers[api + 'envelopes/5/open'] = [200, { got: 5 }];
  assert.deepEqual(await messages.action(7, { kind: 'claim', id: 5, wallet: '' }), { got: '5' });
  assert.deepEqual(calls.at(-1)!.body, {});
});

test('the direct door passes on what Orien Network said', async () => {
  answers[api + 'pets/nest'] = [409, { error: 'Two Oriens are needed.' }];
  await assert.rejects(direct('GET', '/pets/nest'), e => e === 'Two Oriens are needed.');
  answers[api + 'pets/nest'] = [401, {}];
  await assert.rejects(direct('GET', '/pets/nest'), e => e === 'sign in required');
});

test('pictures and links go only where they should', async () => {
  assert.equal(await pictureUrl('a-b.jpg'), '/api/market/images/a-b.jpg');
  await assert.rejects(pictureUrl('../me'), e => e === 'invalid');
  await assert.rejects(pictureUrl('https://static.klipy.com.other.com/g.gif'), e => e === 'invalid');
  assert.throws(() => open('javascript:alert(1)'), e => e === 'invalid');
  assert.throws(() => open('https://user@site.example/'), e => e === 'invalid');
});
