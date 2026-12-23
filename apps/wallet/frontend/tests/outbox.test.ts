import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { chatKey, type Chat, type Messenger, type Receipt, type TextRequest } from '../src/services/messages.ts';
import { outgoingParts, problem, type Outgoing } from '../src/features/messages/model.ts';
import { flush, type OutboxView } from '../src/features/messages/outbox.ts';

// The outbox needs no redraws here, only its values.
(globalThis as any).$state = Object.assign((v: unknown) => v, { raw: (v: unknown) => v });
const { Mailbox } = await import('../src/features/messages/mailbox.svelte.ts');
type Mailbox = InstanceType<typeof Mailbox>;

const room: Chat = { kind: 'room' };
const settle = () => new Promise<void>(resolve => setImmediate(resolve));

/** Orien Network, answering each send only when the test says so. */
function network() {
  const sends: { request: TextRequest; take: (receipt: Partial<Receipt>) => Promise<void>; refuse: (error: string) => Promise<void> }[] = [];
  const uploads: ((name: string) => Promise<void>)[] = [];
  const client = {
    send: (request: TextRequest) => new Promise((resolve, reject) => sends.push({ request,
      take: receipt => { resolve(receipt); return settle(); }, refuse: error => { reject(error); return settle(); } })),
    action: () => new Promise(resolve => uploads.push(name => { resolve({ name }); return settle(); })),
  } as unknown as Messenger;
  return { client, sends, uploads, said: () => sends.map(s => s.request.body) };
}
function account(viewer = 7) {
  const mailbox = new Mailbox();
  mailbox.account(viewer);
  return mailbox;
}
/** What Send does with the words in the box. */
function write(mailbox: Mailbox, client: Messenger, body: string, chat = room, photos?: { data: string }[]) {
  const key = chatKey(chat);
  mailbox.drafts[key] ??= { body: '' };
  const parts = outgoingParts(chat, { body, photos }, 0, chat.kind === 'room');
  mailbox.outbox[key] = [...(mailbox.outbox[key] ?? []), ...parts];
  void flush(mailbox, client, key);
  return parts[0]!;
}
/** Messages, open on a chat; what it's told is kept. */
function open(mailbox: Mailbox, key = 'room') {
  const told: string[] = [];
  const view: OutboxView = { open: () => key, photos: () => {}, expired: error => told.push('expired ' + error),
    sent: (from, chat, receipt) => told.push(`${from} > ${chatKey(chat)} ${receipt.id}`) };
  mailbox.view = view;
  return { told, leave: () => mailbox.view = undefined };
}

test('a message whose answer comes after Messages was left is sent exactly once', async () => {
  const mailbox = account(), net = network();
  const page = open(mailbox);
  const first = write(mailbox, net.client, 'first');
  page.leave();
  await net.sends[0]!.take({ id: 100 });
  assert.equal(first.id, 100, 'its receipt is kept');
  assert.deepEqual(page.told, [], 'the page that was left is told nothing');
  const back = open(mailbox);
  write(mailbox, net.client, 'second');
  await settle();
  assert.deepEqual(net.said(), ['first', 'second']);
  await net.sends[1]!.take({ id: 101 });
  assert.deepEqual(back.told, ['room > room 101']);
  assert.deepEqual(net.said(), ['first', 'second']);
});

test('messages waiting behind it go out in order while Messages is closed', async () => {
  const mailbox = account(), net = network();
  const page = open(mailbox);
  for (const body of ['one', 'two', 'three']) write(mailbox, net.client, body);
  page.leave();
  assert.deepEqual(net.said(), ['one'], 'one at a time');
  await net.sends[0]!.take({ id: 1 });
  assert.deepEqual(net.said(), ['one', 'two']);
  await net.sends[1]!.take({ id: 2 });
  await net.sends[2]!.take({ id: 3 });
  assert.deepEqual(net.said(), ['one', 'two', 'three']);
  assert.deepEqual(mailbox.outbox.room!.map(out => out.id), [1, 2, 3]);
  assert.equal(mailbox.flushing.size, 0);
});

test('coming back while a message is on its way never sends it a second time', async () => {
  const mailbox = account(), net = network();
  const page = open(mailbox);
  write(mailbox, net.client, 'one');
  page.leave();
  const back = open(mailbox);
  write(mailbox, net.client, 'two');
  await settle();
  assert.deepEqual(net.said(), ['one']);
  await net.sends[0]!.take({ id: 1 });
  assert.deepEqual(net.said(), ['one', 'two']);
  assert.deepEqual(back.told, ['room > room 1'], 'the page open now is the one told');
});

test('a failure after leaving is marked, the next one still goes, and Try again keeps its id', async () => {
  const mailbox = account(), net = network();
  const page = open(mailbox);
  const lost = write(mailbox, net.client, 'lost');
  write(mailbox, net.client, 'next');
  page.leave();
  await net.sends[0]!.refuse('unconfirmed');
  assert.equal(lost.failed, problem('offline'));
  assert.equal(mailbox.drafts.room!.issue, problem('offline'));
  await net.sends[1]!.take({ id: 2 });
  assert.equal(net.sends.length, 2, 'a failed one waits for Try again');
  lost.failed = undefined;
  void flush(mailbox, net.client, 'room');
  assert.equal(net.sends[2]!.request.clientId, net.sends[0]!.request.clientId);
});

test('words turned down go back in the box only when their chat is on screen', async () => {
  const mailbox = account(), net = network();
  const page = open(mailbox);
  write(mailbox, net.client, 'here');
  await net.sends[0]!.refuse('moderated');
  assert.equal(mailbox.drafts.room!.body, 'here');
  assert.deepEqual(mailbox.outbox.room, []);
  mailbox.drafts.room!.body = '';
  const away = write(mailbox, net.client, 'away');
  page.leave();
  await net.sends[1]!.refuse('moderated');
  assert.equal(mailbox.drafts.room!.body, '');
  assert.equal(away.failed, problem('moderated'));
});

test('another account stops the queue, and its own messages go at once', async () => {
  const mailbox = account(7), net = network();
  write(mailbox, net.client, 'mine');
  write(mailbox, net.client, 'also mine');
  mailbox.account(8);
  const theirs = write(mailbox, net.client, 'theirs');
  assert.deepEqual(net.said(), ['mine', 'theirs'], 'the old send holds nothing up');
  await net.sends[0]!.take({ id: 1 });
  assert.deepEqual(net.said(), ['mine', 'theirs']);
  await net.sends[1]!.take({ id: 2 });
  assert.equal(theirs.id, 2);
  assert.deepEqual(net.sends.map(s => s.request.viewer), [7, 8]);
});

test('an ended sign-in, or a locked wallet, stops the queue on or off Messages', async () => {
  for (const error of ['locked', 'signed-out', 'account-changed']) for (const away of [false, true]) {
    const mailbox = account(), net = network();
    const page = open(mailbox);
    write(mailbox, net.client, 'one');
    write(mailbox, net.client, 'two');
    if (away) page.leave();
    await net.sends[0]!.refuse(error);
    assert.deepEqual(net.said(), ['one'], error);
    assert.deepEqual([mailbox.viewer, mailbox.outbox], [undefined, {}]);
    assert.deepEqual(page.told, away ? [] : ['expired ' + error]);
  }
  // The wallet locked while a photo was going up: its message never goes.
  const mailbox = account(), net = network();
  write(mailbox, net.client, 'look', room, [{ data: 'data:image/png;base64,AA' }]);
  mailbox.stop();
  await net.uploads[0]!('a.jpg');
  assert.deepEqual(net.said(), []);
});

test('a first message answered after leaving moves the rest to its conversation', async () => {
  const mailbox = account(), net = network();
  const person: Chat = { kind: 'person', id: 5, name: 'mira' }, key = chatKey(person);
  const page = open(mailbox, key);
  write(mailbox, net.client, 'hi', person);
  write(mailbox, net.client, 'there', person);
  page.leave();
  await net.sends[0]!.take({ id: 1, conversation: 9 });
  const direct = chatKey({ kind: 'direct', id: 9 });
  assert.deepEqual(net.sends[1]!.request.chat, { kind: 'direct', id: 9 });
  await net.sends[1]!.take({ id: 2, conversation: 9 });
  assert.deepEqual(Object.keys(mailbox.outbox), [direct]);
  assert.deepEqual(mailbox.outbox[direct]!.map((out: Outgoing) => out.id), [1, 2]);
  assert.ok(mailbox.drafts[direct] && !mailbox.drafts[key]);
  assert.equal(net.sends.length, 2);
});

// The phone page's own mkSend, run as it is written there.
test('the phone sends again with the same id, and never from another account', async () => {
  const page = readFileSync(new URL('../../ui/index.html', import.meta.url), 'utf8');
  const start = page.indexOf('  const SEND_AGAIN = '), end = page.indexOf('  // A message on its way shows at once', start);
  assert(start > 0 && end > start);
  const run = async (switches: boolean) => {
    const board = { me: { id: 7 } }, sent: string[] = [];
    const note = { classList: { remove() {} }, setAttribute() {}, hasAttribute: () => false, removeAttribute() {} };
    const mk = async (_: string, __: string, msg: { client_id: string }) => {
      sent.push(msg.client_id);
      if (switches) board.me = { id: 8 };
      if (sent.length === 1) throw "Orien Network can't be reached.";
      return { id: 1 };
    };
    const mkSend = new Function('board', 'mk', '$', 'setTimeout', page.slice(start, end) + '\nreturn mkSend;')(
      board, mk, () => note, (go: () => void) => queueMicrotask(go));
    return { answer: await mkSend('/room/messages', { body: 'hi' }, 7).catch((error: unknown) => error), sent };
  };
  const again = await run(false);
  assert.deepEqual(again.answer, { id: 1 });
  assert.equal(again.sent.length, 2);
  assert.equal(again.sent[0], again.sent[1]);
  const other = await run(true);
  assert.equal(other.answer, 'signin:');
  assert.equal(other.sent.length, 1);
});
