import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chatEntries } from '../src/features/messages/model.ts';
import { around, leftOff, reaches } from '../src/features/messages/leftOff.ts';
import { mergeThread, type Message, type Thread } from '../src/services/messages.ts';

const said = (from: number, to: number, more: Partial<Message> = {}): Message[] =>
  Array.from({ length: to - from + 1 }, (_, i) => ({ id: from + i, created: from + i, body: 'hi', sender: 2, ...more }));
const page = (from: number, to: number, more: boolean, version = 5): Thread => ({ messages: said(from, to), more, version });
const ids = (thread: Thread) => thread.messages.map(m => m.id);
const run = (from: number, to: number) => said(from, to).map(m => m.id);

test('a place to jump back to needs five messages by others after a known read mark', () => {
  assert.equal(leftOff(said(1, 20), 15, 1), 15);
  assert.equal(leftOff(said(1, 20), 16, 1), undefined);
  assert.equal(leftOff(said(1, 20), 0, 1), undefined);
  assert.equal(leftOff(said(1, 20, { sender: 1 }), 5, 1), undefined);
  assert.equal(leftOff(said(1, 20, { wheel_rays: { rays: 5, slot: 0, turn: 1 } } as Partial<Message>), 5, 1), undefined);
});

test('the loaded chat reaches the place when it goes back that far, or has nothing older', () => {
  assert(reaches(page(50, 99, true), 50));
  assert(!reaches(page(50, 99, true), 49));
  assert(reaches(page(50, 99, false), 3));
});

test('far back, the stretch stands alone and polls add nothing to its end', () => {
  const far = around(page(900, 960, true, 9), page(241, 300, true, 8), page(301, 400, true, 7));
  assert.deepEqual(ids(far), run(241, 400));
  assert(far.ahead && far.more);
  assert.equal(far.version, 7);
  const polled = mergeThread(far, { messages: [], more: true, version: 10, changed: [{ id: 250, removed: true }] });
  assert(polled.ahead && !ids(polled).includes(250));
  assert.equal(ids(polled).at(-1), 400);
});

test('a stretch that meets the loaded messages joins them without gaps or repeats', () => {
  const near = around(page(350, 410, true, 5), page(241, 300, true), page(301, 400, true, 9));
  assert.deepEqual(ids(near), run(241, 410));
  assert(!near.ahead);
  assert.equal(near.version, 5);
});

test('the line stands before the first message after the place, and splits a card of wheel wins', () => {
  const wins = said(1, 6, { wheel_rays: { rays: 5, slot: 0, turn: 1 } } as Partial<Message>);
  const entries = chatEntries([...wins, ...said(7, 8)], 3);
  assert.deepEqual(entries.map(entry => [entry.run?.map(m => m.id) ?? entry.id, !!entry.here]), [[[1, 2, 3], false], [[4, 5, 6], true], [7, false], [8, false]]);
  assert(!chatEntries(said(1, 4)).some(entry => entry.here));
});
