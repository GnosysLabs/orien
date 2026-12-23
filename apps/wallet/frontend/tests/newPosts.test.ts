import assert from 'node:assert/strict';
import { test } from 'node:test';
import { newest, newPost, postsOf } from '../src/services/newPosts.ts';

const post = (id: number, more = {}) => ({ id, kind: 'post', created: id, body: 'Hi', mine: false, ...more });
const read = (...posts: unknown[]) => postsOf({ posts })!;

test('a post above the highest one seen is new', () => {
  const seen = newest(read(post(9), post(7)), 0);
  assert.equal(seen, 9);
  assert.equal(newPost(read(post(9), post(7)), seen), false);
  assert.equal(newPost(read(post(10), post(9)), seen), true);
  assert.equal(newPost(read(post(3)), 0), true);
});

test('your own post is not new, and does not cover one by someone else', () => {
  assert.equal(newPost(read(post(10, { mine: true })), 9), false);
  assert.equal(newPost(read(post(11, { mine: true }), post(10)), 9), true);
});

test('an old post shared again, a network post and a hidden one are not new', () => {
  assert.equal(newPost(read(post(4, { feed_id: 12, reposted_by: { id: 2, name: 'mia' } })), 9), false);
  assert.equal(newPost(read(post(12, { kind: 'supply' }), post(13, { hidden: true })), 9), false);
});

test('taking a post down does not make older ones new', () => {
  assert.equal(newest(read(post(8)), 9), 9);
  assert.equal(newPost(read(post(8)), 9), false);
});

test('an answer that is not a page of posts changes nothing', () => {
  for (const page of [null, {}, { posts: 'x' }]) assert.equal(postsOf(page), null);
  assert.deepEqual(read(null, { id: 'x' }), []);
});
