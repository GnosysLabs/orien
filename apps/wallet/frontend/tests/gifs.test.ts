import assert from 'node:assert/strict';
import { test } from 'node:test';
import { GifCache } from '../src/services/gifs.ts';

test('trending pages share a five-minute window and typed searches only share pending requests', async t => {
  const cache = new GifCache();
  let now = 1000;
  t.mock.method(Date, 'now', () => now);
  let calls = 0;
  const load = async () => ({
    gifs: [{ id: String(++calls), url: 'full', preview: 'small', width: 100, height: 100 }], next: null,
  });

  const first = cache.page('', 1, load);
  assert.equal(cache.page('', 1, load), first);
  await first;
  now += 299_999;
  await cache.page('', 2, load);
  await cache.page('', 1, load);
  assert.equal(calls, 2);
  now++;
  await cache.page('', 1, load);
  await cache.page('', 2, load);
  assert.equal(calls, 4);

  const pending = cache.page('cat', 1, load);
  assert.equal(cache.page('cat', 1, load), pending);
  await pending;
  await cache.page('cat', 1, load);
  assert.equal(calls, 6);
});

test('a canceled request from a previous view cannot replace the current trending page', async () => {
  const cache = new GifCache();
  const result = { gifs: [{ id: '1', url: 'full', preview: 'small', width: 100, height: 100 }], next: null };
  const old = cache.page('', 1, async () => { throw new Error('locked'); });
  cache.leaveView();
  const fresh = await cache.page('', 1, async () => result);
  await assert.rejects(old, /locked/);
  assert.equal(fresh, result);
});

test('previews share downloads, retry failures, and evict the least recently used image', async () => {
  const cache = new GifCache();
  const load = async () => 'image';
  const pending = cache.image('a', load);
  assert.equal(cache.image('a', load), pending);
  await pending;
  await assert.rejects(cache.image('b', async () => { throw new Error('offline'); }));
  assert.equal(await cache.image('b', load), 'image');

  for (let i = 0; i < 94; i++) await cache.image(String(i), load);
  assert.equal(await cache.cachedImage('a'), 'image');
  await cache.image('new', load);
  assert.equal(cache.cachedImage('b'), undefined);
  assert.equal(await cache.cachedImage('a'), 'image');
});
