import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readSign, SIGN_DAYS, signShows } from '../src/features/home/news.ts';

const day = 86_400_000;

test('the Now open sign shows until the Exchange is opened or two weeks pass', () => {
  const now = 1_800_000_000_000;
  assert.equal(signShows({}, now), true);
  assert.equal(signShows({ since: now - 3 * day }, now), true);
  assert.equal(signShows({ since: now - SIGN_DAYS * day }, now), false);
  assert.equal(signShows({ since: now, seen: true }, now), false);
  assert.equal(signShows({ seen: true }, now), false);
});

test('anything odd kept in storage reads as never shown', () => {
  assert.deepEqual(readSign(null), { since: undefined, seen: false });
  assert.deepEqual(readSign('nonsense'), {});
  assert.deepEqual(readSign('[1]'), { since: undefined, seen: false });
  assert.deepEqual(readSign('{"since":"x","seen":"yes"}'), { since: undefined, seen: false });
  assert.deepEqual(readSign('{"since":5,"seen":true}'), { since: 5, seen: true });
});
