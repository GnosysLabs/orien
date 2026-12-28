import assert from 'node:assert/strict';
import { test } from 'node:test';
import { append, newSales, problem, arrange, cursor, freshPosts, klipy, linked, offers, ready, unseenPosts, video,
  visible, type Draft, type Post, type Rays } from '../src/services/community.ts';
import { confirmed, current, reviewTip, tipWallet } from '../src/features/community/tips.ts';
import { sampleCommunity } from '../src/preview/community.ts';
import { sampleMessenger } from '../src/preview/messages.ts';

const post = (id: number, fields: Partial<Post> = {}): Post =>
  ({ id, kind: 'post', created: id, body: 'Words', ...fields });

test('reposts and hidden rows advance the feed cursor independently of the rendered post', () => {
  const existing = [post(10, { feed_id: 99 }), post(7)];
  const next = append(existing, { posts: [post(7), post(10), post(4, { hidden: true })], more: true });
  assert.deepEqual(next.posts.map(cursor), [99, 7, 10, 4]);
  assert.deepEqual(next.posts.filter(visible).map(p => p.id), [10, 7, 10]);
  assert.equal(append(next.posts, { posts: [post(4)], more: true }).more, false);
  const newRows = freshPosts(existing, { posts: [
    post(104, { mine: true }), post(103, { hidden: true }), post(102, { kind: 'swap' }),
    post(5, { feed_id: 101, mine: true, reposted_by: { id: 2, name: 'alex' } }), post(100), post(99),
  ], more: false });
  assert.deepEqual(newRows.map(cursor), [101, 100]);
});

test('For you offers only posts written since it was ranked, not old ones that changed places', () => {
  const current = [post(100), post(90)];
  const page = { posts: [post(80), post(100), post(120), post(121, { mine: true }), post(122, { hidden: true })], more: false };
  assert.deepEqual(unseenPosts(current, page, 110).map(p => p.id), [120]);
});

test('only names in the server mention list become profile links', () => {
  const body = 'Hi @Mira @fake a@Mira #Good_tag #123 https://example.org/@Mira#tag).';
  const parts = linked(body, ['mira']);
  assert.equal(parts.map(p => p.text).join(''), body);
  assert.deepEqual(parts.flatMap(p => p.name ?? []), ['Mira']);
  assert.deepEqual(parts.flatMap(p => p.tag ?? []), ['good_tag']);
  assert.deepEqual(parts.flatMap(p => p.url ?? []), ['https://example.org/@Mira#tag']);
  assert.equal(video('https://youtu.be/abcdefghijk?t=50'), 'abcdefghijk');
  assert.equal(video('https://bad.example/watch?v=abcdefghijk'), undefined);
  assert.equal(video('Watch https://m.youtube.com/watch?list=1&v=ABcD-e_f123&t=5'), 'ABcD-e_f123');
  for (const path of ['live', 'embed', 'shorts']) {
    assert.equal(video('https://www.youtube.com/' + path + '/ABcD-e_f123?feature=share'), 'ABcD-e_f123');
  }
  assert.equal(video('https://youtu.be/abcdefghijkX'), undefined);
  assert(klipy('https://static1.klipy.com/media/file.gif'));
  assert(!klipy('https://static.klipy.com.example.org/file.gif'));
});

test('an @ offers those near first, then whom the Market finds, each once and never yourself', () => {
  const people = (...names: string[]) => names.map(name => ({ name }));
  const names = (term: string, near: string[], found: string[]) => offers(term, people(...near), people(...found), 'Rowan').map(p => p.name);
  assert.deepEqual(names('', ['mira', 'rowan', 'mira', 'alex_m'], ['Alex_M', 'jules']), ['mira', 'alex_m', 'jules']);
  assert.deepEqual(names('l', ['alex_m', 'liam'], ['lena', 'jules', 'mira']), ['liam', 'lena', 'alex_m', 'jules']);
  assert.deepEqual(names('LE', ['mira'], ['lena', 'alex_m']), ['lena', 'alex_m']);
  assert.equal(names('', [], Array.from({ length: 20 }, (_, i) => 'member' + i)).length, 8);
});

test('one level of nested answers, including replies whose parents are gone', () => {
  const rows = arrange([post(1), post(2, { reply_to: 1 }), post(3, { reply_to: 42 }), post(4, { reply_to: 1 })]);
  assert.deepEqual(rows.map(r => [r.root.id, r.children.map(p => p.id)]), [[1, [2,4]], [3, []]]);
});

test('poll and quote validation, character limits and in-flight drafts', () => {
  const draft: Draft = { body: '  ', photos: [] };
  assert(!ready(draft, 500));
  draft.photos.push({ data: 'preview' });
  assert(ready(draft, 500));
  draft.quote = post(1);
  assert(!ready(draft, 500));
  draft.body = '🌅';
  assert(ready(draft, 1));
  draft.photos = [];
  draft.poll = { options: ['one', ' '], hours: 24 };
  assert(!ready(draft, 500));
  draft.poll.options[1] = 'two';
  assert(ready(draft, 500));
  draft.sending = true;
  assert(!ready(draft, 500));
});

test('tips require a current, fresh order and a matching confirmed Send receipt', async () => {
  const owner = 'a'.repeat(64), to = 'b'.repeat(64);
  const controls = {
    choose() {}, async balances() { return {}; },
    payments: {
      async quote() { return { amount:'5', fee:'0.1', total:'5.1', after:'14.9', problem:null }; },
      async submit(): Promise<never> { throw new Error('Unexpected submission'); },
      async save(): Promise<never> { throw new Error('Unexpected contact write'); },
    },
  };
  const snapshot = {
    overview: { address:owner, balance:'20', staked:null, answered:1, validators:1, epoch:1, quorum:true },
    entries: [], payment: { sequence:'7', approval:'device' as const, most:null },
  };
  assert.equal(tipWallet(undefined, snapshot), undefined);
  const wallet = tipWallet(controls, snapshot)!;
  const order = await reviewTip(wallet, to, '5');
  assert(current(wallet, order, to));
  assert(!current({ ...wallet, balance:'10' }, order, to));
  assert(!current({ ...wallet, state:{ ...wallet.state, sequence:'8' } }, order, to));
  assert(!current(wallet, order, owner));
  const pending = { to, amount:'5', fee:'0.1', total:'5.1', digest:'sample-pending' };
  await assert.rejects(reviewTip({ ...wallet, state:{...wallet.state, pending} }, to, '5'));
  const receipt = { to, reference:owner + '/7', fee:'0.1', amount:'5' };
  assert.deepEqual(confirmed(order, receipt), { from:owner, seq:7 });
  for (const change of [{to:owner}, {reference:owner + '/8'}, {fee:'0.3'}, {amount:'15'}]) {
    assert.throws(() => confirmed(order, {...receipt, ...change}));
  }
});

test('offline posting, reacting, answering, sharing, voting, following and blocking stay isolated', async () => {
  const messages = sampleMessenger();
  const client = sampleCommunity(messages.sharePost);
  const read = client.request.bind(client);
  const first = await read(1, { kind:'feed', only:'people' });
  const second = await read(1, { kind:'feed', only:'people', before:cursor(first.posts.at(-1)!) });
  assert(first.more && second.posts.length && !second.posts.some(p => first.posts.some(q => q.id === p.id)));
  const poll = first.posts.find(p => p.poll)!;
  const vote = await read(1, { kind:'vote',id:poll.id,option:0 });
  assert.equal(vote.voted, 0);
  assert.equal(vote.total, poll.poll!.total + 1);
  const {id} = await read(1, {kind:'publish',post:{body:'new post'}});
  const reply = await read(1, {kind:'publish',post:{parent:id,body:'new reply'}});
  await read(1, {kind:'publish',post:{parent:id,reply_to:reply.id,body:'nested'}});
  await read(1, {kind:'react',id:reply.id,emoji:'🔥'});
  const thread = await read(1, {kind:'thread',id});
  assert.equal(thread.replies[0]?.reactions?.[0]?.me, true);
  assert.equal(arrange(thread.replies)[0]?.children[0]?.body, 'nested');
  await read(1, {kind:'share',id,body:'A post'});
  const shared = (await messages.thread(1,{kind:'room'})).messages.at(-1)?.post;
  assert(shared && !shared.gone && shared.id === id);
  await read(1, {kind:'follow',id:3,on:true});
  assert((await read(1, {kind:'feed',only:'following'})).posts.some(p => p.author?.id === 3));
  await read(1, {kind:'block',id:3,block:true});
  assert(!(await read(1, {kind:'feed',only:'people'})).posts.some(p => p.author?.id === 3));
  await read(1, {kind:'delete',id});
  await assert.rejects(read(1, {kind:'thread',id}));
  await assert.rejects(read(99, {kind:'board'}));
  assert.equal((await sampleCommunity(messages.sharePost, [], 'guest').request(null,{kind:'board'})).you,null);
});

test('a post Orien Network turned down never reads as a lost connection', () => {
  const offline = problem('unavailable');
  assert.match(offline, /Couldn’t reach/);
  for (const code of ['moderated', 'checks-down', 'ai-trick', 'blocked', 'declined', 'refused', 'recovery', 'invalid', 'slow-down', 'unconfirmed'])
    assert.notEqual(problem(code), offline, code);
  assert.match(problem('moderated'), /rules/);
  assert.match(problem('checks-down'), /can’t be checked right now/);
});

test('a poll\'s answers come translated in the poll\'s own order, and a poll already readable has none', async () => {
  const client = sampleCommunity(() => 1);
  const { translations, polls } = await client.request(1, { kind: 'translate', lang: 'en', ids: [90, 99, 94] });
  assert.ok(translations[90]);
  assert.equal(polls?.[90]?.length, 2);
  assert.equal(polls?.[99], null);
  assert.ok(polls && !(94 in polls), 'a post with no poll has no answers');
});

test('Rays paid in an app of one’s own are news once, and never on a first look', () => {
  const row = (id: string, got: boolean) => ({ id, app: 'demo', name: 'Demo', item: 'One gem', rays: 25, got, at: 1 });
  const seen = (...apps: NonNullable<Rays['apps']>) => ({ apps }) as Rays;
  const now = seen(row('c', true), row('b', false), row('a', true));
  assert.deepEqual(newSales(undefined, now), []);
  assert.deepEqual(newSales({} as Rays, now), [], 'the Market didn’t say yet');
  assert.deepEqual(newSales(seen(row('a', true)), now).map(r => r.id), ['c'], 'a payment of one’s own isn’t income');
  assert.deepEqual(newSales(now, now), []);
});
