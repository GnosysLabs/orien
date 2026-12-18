import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lit, problem, unlit, visible, type Post } from '../src/services/community.ts';
import { countdown, left, minutesUntil, yours } from '../src/features/community/spotlight.ts';
import { sampleCommunity } from '../src/preview/community.ts';
import { sampleMessenger } from '../src/preview/messages.ts';
import { labels } from '../src/labels.ts';
import type { Display } from '../src/preferences.svelte.ts';

const post = (id: number, fields: Partial<Post> = {}): Post =>
  ({ id, kind: 'post', created: id, body: 'Words', ...fields });
const format: Display['format'] = (key, ...values) => key.replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)]));
const now = 1_800_000_000;

test('posts in the spotlight leave the list below while they are on top', () => {
  const top = [post(9, { spotlight: { starts: now - 60, ends: now + 600 } })];
  const list = [
    post(12), post(9), // the same post at its usual place
    post(9, { feed_id: 15, reposted_by: { id: 3, name: 'river' } }), // a plain repost of it
    post(16, { quote: post(9) }), // a quote of it is a post of its own
    post(4),
  ];
  assert.deepEqual(unlit(list, top).map(p => p.feed_id ?? p.id), [12, 16, 4]);
  assert.equal(unlit(list, []), list);
});

test('a spotlight that has ended drops out, and its post goes back in the list', () => {
  const spotlight = [
    post(9, { spotlight: { starts: now - 3600, ends: now + 30 } }),
    post(8, { spotlight: { starts: now - 7200, ends: now } }),
    post(7, { spotlight: { starts: now - 60, ends: now + 60 }, hidden: true }),
    post(6),
  ];
  assert.deepEqual(lit(spotlight, now).map(p => p.id), [9]);
  assert.deepEqual(lit(undefined, now), []);
  const list = [post(9), post(8), post(5)];
  assert.deepEqual(unlit(list, lit(spotlight, now)).map(p => p.id), [8, 5]);
  assert.deepEqual(unlit(list, lit(spotlight, now + 30)).map(p => p.id), [9, 8, 5]);
});

test('time left reads in minutes up to an hour, then in hours and minutes', () => {
  assert.deepEqual(left(now + 1, now), { hours: 0, minutes: 1 });
  assert.deepEqual(left(now + 3600, now), { hours: 0, minutes: 60 });
  assert.deepEqual(left(now + 3605, now), { hours: 0, minutes: 60 });
  assert.deepEqual(left(now + 3631, now), { hours: 1, minutes: 1 });
  assert.deepEqual(left(now - 5, now), { hours: 0, minutes: 0 });
  assert.equal(countdown(now + 59, now, format), 'Spotlight · 1 min left');
  assert.equal(countdown(now + 52 * 60, now, format), 'Spotlight · 52 min left');
  assert.equal(countdown(now + 80 * 60, now, format), 'Spotlight · 1 h 20 min left');
  assert.equal(countdown(now + 7200, now, format), 'Spotlight · 2 h left');
  assert.equal(yours(now + 600, now, format), 'Your post is in the spotlight for 10 more min.');
  assert.equal(yours(now + 100 * 60, now, format), 'Your post is in the spotlight for 1 h 40 min more.');
  assert.equal(yours(now + 3 * 3600, now, format), 'Your post is in the spotlight for 3 more hours.');
  assert.equal(minutesUntil(now + 61, now), 2);
  assert.equal(minutesUntil(now - 61, now), 1);
});

test('the spotlight refusals are told in the Market’s words, each one a label', () => {
  const known = new Set<string>(labels);
  for (const code of ['spotlight-own', 'spotlight-gone', 'spotlight-kind', 'spotlight-have', 'spotlight-full', 'spotlight-hours']) {
    const words = problem(code);
    assert.notEqual(words, problem('anything else'), code);
    assert.ok(known.has(words), 'not a label: ' + words);
  }
});

test('the preview brings two posts in the spotlight on People’s first page only, and one more once bought', async () => {
  const community = sampleCommunity(sampleMessenger().sharePost);
  const first = await community.request(1, { kind: 'feed', only: 'people' });
  assert.equal(first.spotlight?.length, 2);
  assert.ok(first.spotlight!.every(p => p.spotlight && p.spotlight.ends > Date.now() / 1000));
  assert.ok(first.posts.some(p => p.id === first.spotlight![1]!.id), 'still at its usual place for older apps');
  assert.equal((await community.request(1, { kind: 'feed', only: 'following' })).spotlight, undefined);
  assert.equal((await community.request(1, { kind: 'feed', only: 'people', tag: 'mining' })).spotlight, undefined);
  const status = await community.request(1, { kind: 'spotlight' });
  assert.equal(status.live, 2);
  assert.equal(status.mine, null);
  await assert.rejects(community.request(1, { kind: 'spotlight_buy', post: 100, hours: 1 }), e => e === 'spotlight-own');
  await assert.rejects(community.request(1, { kind: 'spotlight_buy', post: 98, hours: 4 }), e => e === 'spotlight-hours');
  await assert.rejects(community.request(1, { kind: 'spotlight_buy', post: 98, hours: 3 }), e => e === 'short');
  const bought = await community.request(1, { kind: 'spotlight_buy', post: 98, hours: 2 });
  assert.equal(bought.mine?.post, 98);
  assert.equal(bought.live, 3);
  await assert.rejects(community.request(1, { kind: 'spotlight_buy', post: 98, hours: 1 }), e => e === 'spotlight-have');
  const next = await community.request(1, { kind: 'feed', only: 'people' });
  assert.deepEqual(next.spotlight?.map(p => p.id), [98, 93, 100]);
  assert.ok(next.spotlight!.every(visible));
  const rays = await community.request(1, { kind: 'rays' });
  assert.deepEqual(rays.spotlights?.map(s => [s.post, s.hours, s.rays]), [[98, 2, 200], [98, 1, 100]]);
});
