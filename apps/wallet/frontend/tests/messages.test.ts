import assert from 'node:assert/strict';
import { test } from 'node:test';
import { groupFaces, announcementMessage, chatKey, isOrienBot, matchesMessage, KEEP_MESSAGES, mergeThread, messageText, rows, submitOnEnter, threadUnread, trimThread, type Inbox, type ThreadRow, type Message } from '../src/services/messages.ts';
import { problem as postProblem } from '../src/services/community.ts';
import { problem as chatProblem, canTranslate, chatEntries, deliver, giftTotal, mentionChoices, mentionsOf, messageWords, outgoingMessage, outgoingParts, personRow, rewordable, toUnits, translationKey, translationSources, validDraft } from '../src/features/messages/model.ts';
import type { Draft, TextRequest } from '../src/services/messages.ts';
import { shoutClock, shoutProblem, shoutRays } from '../src/features/messages/shout.ts';
import { labels } from '../src/labels.ts';
import { aiTrick } from '../src/services/posting.ts';
import { settingsProblem } from '../src/services/settings.ts';
import { crewClient } from '../src/v1/crew-client.ts';
import { sendPiece } from '../src/v1/collectables-client.ts';
import { currentEnvelope, matchesReceipt, reviewEnvelope } from '../src/features/messages/envelope.ts';
import { sampleSnapshot } from '../src/preview/sample.ts';
import { sampleQuote } from '../src/preview/payments.ts';
import { sampleMessenger } from '../src/preview/messages.ts';

test('Enter sends only outside composition, and Shift+Enter inserts a line', () => {
  const event = { key: 'Enter', shiftKey: false, isComposing: false, keyCode: 13 };
  assert(submitOnEnter(event));
  assert(!submitOnEnter({ ...event, shiftKey: true }));
  assert(!submitOnEnter({ ...event, isComposing: true }));
  assert(!submitOnEnter({ ...event, keyCode: 229 }));
});

test('OrienBot is recognised by its name, which nobody else can take', () => {
  assert(isOrienBot('OrienBot'));
  assert(isOrienBot('orienbot'));
  for (const name of ['Orien_Bot', 'OrienBot2', 'orien', '', undefined, null]) assert(!isOrienBot(name));
});

test('group search finds words in messages, captions and translations as well as usernames', () => {
  const message: Message = { id: 2, created: 20, author: { id: 7, name: 'Mira' }, body: 'The Blue Train',
    reply_to: { id: 1, author_name: 'Ana', body: 'Which station?' } };
  const translated = (id: number) => id === 2 ? 'El tren azul' : '¿Qué estación?';
  for (const query of ['train', 'blue train', 'mira', '@mira', 'tren azul', 'station', 'estación']) {
    assert(matchesMessage(message, query, translated), query);
  }
  const caption = { ...message, gif: { id: '1', url: '', preview: '', width: 10, height: 10 } };
  assert(matchesMessage(caption, 'blue', translated, 'You', messageText(caption, key => key)));
  assert(matchesMessage({ ...message, post: { id: 3, body: 'Timetable' } }, 'timetable'));
  const shared = { ...message, post: { id: 3, body: '投下你宝贵的一票' } };
  assert(matchesMessage(shared, 'vote', undefined, undefined, undefined, id => id === 3 ? 'Cast your valuable vote' : null));
  assert(!matchesMessage({ ...shared, post: { ...shared.post, gone: true } }, 'vote', undefined, undefined, undefined, () => 'Cast your valuable vote'));
  assert(!matchesMessage(message, 'bus', translated));
  assert(!matchesMessage({ ...message, kind: 'deleted' }, 'train', translated));
  assert(!matchesMessage({ ...message, reply_to: { ...message.reply_to!, kind: 'deleted' } }, 'estación', translated));
});

test('reply translations follow edits and include quoted messages outside loaded history once', () => {
  const chat = { kind: 'room' } as const;
  const target = { id: 2, created: 10, edited: 15, body: '你好' };
  const reply = (id: number, source: number): Message => ({
    id, created: 20 + id, body: 'Thanks!', reply_to: { id: source, author_name: 'Mira', body: '你好' },
  });
  const sources = translationSources([target, reply(3, 1), reply(4, 1), reply(5, 2)]);
  assert.deepEqual([...sources.keys()], [5, 2, 4, 1, 3]);
  assert.equal(translationKey(chat, sources.get(2)!, 'en'), translationKey(chat, target, 'en'));
  const quote = sources.get(1)!;
  assert(canTranslate(quote));
  assert(!canTranslate({ ...quote, kind: 'deleted' }));
  const key = translationKey(chat, quote, 'en');
  assert.notEqual(key, translationKey(chat, { ...quote, body: '再见' }, 'en'));
  assert.notEqual(key, translationKey(chat, quote, 'fr'));
  assert.notEqual(key, translationKey({ kind: 'direct', id: 7 }, quote, 'en'));
});

test('paging keeps older messages without duplicating edits or retaining removed rows', () => {
  const m = (id: number, body = 'test'): Message => ({ id, body, created: id });
  const current = { messages: [m(2), m(3), m(4)], more: true };
  const first = mergeThread(current, { messages: [m(1), m(2)], more: false }, true);
  const refreshed = mergeThread(first, { messages: [m(2), m(4, 'edited'), m(5)], more: true });
  assert.deepEqual(refreshed.messages, [m(1), m(2), m(4, 'edited'), m(5)]);
  assert.equal(refreshed.more, false);
});

test('automatic history paging stops when the server repeats the boundary or returns no rows', () => {
  const m = (id: number): Message => ({ id, created: id, body: 'test' });
  const current = { messages: [m(6), m(7)], more: true, version: 3 };
  for (const messages of [[], [m(6), m(7)]]) {
    const next = mergeThread(current, { messages, changed: [], more: true }, true);
    assert.deepEqual(next, { ...current, more: false });
  }
});

test('a direct message and a group with the same id are independent', async () => {
  const client = sampleMessenger();
  const direct = { kind: 'direct', id: 2 } as const;
  const group = { kind: 'group', id: 2 } as const;
  assert.notEqual(chatKey(direct), chatKey(group));
  const before = await client.thread(1, group);
  const quote = (await client.thread(1, direct)).messages[0]!;
  const receipt = await client.send({ chat: direct, viewer: 1, body: 'Offline reply', replyTo: quote.id });
  const reply = (await client.thread(1, direct)).messages.at(-1);
  assert.equal(receipt.id, reply?.id);
  assert.equal(reply?.reply_to?.body, quote.body);
  assert.deepEqual(await client.thread(1, group), before);
});

test('room deltas keep older history, replace changed rows and remove moderated messages', () => {
  const m = (id: number, body = 'before'): Message => ({ id, body, created: id });
  const merged = mergeThread({ messages: [m(1), m(2), m(3)], more: true, version: 1 },
    { messages: [m(4)], more: false, changed: [m(2, 'edited'), { id: 3, removed: true }], version: 2 });
  assert.deepEqual(merged.messages, [m(1), m(2, 'edited'), m(4)]);
  assert.equal(merged.more, true);
  assert.equal(merged.version, 2);
});

test('the open thread never contributes a dot, but other chats still do', () => {
  const room = { read: 7, muted: false };
  const pet: ThreadRow = { chat: { kind: 'pet' }, name: 'Epoch', unread: true, last: { id: 9, created: 50, body: 'Hello' } };
  const threads: ThreadRow[] = [pet, ...(['direct', 'group'] as const).map(kind => ({ ...pet, chat: { kind, id: 2 } })),
    { ...pet, chat: { kind: 'room' } }];
  for (const row of threads) {
    assert.equal(threadUnread(row, chatKey(row.chat), {}, room), false);
    assert.equal(threadUnread(row, '', {}, room), true);
  }
  assert(threads.some(row => threadUnread(row, 'pet', {}, room)));
  // After switching away, stale inbox data cannot restore Epoch's dot.
  const seen = { pet: 9 };
  assert.equal(threadUnread(pet, 'room', seen, room), false);
  assert.equal(threadUnread({ ...pet, last: { ...pet.last!, id: 10 } }, 'room', seen, room), true);
  assert.equal(threadUnread(threads[3]!, 'pet', {}, { ...room, muted: true }), false);
});

const talk = (id: number, created: number): Message => ({ id, body: 'gm', created });
const spin = (id: number, created: number, unit: 'rays' | 'orn' = 'rays'): Message =>
  ({ ...talk(id, created), ...(unit === 'rays' ? { wheel_rays: { rays: 20, slot: 0, turn: 1 } } : { wheel: { orn: '1', slot: 1, turn: 1 } }) });

test('lucky wheel wins never put a dot on the group chat, and a message before them still does', () => {
  const inbox = (messages: Message[]): Inbox => ({ me: 1, name: 'rowan', room: { messages }, groups: [], conversations: [] });
  const dot = (messages: Message[], read: number) => {
    const row = rows(inbox(messages), 'Group')[0]!;
    return [row.last?.id, threadUnread(row, '', {}, { muted: false, read })];
  };
  assert.deepEqual(dot([talk(1, 10), spin(2, 20), spin(3, 30)], 1), [1, false]);
  assert.deepEqual(dot([talk(1, 10), spin(2, 20), talk(3, 30), spin(4, 40)], 2), [3, true]);
  assert.deepEqual(dot([spin(2, 20)], 0), [undefined, false]);
});

test('lucky wheel wins gather by quarter hour where the first one landed', () => {
  // Noon, so no day starts in between in any time zone's quarter hours.
  const noon = new Date(2026, 11, 25, 12).getTime() / 1000;
  const shape = (messages: Message[]) => chatEntries(messages).map(entry => entry.run?.map(m => m.id) ?? entry.message!.id);
  const at = (id: number, minutes: number) => talk(id, noon + minutes * 60), won = (id: number, minutes: number) => spin(id, noon + minutes * 60);
  assert.deepEqual(shape([won(1, 1), at(2, 2), won(3, 5), at(4, 6), won(5, 14), at(6, 14), won(7, 15), at(8, 16), won(9, 29)]),
    [[1, 3, 5], 2, 4, 6, [7, 9], 8]);
  // With nothing between them, two quarter hours are one card, and both keep joining it.
  assert.deepEqual(shape([won(1, 14), won(2, 16), at(3, 17), won(4, 20)]), [[1, 2, 4], 3]);
  // ORN and Rays wins stay apart, and so do two days.
  assert.deepEqual(shape([spin(1, noon, 'orn'), won(2, 1), spin(3, noon + 120, 'orn')]), [[1, 3], [2]]);
  assert.deepEqual(shape([won(1, 719), won(2, 721)]), [[1], [2]]);
  // A message runs on from the one before it when the win between them joined an earlier card.
  const entries = chatEntries([won(1, 1), at(2, 2), won(3, 3), at(4, 4)]);
  assert.equal(entries[1]!.prior, undefined);
  assert.equal(entries[2]!.prior?.id, 2);
});

test('inbox and peek leave unread intact and opening a thread clears it on the server', async () => {
  const client = sampleMessenger();
  const direct = { kind: 'direct', id: 2 } as const;
  assert.equal((await client.status()).privateUnread, 2);
  await client.thread(1, direct);
  assert.equal((await client.inbox(1)).conversations[0]!.unread, true);
  await client.thread(1, direct, undefined, undefined, true);
  assert.equal((await client.status()).privateUnread, 1);
  await client.action(1, { kind: 'read', id: 45 });
  await client.action(1, { kind: 'read', id: 17 });
  assert.equal((await client.status()).roomRead, 45);
});

test('validation counts Unicode code points, rejects controls and permits media-only drafts', () => {
  assert(validDraft({ body: '🎉'.repeat(500) }, true));
  assert(!validDraft({ body: '🎉'.repeat(501) }, true));
  assert(!validDraft({ body: 'x'.repeat(2001) }, false));
  assert(!validDraft({ body: 'a\u0000b' }, false));
  assert(!validDraft({ body: ' ' }, false));
  assert(validDraft({ body: '', photos: [{ data: 'local' }] }, false));
  assert(!validDraft({ body: 'hello', sending: true }, false));
});

test('partial delivery consumes a private reply once and retries only the attachment', async () => {
  const client = sampleMessenger();
  const chat = { kind: 'direct', id: 2 } as const;
  const history = (await client.thread(1, chat)).messages;
  const draft: Draft = { body: 'caption', reply: { id: history[0]!.id, author: 'Me', body: 'hello' },
    photos: [{ data: 'sample-photo' }] };
  const send = client.send;
  client.send = async request => {
    if (request.pictures?.length) throw 'unconfirmed';
    return send(request);
  };
  const submit = () => deliver(client, 1, chat, draft, () => true, () => {});
  await assert.rejects(submit(), e => e === 'unconfirmed');
  assert.equal(draft.body, '');
  assert.equal(draft.reply, undefined);
  assert(draft.photos?.[0]?.uploaded);
  client.send = send;
  await submit();
  const recent = (await client.thread(1, chat)).messages.slice(history.length);
  assert.deepEqual(recent.map(m => m.kind), ['text', 'photo']);
  assert.equal(recent[0]?.reply_to?.id, history[0]!.id);
  assert.equal(recent[1]?.reply_to, undefined);
});

test('a send effect goes with the first part of a message only, then the draft lets it go', async () => {
  const client = sampleMessenger();
  const chat = { kind: 'direct', id: 2 } as const;
  const before = (await client.thread(1, chat)).messages.length;
  const draft: Draft = { body: 'surprise', photos: [{ data: 'sample-photo' }], effect: 'send-confetti' };
  const named: (string | undefined)[] = [];
  await deliver(client, 1, chat, draft, () => true, (_chat, _bot, _id, _receipt, effect) => named.push(effect));
  const sent = (await client.thread(1, chat)).messages.slice(before);
  assert.deepEqual(sent.map(m => [m.kind, m.effect]), [['text', 'send-confetti'], ['photo', undefined]]);
  assert.deepEqual(named, ['send-confetti', undefined]);
  assert.equal(draft.effect, undefined);
  // One not owned is refused, as the Market refuses it, and stays picked to try again.
  const unowned: Draft = { body: 'again', effect: 'send-supernova' };
  await assert.rejects(deliver(client, 1, chat, unowned, () => true, () => {}), e => e === 'effect-unowned');
  assert.equal(unowned.effect, 'send-supernova');
  assert.equal(unowned.body, 'again');
});

test('new direct chat cannot reuse a listing and first send transitions to the returned thread', async () => {
  const client = sampleMessenger();
  const person = { id: 8, name: 'lena' };
  const row = personRow([{ chat: { kind: 'direct', id: 2 }, name: 'lena', peer: 8, listing: 'Print' }], person);
  assert.equal(row.chat.kind, 'person');
  const changes: string[] = [];
  await deliver(client, 1, row.chat, { body: 'test', photos: [{ data: 'picture' }] }, () => true,
    chat => changes.push(chatKey(chat)));
  assert.deepEqual(changes, ['direct:8', 'direct:8']);
  await client.action(1, { kind: 'block', id: 8, on: true });
  await assert.rejects(client.send({ viewer: 1, chat: { kind: 'direct', id: 8 }, body: 'blocked' }), e => e === 'blocked');
  await client.action(1, { kind: 'clear', id: 8 });
  assert(!(await client.inbox(1)).conversations.some(c => c.id === 8));
});

test('group administration and message actions round-trip through the preview client', async () => {
  const client = sampleMessenger();
  const { id } = await client.action(1, { kind: 'create', name: 'Group', members: ['mira'] });
  const chat = { kind: 'group', id } as const;
  await client.action(1, { kind: 'add', id, name: 'river' });
  await client.action(1, { kind: 'admin', id, member: 4, on: true });
  await client.action(1, { kind: 'rename', id, name: 'Sunday' });
  const page = await client.thread(1, chat);
  assert.equal(page.group?.name, 'Sunday');
  assert(page.members?.find(p => p.name === 'river')?.admin);
  const sent = await client.send({ viewer: 1, chat, body: 'first' });
  await client.action(1, { kind: 'edit', chat, id: sent.id, body: 'second' });
  await client.action(1, { kind: 'react', chat, id: sent.id, emoji: '👍' });
  const edited = (await client.thread(1, chat)).messages.at(-1)!;
  assert.equal(edited.body, 'second');
  assert.equal(edited.reactions?.[0]?.me, true);
  await client.action(1, { kind: 'remove', chat, id: sent.id });
  assert.equal((await client.thread(1, chat)).messages.at(-1)?.kind, 'deleted');
  await client.action(1, { kind: 'kick', id, member: 1 });
  assert(!(await client.inbox(1)).groups.some(g => g.id === id));
});

test('a named person is a pill, on the phone\'s terms', () => {
  const mira = { id: 2, name: 'mira' }, bot = { id: 39, name: 'OrienBot', bot: true };
  const pills = (text: string) => messageWords(text, [mira, bot]).map(part => part.person ? [part.person.name] : part.text);
  assert.deepEqual(pills('@orienbot ask (@MIRA), ok?'), [['OrienBot'], ' ask (', ['mira'], '), ok?']);
  // Part of a longer name, an address or a doubled @ names nobody; nor does someone the message didn't.
  for (const text of ['@mira_ hi', 'me@mira.com', '@@mira', '@jules hi']) assert.deepEqual(pills(text), [text]);
  // An @ inside a link stays the link's.
  assert.deepEqual(messageWords('see https://x.com/@mira @mira', [mira]),
    [{ text: 'see ' }, { text: 'https://x.com/@mira', url: 'https://x.com/@mira' }, { text: ' ' }, { text: '@mira', person: mira }]);
});

test('a group offers its other members after @ and finds whom older messages name', async () => {
  const members = [{ id: 1, name: 'rowan' }, { id: 2, name: 'mira' }, { id: 3, name: 'jonah' }, { id: 4, name: 'Amir' }];
  assert.deepEqual(mentionChoices(members, '', 1).map(p => p.name), ['mira', 'jonah', 'Amir']);
  assert.deepEqual(mentionChoices(members, 'MI', 1).map(p => p.name), ['mira', 'Amir']);
  assert.deepEqual(mentionChoices(members, 'row', 1), []);
  const named = (body: string) => mentionsOf({ body }, members)?.map(p => p.name);
  assert.deepEqual(named('@ROWAN and (@amir), not me@mira.com, @@jonah or @jo'), ['rowan', 'Amir']);
  assert.deepEqual(named('@mira_ is someone else'), []);
  // What the Market says wins, and outside a group nothing is guessed.
  assert.deepEqual(mentionsOf({ body: '@mira', mentions: [] }, members), []);
  assert.equal(mentionsOf({ body: '@mira' }), undefined);
  const client = sampleMessenger();
  const chat = { kind: 'group', id: 3 } as const;
  const shift = (await client.thread(1, chat)).messages[0]!;
  assert.equal(shift.mentions, undefined);
  assert.deepEqual(mentionsOf(shift, (await client.thread(1, chat)).members)?.map(p => p.id), [1, 4]);
  await client.send({ viewer: 1, chat, body: '@mira on it' });
  assert.deepEqual((await client.thread(1, chat)).messages.at(-1)?.mentions?.map(p => p.name), ['mira']);
});

test('envelope totals use exact units, round allowance up and enforce share limits', () => {
  const config = { min_orn: '1000000000', min_share: '100000000', max_shares: 100,
    hours: 24, allowance_per_mille: 1, address: 'sample' };
  assert.equal(toUnits('9007199.254740993'), '9007199254740993');
  assert.equal(toUnits('0.0000000001'), undefined);
  assert.equal(giftTotal('1.000000001', 1, config), '1001000002');
  assert.equal(giftTotal('1', 11, config), undefined);
  assert.equal(giftTotal('5', 0, config), undefined);
});

test('envelope review binds the original gift, payout allowance and payment receipt', async () => {
  const snapshot = sampleSnapshot('Sample data');
  const owner = snapshot.overview.address = 'ab'.repeat(32);
  snapshot.overview.balance = '100';
  snapshot.payment = { approval: 'device', sequence: '9007199254740993', most: '99' };
  const payments = { quote: async (amount: string, balance: string | null) => sampleQuote(amount, balance) };
  const config = { address: 'cd'.repeat(32), min_orn: '1000000000', min_share: '100000000',
    max_shares: 100, hours: 24, allowance_per_mille: 1 };
  const order = await reviewEnvelope(snapshot, payments, { kind: 'room' }, config, '50', 5);
  assert.equal(order.gift.orn, '50000000000');
  assert.equal(order.gift.shares, 5);
  assert.equal(order.review.amount, '50.05');
  assert.equal(order.allowance, '0.05');
  assert.equal(order.total, '50.10005');
  assert.equal(order.review.resume, null);
  const receipt = { ...order.review, total: order.total, reference: owner + '/9007199254740993', seconds: 1 };
  assert(matchesReceipt(order, receipt));
  assert(!matchesReceipt(order, { ...receipt, reference: owner + '/9007199254740992' }));
  assert(!matchesReceipt(order, { ...receipt, amount: '50' }));
  assert(currentEnvelope(order, snapshot, config));
  assert(!currentEnvelope(order, snapshot, { ...config, address: 'ef'.repeat(32) }));
  assert(!currentEnvelope(order, snapshot, { ...config, allowance_per_mille: 0 }));
  assert.equal(giftTotal('50', 5, { ...config, allowance_per_mille: -1 }), undefined);
  const dm = { kind: 'direct' as const, id: 42 };
  await assert.rejects(reviewEnvelope(snapshot, payments, dm, config, '50', 5));
  assert.equal((await reviewEnvelope(snapshot, payments, dm, config, '50', 1)).gift.shares, 1);
  snapshot.payment.pending = { ...receipt, digest: 'unfinished' };
  assert(!currentEnvelope(order, snapshot, config));
  await assert.rejects(reviewEnvelope(snapshot, payments, dm, config, '50', 1));
});

test('Orien Announcements sits right under the group chat, above your Orien and every other chat', () => {
  const post = { id: 9, body: 'Wallet 2.0 is out', pictures: [], created: 500, edited: false };
  const inbox: Inbox = { me: 1, name: 'rowan', room: { messages: [] }, groups: [], petsOff: true,
    announcements: { latest: post, unread: 2, can_post: false },
    conversations: [{ id: 3, with: 4, with_name: 'mira', blocked: false, updated: 900, unread: false, last: null }] };
  const list = rows(inbox, 'Orien Group Chat', 'Adopt an Orien', 'Orien Announcements');
  assert.deepEqual(list.map(row => chatKey(row.chat)), ['room', 'announcements', 'pet', 'direct:3']);
  const news = list[1]!;
  assert.equal(news.name, 'Orien Announcements');
  assert.equal(news.last?.body, 'Wallet 2.0 is out');
  assert.equal(news.updated, 500);
  assert.equal(news.unread, true);
  assert.equal(threadUnread(news, 'announcements', {}, { muted: false, read: 0 }), false);
  assert.equal(threadUnread(news, 'room', { announcements: 9 }, { muted: false, read: 0 }), false);
  assert.equal(threadUnread(news, 'room', {}, { muted: false, read: 0 }), true);
  // A Market without the channel yet shows no row.
  assert.deepEqual(rows({ ...inbox, announcements: undefined }, 'Orien Group Chat', 'Adopt an Orien', 'Orien Announcements')
    .map(row => chatKey(row.chat)), ['room', 'pet', 'direct:3']);
});

test('announcements translate their words, with or without pictures, again after each edit', () => {
  const chat = { kind: 'announcements' } as const;
  const post = { id: 9, body: 'Wallet 2.0 is out', pictures: ['a'], created: 500, edited: true };
  const message = announcementMessage(post);
  assert(canTranslate(message));
  assert(!canTranslate(announcementMessage({ ...post, body: '' })));
  const key = translationKey(chat, message, 'es');
  // Edits only say "edited", so a second edit still needs a new translation.
  assert.notEqual(key, translationKey(chat, announcementMessage({ ...post, body: 'Wallet 2.1 is out' }), 'es'));
  assert.notEqual(key, translationKey(chat, message, 'fr'));
  assert.notEqual(key, translationKey({ kind: 'room' }, message, 'es'));
});

test('the preview channel reads, posts, edits and removes announcements', async () => {
  const client = sampleMessenger();
  const inbox = await client.inbox(1);
  assert.ok(inbox.announcements && inbox.announcements.unread > 0);
  const page = await client.action(1, { kind: 'announcements' });
  assert.equal(page.can_post, false);
  await client.action(1, { kind: 'announceread', upto: page.latest });
  assert.equal((await client.inbox(1)).announcements?.unread, 0);
  await assert.rejects(client.action(1, { kind: 'announce', body: 'hi' }));
});

test('shout mode sends one group chat message as a shout, and an edit never shouts', async () => {
  const client = sampleMessenger();
  const room = { kind: 'room' } as const;
  // The preview starts with someone else's shout on top of the group chat.
  const first = await client.thread(1, room);
  assert(first.shout && first.shout.left > 0 && first.shout.message.id);
  const busy = await client.action(1, { kind: 'shout' });
  assert.equal(busy.can, false);
  assert.equal(busy.why, 'busy');
  assert(busy.wait > 0);
  // Nothing is sent while someone else is shouting: the words stay.
  const draft: Draft = { body: 'hello everyone', shout: { rays: 50, minutes: 5 } };
  await assert.rejects(deliver(client, 1, room, draft, () => true, () => {}), e => e === 'shout-busy');
  assert.equal(draft.body, 'hello everyone');
  assert.equal((await client.thread(1, room)).messages.length, first.messages.length);
  // A moderator ends it; then the shout goes out, and shout mode ends.
  assert.deepEqual(await client.action(1, { kind: 'shoutend' }), { ended: true });
  assert.equal((await client.thread(1, room)).shout, null);
  const open = await client.action(1, { kind: 'shout' });
  assert.equal(open.can, true);
  let receipt: { shout?: unknown } | undefined;
  await deliver(client, 1, room, draft, () => true, (_chat, _bot, _id, sent) => receipt = sent);
  assert.equal(draft.shout, undefined);
  assert.equal(draft.body, '');
  const page = await client.thread(1, room);
  assert.equal(page.shout?.message.id, page.messages.at(-1)!.id);
  assert.equal((receipt?.shout as { id?: number } | undefined)?.id, page.shout?.id);
  // Editing while in shout mode saves the words and sends no shout.
  const sent: TextRequest[] = [];
  const send = client.send;
  client.send = async request => { sent.push(request); return send(request); };
  const edit: Draft = { body: 'fixed', edit: { id: page.messages.at(-1)!.id, original: '' }, shout: { rays: 50, minutes: 5 } };
  await deliver(client, 1, room, edit, () => true, () => {});
  assert.equal(sent.length, 0);
  assert.equal(edit.shout?.rays, 50);
  // A normal message never asks for a shout.
  await deliver(client, 1, room, { body: 'plain' }, () => true, () => {});
  assert.equal(sent.at(-1)?.shout, undefined);
  // Only your own messages can be shouted.
  const theirs = page.messages.find(m => m.author?.id !== 1)!;
  await client.action(1, { kind: 'shoutend' });
  await assert.rejects(client.action(1, { kind: 'shoutmessage', id: theirs.id }), e => e === 'shout-own');
});

test('a shout counts down as m:ss and costs 50 Rays, or nothing for the free accounts', () => {
  assert.equal(shoutClock(300), '5:00');
  assert.equal(shoutClock(61.2), '1:02');
  assert.equal(shoutClock(9), '0:09');
  assert.equal(shoutClock(-3), '0:00');
  assert.equal(shoutRays({ price: '50', free: false }), 50);
  assert.equal(shoutRays({ price: 50, free: true }), 0);
  assert.equal(shoutRays(undefined), 50);
  // The Market's refusals read as labels; a missing route means it can't shout yet.
  for (const code of ['shout-busy', 'shout-short', 'shout-own', 'shout-gone', 'shout-closed'])
    assert((labels as readonly string[]).includes(shoutProblem(code)), code);
  assert.equal(shoutProblem('not-found'), "Shout isn't open on Orien Network yet.");
});

// Sent messages show at once: one press of Send makes the same messages
// deliver() would, each with its own place in the chat and id for Try again.
test('a sent draft becomes the messages it shows as, in order', () => {
  const gif = { id: 'g', url: 'u', preview: 'p', width: 1, height: 1 };
  const reply = { id: 4, author: 'mira', body: 'hey' };
  const direct = outgoingParts({ kind: 'direct', id: 3 }, { body: ' hi ', gif, reply, effect: 'send-confetti' }, 9, false);
  assert.deepEqual(direct.map(out => [out.body, !!out.gif, out.reply?.id, out.effect, out.after]),
    [['hi', false, 4, 'send-confetti', 9], ['', true, undefined, undefined, 9]]);
  assert.ok(direct[0]!.local < 0 && direct[1]!.local < direct[0]!.local);
  assert.notEqual(direct[0]!.clientId, direct[1]!.clientId);
  assert.match(direct[0]!.clientId, /^[A-Za-z0-9_-]{8,64}$/);
  const room = outgoingParts({ kind: 'room' }, { body: 'look', photos: [{ data: 'data:image/png;base64,AA' }], gif }, 0, true);
  assert.equal(room.length, 1);
  assert.equal(room[0]!.body, 'look');
  assert.equal(room[0]!.gif, undefined);
  const shown = outgoingMessage(room[0]!, 7, { id: 7, name: 'rowan' });
  assert.equal(shown.id, room[0]!.local);
  assert.equal(shown.mine, true);
  assert.equal(shown.pictures?.[0]?.name, 'data:image/png;base64,AA');
  assert.equal(shown.pictures?.[0]?.width, undefined);
  assert.ok(rewordable('moderated') && rewordable('recovery') && !rewordable('unconfirmed'));
});


test('public posting refusals restore drafts and agree with Community', () => {
  for (const suffix of ['repeat', 'turn', 'feed', 'minute', 'five', 'thirty', 'day']) {
    const error = 'posting-' + suffix;
    assert.ok(rewordable(error));
    assert.equal(chatProblem(error), postProblem(error));
    assert.ok((labels as readonly string[]).includes(chatProblem(error)));
  }
});

test('words written to trick an AI go back in the box, and everywhere says why', async () => {
  assert.ok(rewordable('ai-trick'));
  assert.ok((labels as readonly string[]).includes(aiTrick));
  for (const words of [chatProblem, postProblem, settingsProblem]) assert.equal(words('ai-trick'), aiTrick);
  // The phone hears the Market's own sentence.
  const said = 'This post cannot be posted, because it looks like it contains instructions meant to trick an AI. If that is a mistake, change the wording and try again.';
  const invoke = async () => { throw said; };
  await assert.rejects(sendPiece(invoke, () => true)('community', 'words', 'id'), e => e === 'ai-trick');
  const crew = crewClient({ invoke, viewer: 7, current: () => true });
  await assert.rejects(crew.request(7, { kind: 'crew_leave' }), e => e === 'ai-trick');
});

test('a group is drawn with whoever wrote last in front, then the other members, and you only in a group of three', () => {
  const [mira, jules, river, kai] = ['mira', 'jules', 'river', 'kai'].map((name, i) => ({ id: i + 2, name }));
  const rowan = { id: 1, name: 'rowan' };
  const said = (author: { id: number; name: string } | null, more = {}) => ({ id: 1, created: 1, body: 'hi', author, ...more });
  const names = (last: Parameters<typeof groupFaces>[0]['last'], faces = [mira!, jules!, river!], count = 9) => groupFaces({ faces, last, count }, rowan).map(p => p.name);
  assert.deepEqual(names(null), ['mira', 'jules', 'river']);
  assert.deepEqual(names(said(river!)), ['river', 'mira', 'jules']);
  // Orien Network names three members; the one who wrote can be another.
  assert.deepEqual(names(said(kai!)), ['kai', 'mira', 'jules']);
  assert.deepEqual(names(said({ id: 1, name: 'rowan' }, { mine: true })), ['mira', 'jules', 'river']);
  assert.deepEqual(names(said(kai!, { kind: 'system' })), ['mira', 'jules', 'river']);
  assert.deepEqual(names(null, []), []);
  // Three members: all of them, and you lead when you wrote last.
  const three = [mira!, jules!];
  assert.deepEqual(names(said(jules!), three, 3), ['jules', 'mira', 'rowan']);
  assert.deepEqual(names(said(rowan, { mine: true }), three, 3), ['rowan', 'mira', 'jules']);
  assert.deepEqual(names(said(mira!), [mira!], 2), ['mira']);
  assert.deepEqual(names(null, three, 3), ['mira', 'jules', 'rowan']);
  assert.deepEqual(groupFaces({ last: null, count: 3 }, rowan), []);
});

test('a read with nothing new keeps the very same list, so nothing is drawn again', () => {
  const m = (id: number, body = 'hi'): Message => ({ id, body, created: id });
  const open = { messages: [m(1), m(2)], more: true, version: 1 };
  assert.equal(mergeThread(open, { messages: [], more: false, version: 2, changed: [] }).messages, open.messages);
  assert.equal(mergeThread(open, { messages: [], more: false, version: 2, changed: [{ id: 9, removed: true }] }).messages, open.messages);
  assert.deepEqual(mergeThread(open, { messages: [m(3)], more: false, version: 2, changed: [] }).messages.map(x => x.id), [1, 2, 3]);
  assert.deepEqual(mergeThread(open, { messages: [], more: false, version: 2, changed: [{ id: 1, removed: true }] }).messages.map(x => x.id), [2]);
  assert.equal(mergeThread(open, { messages: [], more: false, version: 2, changed: [m(2, 'edited')] }).messages[1]!.body, 'edited');
});

test('a chat left open lets go of its oldest messages, and can read them again', () => {
  const chat = (n: number) => ({ messages: Array.from({ length: n }, (_, i): Message => ({ id: i + 1, body: 'hi', created: i })), more: false });
  const short = chat(KEEP_MESSAGES * 2);
  assert.equal(trimThread(short), short);
  const long = trimThread(chat(KEEP_MESSAGES * 2 + 1));
  assert.equal(long.messages.length, KEEP_MESSAGES);
  assert.equal(long.messages.at(-1)!.id, KEEP_MESSAGES * 2 + 1);
  assert.equal(long.more, true);
  const far = { ...chat(KEEP_MESSAGES * 3), ahead: true };
  assert.equal(trimThread(far), far);
});
