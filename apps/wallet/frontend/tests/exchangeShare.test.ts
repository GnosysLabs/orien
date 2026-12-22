import test from 'node:test';
import assert from 'node:assert/strict';
import { captionOf } from '../src/features/collectables/share.ts';
import { findOffer, offerLine, offerLink, parseBoard, rowCard, sharedOffer } from '../src/features/exchange/share.ts';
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
