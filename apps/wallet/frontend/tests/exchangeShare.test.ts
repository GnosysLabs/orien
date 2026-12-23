import test from 'node:test';
import assert from 'node:assert/strict';
import { captionOf, sendPicture, type Destination } from '../src/features/collectables/share.ts';
import type { CommunityClient } from '../src/services/community.ts';
import type { Messenger } from '../src/services/messages.ts';
import { ended, findOffer, offerLine, offerLink, outcomesPath, parseBoard, parseOutcomes, rowCard, sharedOffer, watchBoard, type Outcome } from '../src/features/exchange/share.ts';
import type { Offer } from '../src/services/exchange.ts';
import { bookRows } from '../src/services/market.ts';

const url = offerLink({ side: 'sell', offer: 216 });
const line = offerLine('sell', 1234.5, 0.148264434);

test('a shared offer is its link, with the words for older apps taken out', () => {
  assert.equal(line, 'Selling 1,234.5 ORN for 0.148264434 SOL on the Orien Exchange');
  assert.deepEqual(sharedOffer(['Cheap today', line, url].join('\n')),
    { side: 'sell', offer: 216, url, line: true, caption: 'Cheap today' });
  assert.deepEqual(sharedOffer(line + '\n' + url), { side: 'sell', offer: 216, url, line: true, caption: '' });
  assert.deepEqual(sharedOffer(url), { side: 'sell', offer: 216, url, line: false, caption: '' });
  const buy = offerLink({ side: 'buy', offer: 21 });
  assert.deepEqual(sharedOffer('Sell me yours\n' + offerLine('buy', 10_000, 1) + '\n' + buy),
    { side: 'buy', offer: 21, url: buy, line: true, caption: 'Sell me yours' });
  // Words the person typed themselves stay.
  assert.equal(sharedOffer('Selling my rig\n' + url)?.caption, 'Selling my rig');
  assert.equal(sharedOffer('Look: ' + line + '\n' + url)?.caption, 'Look: ' + line);
});

test('only an exact offer link on the last line counts', () => {
  for (const body of [undefined, null, '', line,
    url + '\nthanks', 'See ' + url, url + ' ', url + '&x=1', url + '#top', url + '/',
    url.replace('https:', 'http:'), url.replace('orien.network', 'orien.network.evil.io'), url.replace('orien.network', 'evil.io'),
    url.replace('orien.network', 'www.orien.network'), url.replace('/community/', '/exchange/'), url.replace('?offer', '?a=1&offer'),
    'https://orien.network/community/?offer=sell-0', 'https://orien.network/community/?offer=sell-012', 'https://orien.network/community/?offer=sell--1',
    'https://orien.network/community/?offer=sell-1234567890123', 'https://orien.network/community/?offer=swap-3', 'https://orien.network/community/?offer=216',
  ]) assert.equal(sharedOffer(body), undefined, String(body));
});

test('a caption is shown without the link or the line, translated or not', () => {
  const body = ['Two lines\nof caption', line, url].join('\n');
  const shared = sharedOffer(body);
  assert.equal(captionOf(shared, body), 'Two lines\nof caption');
  assert.equal(captionOf(shared, ['Zwei Zeilen\nText', 'Verkaufe 1.234,5 ORN für 0,148264434 SOL an der Orien Exchange', url].join('\n')), 'Zwei Zeilen\nText');
  assert.equal(captionOf(sharedOffer('Hi\n' + url), 'Hallo\n' + url), 'Hallo');
  assert.equal(captionOf(sharedOffer(line + '\n' + url), line + '\n' + url), '');
});

const sell = { id: 216, coin: 'sol', side: 'sell', state: 'open', seller: 1, seller_name: 'Cyph3r', seller_online: true, orn: 300e9, lamports: 30e6 };
const buy = { id: 216, coin: 'sol', side: 'buy', state: 'open', book: true, seller: 201, seller_name: 'Victor', seller_online: true,
  orn: 850e9, orn_total: 1000e9, lamports: 85e6, lamports_total: 100e6 };

test('the Market’s list is read for what can be taken now', () => {
  const board = parseBoard({ offers: [sell, buy, { ...sell, id: 2, state: 'held' }, { ...buy, id: 3, book: undefined }, { ...sell, id: 4, coin: 'btc' },
    { ...sell, id: 5, orn: 0 }, { ...sell, id: '6' }, { ...sell, id: 7, seller_online: false, seller_name: null }, null], solana: { usd: 150 } })!;
  assert.deepEqual(board.offers.map(o => o.side + o.offer), ['sell216', 'buy216', 'sell7']);
  assert.deepEqual(board.solana, { usd: 150 });
  // The same number on each side is two different offers.
  const [one, other] = [findOffer(board, { side: 'sell', offer: 216 })!, findOffer(board, { side: 'buy', offer: 216 })!];
  assert.deepEqual([one.name, one.maker, one.orn, one.sol, one.online, one.filled, one.total], ['Cyph3r', 1, 300, 0.03, true, 0, 300]);
  assert.ok(Math.abs(one.price - 0.0001) < 1e-12);
  assert.deepEqual([other.name, other.orn, other.filled, other.total], ['Victor', 850, 150, 1000]);
  assert.equal(findOffer(board, { side: 'sell', offer: 7 })!.online, false);
  assert.equal(findOffer(board, { side: 'sell', offer: 2 }), undefined);
});

test('an answer that isn’t the list is no answer, and an empty list is one', () => {
  for (const page of [undefined, null, 'busy', 3, {}, { offers: 'none' }, { error: 'closed' }]) assert.equal(parseBoard(page), undefined);
  assert.deepEqual(parseBoard({ offers: [] })?.offers, []);
});

test('any line of the order book can be shared as its card', () => {
  const ask = { id: 7, price: 0.0001, orn: 300, sol: 0.03, name: 'Mira', depth: 3, offline: true };
  assert.deepEqual(rowCard(ask, 'sell'), { side: 'sell', offer: 7, orn: 300, sol: 0.03, price: 0.0001, maker: 0, name: 'Mira', online: false, filled: 0, total: 300 });
  const book = bookRows([{ id: 7, name: 'Victor', orn: '850', ornTotal: '1000', sol: '0.085', mine: false } as unknown as Offer], []);
  const bid = rowCard(book.bids[0]!, 'buy');
  assert.deepEqual([bid.side, bid.offer, bid.name, bid.orn, bid.filled, bid.total, bid.online], ['buy', 7, 'Victor', 850, 150, 1000, true]);
});

test('a card follows its order to the number a new price gave it', () => {
  const board = parseBoard({ offers: [{ ...sell, id: 40 }] })!;
  const [became] = parseOutcomes({ orders: [{ side: 'sell', id: 216, state: 'open', orn: 5e9, lamports: 1e9, filled: 0, replaced_by: 40 }] })!;
  assert.equal(became!.now, 40);
  assert.equal(findOffer(board, { side: 'sell', offer: 216 }), undefined);
  assert.equal(findOffer(board, { side: 'sell', offer: 216 }, became)?.offer, 40, 'bought at the price it has now');
  assert.equal(findOffer(board, { side: 'sell', offer: 40 }, null)?.offer, 40);
});

const told = { side: 'buy', id: 21, state: 'filled', orn: 1000e9, lamports: 4e9, filled: 1000e9, filled_lamports: 4e9, usd: 350, at: 1_797_960_000 };

test('what became of an order is read as the Market says it', () => {
  assert.equal(outcomesPath([{ side: 'sell', offer: 216 }, { side: 'buy', offer: 21 }]), 'swaps/history/orders?of=sell-216,buy-21');
  const read = parseOutcomes({ orders: [told, { ...told, id: 22, state: 'expired', filled: 0, filled_lamports: 0, usd: null, at: null },
    { ...told, state: 'sold' }, { ...told, id: '3' }, { ...told, side: 'swap' }, { ...told, orn: 0 }, null] })!;
  assert.deepEqual(read, [
    { side: 'buy', offer: 21, state: 'filled', orn: 1000, sol: 4, filled: 1000, filledSol: 4, usd: 350, at: 1_797_960_000 },
    { side: 'buy', offer: 22, state: 'expired', orn: 1000, sol: 4, filled: 0, filledSol: 0, usd: null, at: null }]);
  for (const page of [undefined, null, 'busy', {}, { swaps: [] }, { orders: 'none' }]) assert.equal(parseOutcomes(page), undefined);
  assert.deepEqual((['open', 'trading', 'filled', 'withdrawn', 'expired', 'refunded', 'joined'] as const).filter(state => ended({ state } as Outcome)),
    ['filled', 'withdrawn', 'expired', 'refunded', 'joined']);
});

test('cards on screen ask together, and never again about an order that ended', async t => {
  t.mock.timers.enable({ apis: ['setTimeout', 'Date'] });
  // Lets every answer in hand arrive.
  const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };
  const paths: string[] = [];
  let old = false;
  const read = async (path: string) => {
    paths.push(path);
    if (!path.includes('/orders')) return { offers: [sell] };
    if (old) throw 'not found';
    return { orders: [told, { ...told, side: 'sell', id: 216, state: 'open', filled: 400e9 }] };
  };
  const seen: Record<string, Outcome | null | undefined> = {};
  const watch = (side: 'sell' | 'buy', offer: number) => watchBoard(read, { side, offer }, (board, outcome) => { seen[side + offer] = outcome; assert.ok(board); });
  const stops = [watch('buy', 21), watch('sell', 216)];
  t.mock.timers.tick(0); await settle();
  assert.deepEqual(paths.sort(), ['swaps/history/orders?of=buy-21,sell-216', 'swaps?coins=sol&sides=sell,buy']);
  assert.deepEqual([seen.buy21?.state, seen.sell216?.state, seen.sell216?.filled], ['filled', 'open', 400]);

  // A card that comes on screen later is told the list at once, and only its own order is asked about.
  paths.length = 0;
  stops.push(watch('sell', 999));
  assert.equal(seen.sell999, undefined);
  t.mock.timers.tick(0); await settle();
  assert.deepEqual(paths, ['swaps/history/orders?of=sell-999']);
  assert.equal(seen.sell999, null, 'the Market has no such order');

  // The filled one isn't asked about again; what was known stays when it can't be read.
  paths.length = 0; old = true;
  t.mock.timers.tick(30_000); await settle();
  assert.deepEqual(paths.sort(), ['swaps/history/orders?of=sell-216,sell-999', 'swaps?coins=sol&sides=sell,buy']);
  assert.deepEqual([seen.buy21?.state, seen.sell216?.filled, seen.sell999], ['filled', 400, null]);
  for (const stop of stops) stop();
});

test('many orders are asked about in paths the app lets through', async t => {
  t.mock.timers.enable({ apis: ['setTimeout', 'Date'] });
  const paths: string[] = [];
  const stops = Array.from({ length: 30 }, (_, i) => watchBoard(async path => { paths.push(path); return { offers: [] }; }, { side: 'sell', offer: 900_000_000_000 + i }, () => {}));
  t.mock.timers.tick(30_000);
  for (let i = 0; i < 30; i++) await Promise.resolve();
  const asked = paths.filter(path => path.includes('/orders'));
  assert.equal(asked.flatMap(path => path.split('=')[1]!.split(',')).length, 30);
  assert.ok(asked.every(path => path.length <= 300));
  for (const stop of stops) stop();
});

test('a chart picture goes with its words where they fit together, and after them in a direct message', async () => {
  const calls: unknown[] = [];
  const community = { request: async (_: number, r: { kind: string }) => { calls.push(r); return r.kind === 'upload' ? { name: 'c.jpg' } : { id: 1 }; } } as unknown as CommunityClient;
  const chat = { action: async (_: number, r: unknown) => { calls.push(r); return { name: 'm.jpg' }; },
    send: async (r: unknown) => { calls.push(r); return { id: 2 }; } } as unknown as Messenger;
  const go = async (to: Destination, body: string) => { calls.length = 0; await sendPicture(community, chat, 7, to, body, 'abcdefgh', 'data:x'); return [...calls]; };
  const up = { kind: 'upload', data: 'data:x' };
  assert.deepEqual(await go('community', 'Up!'), [up, { kind: 'publish', post: { body: 'Up!', pictures: ['c.jpg'] } }]);
  assert.deepEqual(await go('room', 'Up!'), [up, { viewer: 7, chat: { kind: 'room' }, body: 'Up!', pictures: ['m.jpg'], clientId: 'abcdefgh' }]);
  const person = { kind: 'person', id: 3, name: 'mira' };
  const picture = { viewer: 7, chat: person, body: '', pictures: ['m.jpg'], clientId: 'abcdefgh' };
  assert.deepEqual(await go({ id: 3, name: 'mira' }, 'Up!'), [up, { viewer: 7, chat: person, body: 'Up!', clientId: 'abcdefgh-words' }, picture]);
  assert.deepEqual(await go({ id: 3, name: 'mira' }, ''), [up, picture]);
});
