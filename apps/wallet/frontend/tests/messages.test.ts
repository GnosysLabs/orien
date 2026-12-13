import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chatKey, mergeThread, submitOnEnter, type Message } from '../src/services/messages.ts';
import { sampleMessenger } from '../src/preview/messages.ts';

test('Enter sends only outside composition, and Shift+Enter inserts a line', () => {
  const event = { key: 'Enter', shiftKey: false, isComposing: false, keyCode: 13 };
  assert(submitOnEnter(event));
  assert(!submitOnEnter({ ...event, shiftKey: true }));
  assert(!submitOnEnter({ ...event, isComposing: true }));
  assert(!submitOnEnter({ ...event, keyCode: 229 }));
});

test('paging keeps older messages without duplicating edits or retaining removed rows', () => {
  const m = (id: number, body = 'test'): Message => ({ id, body, created: id });
  const current = { messages: [m(2), m(3), m(4)], more: true };
  const first = mergeThread(current, { messages: [m(1), m(2)], more: false }, true);
  const refreshed = mergeThread(first, { messages: [m(2), m(4, 'edited'), m(5)], more: true });
  assert.deepEqual(refreshed.messages, [m(1), m(2), m(4, 'edited'), m(5)]);
  assert.equal(refreshed.more, false);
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
