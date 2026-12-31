import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { test } from 'node:test';
import type { CommunityClient, CommunityRequest, Post } from '../src/services/community.ts';
import { LastShown, type Whose } from '../src/services/lastShown.ts';
import type { MessagesShown } from '../src/features/messages/model.ts';

// Outside the Svelte compiler a rune is only its starting value.
Object.assign(globalThis, { document: { hidden: false },
  $state: Object.assign((v: unknown) => v, { raw: (v: unknown) => v, snapshot: (v: unknown) => structuredClone(v) }) });
registerHooks({ load: (url, context, next) => /\.(wav|mp3|png|jpe?g|webp|svg|css)(\?|$)/.test(url)
  ? { format: 'module', source: 'export default ""', shortCircuit: true } : next(url, context) });
const { FeedState, FeedMemory } = await import('../src/features/community/feed.svelte.ts');
const { Mailbox } = await import('../src/features/messages/mailbox.svelte.ts');
const { keepShown } = await import('../src/features/messages/model.ts');

const wait = (ms = 0) => new Promise(resolve => setTimeout(resolve, ms));
const pages = {
  explorer: { epoch: 1 }, crew: { page: { crew: null }, list: null }, community: { board: {} }, messages: { inbox: { me: 7 } },
} as unknown as Parameters<typeof fill>[1];
function fill(last: LastShown, shown: { [K in 'explorer' | 'crew' | 'community' | 'messages']: any }, whose: Whose) {
  for (const page of names) last.put(page, shown[page], whose);
}
const names = ['explorer', 'crew', 'community', 'messages'] as const;

test('what a page showed comes back only for the wallet and account it was read for', () => {
  for (const change of [{ wallet: 'b' }, { account: 8 }, { account: null }, { account: undefined }] as Partial<Whose>[]) {
    let now: Whose = { wallet: 'a', account: 7 };
    const last = new LastShown(() => now);
    fill(last, pages, now);
    for (const page of names) assert.equal(last.get(page), pages[page]);
    const before = now;
    now = { ...now, ...change };
    for (const page of names) assert.equal(last.get(page), undefined, page + ' after ' + JSON.stringify(change));
    // An answer that was still on its way for the one before.
    fill(last, pages, before);
    for (const page of names) assert.equal(last.get(page), undefined);
    now = before;
    for (const page of names) assert.equal(last.get(page), undefined, 'gone for good');
  }
});

test('Messages noticing another account, or a lock, lets go of every page', () => {
  const now = { wallet: 'a', account: 7 };
  for (const next of [8, null, undefined]) {
    const last = new LastShown(() => now), mailbox = new Mailbox(last);
    mailbox.account(7);
    fill(last, pages, now);
    mailbox.account(7);
    assert.ok(last.get('community'));
    mailbox.account(next);
    for (const page of names) assert.equal(last.get(page), undefined);
  }
});

test('a visit to Messages keeps a few chats, and only the end of a long group', () => {
  const lines = (n: number) => ({ messages: Array.from({ length: n }, (_, i) => ({ id: i + 1 })), more: false });
  const threads = [['room', lines(60)], ['group:1', lines(250)], ['direct:9', lines(250)], ['group:2', { ...lines(5), ahead: true }],
    ...Array.from({ length: 10 }, (_, i) => ['direct:' + (20 + i), lines(1)])];
  const kept = keepShown({ inbox: {}, seen: {}, translating: true, threads,
    translations: Object.fromEntries(Array.from({ length: 900 }, (_, i) => ['k' + i, 'x'])) } as unknown as MessagesShown);
  const got = new Map(kept.threads);
  assert.equal(got.size, 12);
  assert.ok(!got.has('room') && !got.has('group:2'));
  assert.equal(got.get('group:1')!.messages.length, 100);
  assert.equal(got.get('group:1')!.messages.at(-1)!.id, 250);
  assert.equal(got.get('group:1')!.more, true);
  assert.equal(got.get('direct:9')!.messages.length, 250);
  assert.equal(Object.keys(kept.translations).length, 400);
});

const post = (id: number): Post => ({ id, kind: 'post', created: id, body: 'Words ' + id }) as Post;
/** A Market that answers when told to, and refuses anyone who isn't signed in, as the app does. */
function market(state: { me: number | null; posts: Post[]; fail?: string }) {
  const asked: { viewer: number | null; request: CommunityRequest }[] = [];
  const held: (() => void)[] = [];
  let hold = false;
  const client = {
    picture: async () => '',
    request: async (viewer: number | null, request: CommunityRequest) => {
      asked.push({ viewer, request });
      if (hold) await new Promise<void>(done => held.push(done));
      if (state.fail) throw state.fail;
      if (request.kind === 'board') return { you: state.me && { id: state.me, name: 'n' + state.me, verified: true }, board: { miners: [] } };
      if (viewer !== null && viewer !== state.me) throw 'account-changed';
      if (request.kind === 'feed') return { posts: state.posts, more: false, ranked: true, at: 1000 };
      if (request.kind === 'preference') return { on: false };
      if (request.kind === 'rays') return { balance: 5 };
      return { tags: [], people: [] };
    },
  } as unknown as CommunityClient;
  return { client, asked, hold: () => hold = true, release: async () => { hold = false; held.splice(0).forEach(done => done()); await wait(5); },
    feeds: () => asked.filter(a => a.request.kind === 'feed').length };
}
function open(client: CommunityClient, last: LastShown, memory: InstanceType<typeof FeedMemory>, initialPost?: number) {
  const feed = new FeedState(client, memory, { message() {}, explorer() {} }, 'en');
  const whose = last.now(), kept = last.get('community');
  if (kept) feed.restore(kept);
  const done = feed.refresh(initialPost);
  return { feed, kept, done, leave() {
    const shown = feed.shown();
    if (shown) last.put('community', shown, { wallet: whose.wallet, account: feed.you?.id ?? null });
    feed.dispose();
  } };
}
const ids = (feed: { posts: Post[] }) => feed.posts.map(p => p.id);

test('Community asks for the board and the feed together, once each', async () => {
  const state = { me: 7, posts: [post(1)] }, now = { wallet: 'a', account: 7 };
  const { client, asked, hold, release } = market(state);
  const last = new LastShown(() => now);
  hold();
  const visit = open(client, last, new FeedMemory(last));
  await wait(5);
  assert.deepEqual(asked.map(a => a.request.kind), ['board', 'feed']);
  await release(); await visit.done;
  assert.deepEqual(ids(visit.feed), [1]);
  assert.equal(asked.filter(a => a.request.kind === 'feed').length, 1);
  visit.leave();
});

test('a feed asked for as someone else is never shown, and the right one follows', async () => {
  // The app still thinks 7 is signed in; the Market says 8, then nobody.
  for (const me of [8, null]) {
    const now = { wallet: 'a', account: 7 };
    const { client, asked } = market({ me, posts: [post(1)] });
    const last = new LastShown(() => now);
    const visit = open(client, last, new FeedMemory(last));
    await visit.done;
    assert.deepEqual(ids(visit.feed), [1]);
    assert.equal(visit.feed.issue, '');
    assert.deepEqual(asked.filter(a => a.request.kind === 'feed').map(a => a.viewer), [7, me]);
    visit.leave();
    assert.equal(last.get('community'), undefined, 'not kept under the wrong account');
  }
  // Signed out for the app, signed in for the Market: that page was somebody's own.
  const now = { wallet: 'a', account: null };
  const { client, feeds } = market({ me: 8, posts: [post(1)] });
  const last = new LastShown(() => now);
  await open(client, last, new FeedMemory(last)).done;
  assert.equal(feeds(), 2);
});

test('coming back to Community draws the last feed at once, then the new one', async () => {
  const state = { me: 7, posts: Array.from({ length: 60 }, (_, i) => post(100 - i)) } as Parameters<typeof market>[0];
  let now: Whose = { wallet: 'a', account: 7 };
  const { client, hold, release } = market(state);
  const last = new LastShown(() => now), memory = new FeedMemory(last);
  const first = open(client, last, memory);
  await first.done; await wait(5);
  first.leave();

  state.posts = [post(200), post(100)];
  hold();
  const again = open(client, last, memory);
  assert.equal(again.feed.posts.length, 40, 'only the first posts are kept');
  assert.equal(again.feed.you?.id, 7);
  await wait(5); await release(); await again.done; await wait(5);
  assert.deepEqual(ids(again.feed), [200, 100]);
  assert.equal(again.feed.earned, undefined, 'Rays from in between are not announced');

  // Someone already reading keeps their place; what is newer waits behind the button.
  again.leave();
  state.posts = [{ ...post(300), created: 2000 }, post(100)];
  const reading = open(client, last, memory);
  reading.feed.scroller = { scrollTop: 400, querySelector: () => null } as unknown as HTMLElement;
  await reading.done;
  assert.deepEqual(ids(reading.feed), [200, 100]);
  assert.deepEqual(reading.feed.fresh.map(p => p.id), [300]);
  reading.leave();

  // A read that fails says so, over what is still there.
  state.fail = 'offline';
  const failed = open(client, last, memory);
  await failed.done;
  assert.ok(failed.feed.issue);
  assert.deepEqual(ids(failed.feed), [200, 100]);
  failed.leave();
  state.fail = undefined;

  // A post opened from elsewhere is over the kept feed.
  const shared = open(client, last, memory, 100);
  assert.equal(shared.feed.view.id, 100);
  await shared.done;
  shared.leave();

  for (const next of [{ wallet: 'b', account: 7 }, { wallet: 'a', account: 8 }, { wallet: 'a', account: null }]) {
    now = { wallet: 'a', account: 7 };
    state.me = 7;
    const mine = open(client, last, memory);
    await mine.done;
    mine.leave();
    assert.ok(last.get('community'));
    now = next;
    state.me = next.account;
    const other = open(client, last, memory);
    assert.equal(other.kept, undefined);
    assert.equal(other.feed.board, undefined);
    assert.equal(other.feed.posts.length, 0);
    await other.done;
    other.leave();
  }
});

test('Community lets go of every page when the Market says the account changed', async () => {
  const state = { me: 7, posts: [post(1)] }, now = { wallet: 'a', account: 7 };
  const { client } = market(state);
  const last = new LastShown(() => now), memory = new FeedMemory(last);
  const visit = open(client, last, memory);
  await visit.done;
  fill(last, pages, now);
  state.me = 8;
  await visit.feed.refresh();
  for (const page of names) assert.equal(last.get(page), undefined);
  visit.leave();
});
