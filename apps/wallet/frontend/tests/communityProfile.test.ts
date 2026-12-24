import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { test } from 'node:test';
import type { CommunityClient, CommunityRequest } from '../src/services/community.ts';

// Outside the Svelte compiler a rune is only its starting value.
Object.assign(globalThis, { $state: Object.assign((v: unknown) => v, { raw: (v: unknown) => v }), document: { hidden: false } });
// Sounds and pictures come in through Vite; here they are only names.
registerHooks({ load: (url, context, next) => /\.(wav|mp3|png|jpe?g|webp|svg|css)(\?|$)/.test(url)
  ? { format: 'module', source: 'export default ""', shortCircuit: true } : next(url, context) });
const { FeedState, FeedMemory } = await import('../src/features/community/feed.svelte.ts');

const wait = (ms = 0) => new Promise(resolve => setTimeout(resolve, ms));

/** A Market whose board answers one at a time, when told to. */
function market() {
  const boards: (() => void)[] = [], asked: CommunityRequest[] = [];
  const client = {
    picture: async () => '',
    request: (_viewer: number | null, request: CommunityRequest) => {
      asked.push(request);
      if (request.kind === 'board') return new Promise(done => boards.push(() => done({ you: null, board: { miners: [] } })));
      if (request.kind === 'profile') return Promise.resolve({ account: { id: 7, name: request.name }, wallets: [] });
      if (request.kind === 'feed') return Promise.resolve({ posts: [], more: false });
      return Promise.resolve({ tags: [], people: [] });
    },
  } as unknown as CommunityClient;
  return { client, boards, asked };
}

test('View profile from another page stays open when Community’s own board comes second', async () => {
  const { client, boards, asked } = market();
  const memory = new FeedMemory();
  memory.filter = 'people';
  const feed = new FeedState(client, memory, { message() {}, explorer() {} }, 'en');
  void feed.ready();
  const refreshed = feed.refresh();
  // The hover card's board is first, and the page opens the profile that was asked for.
  boards[0]!();
  await wait();
  assert.ok(feed.board);
  feed.profile('mira');
  boards[1]!();
  await refreshed;
  await wait();
  assert.equal(feed.view.query.about, 'mira');
  assert.equal(feed.view.profile?.account.name, 'mira');
  assert.equal(asked.filter(r => r.kind === 'feed').length, 1, 'the profile is read once');
  assert.equal(feed.busy, false);
  // Back is the feed, on the tab last used.
  assert.ok(feed.back());
  assert.equal(feed.view.query.about, undefined);
  assert.equal(feed.view.query.only, 'people');
  feed.dispose();
});

test('with nothing asked for, Community opens on the tab last used', async () => {
  const { client, boards } = market();
  const memory = new FeedMemory();
  memory.filter = 'following';
  const feed = new FeedState(client, memory, { message() {}, explorer() {} }, 'en');
  void feed.ready();
  const refreshed = feed.refresh();
  boards[0]!();
  await wait();
  boards[1]!();
  await refreshed;
  assert.equal(feed.view.query.only, 'following');
  feed.dispose();
});
