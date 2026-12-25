import test from 'node:test';
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { readPacks } from '../scripts/packs.ts';
import { stakingMessage } from '../src/features/staking/copy.ts';
import { outdated, previewer, versionLine, type Checked, type Listed, type Order, type OwnNode } from '../src/services/staking.ts';
import { sampleStakes } from '../src/preview/staking.ts';
import type { Display } from '../src/preferences.svelte.ts';

const add = (amount: string): Order => ({ action: 'add', amount });

test('the room an amount would leave is asked once typing pauses, and only the latest answer shows', async () => {
  const asked: string[] = [], shown: string[] = [], failed: unknown[] = [];
  const answers = new Map<string, { resolve: (v: Checked) => void; reject: (e: unknown) => void }>();
  const preview = previewer(order => {
    const amount = order.action === 'add' ? order.amount! : '';
    asked.push(amount);
    return new Promise<Checked>((resolve, reject) => answers.set(amount, { resolve, reject }));
  }, result => shown.push(result.room!.after), reason => failed.push(reason), 5);
  const answer = (amount: string) => answers.get(amount)!.resolve({ caution: null, room: { before: '1', after: amount } });

  for (const amount of ['1', '10', '100']) preview.ask(add(amount));
  await sleep(20);
  assert.deepEqual(asked, ['100'], 'only the amount the typing stopped at');
  // A newer amount: the older one's answer, or refusal, says nothing any more.
  preview.ask(add('200'));
  await sleep(20);
  answer('100'); answer('200');
  await sleep(0);
  assert.deepEqual(shown, ['200']);
  preview.ask(add('300'));
  await sleep(20);
  preview.cancel();
  answers.get('300')!.reject('late');
  await sleep(0);
  assert.deepEqual(failed, []);
  preview.ask(add('400'));
  await sleep(20);
  answers.get('400')!.reject('This validator is full.');
  await sleep(0);
  assert.deepEqual(failed, ['This validator is full.']);
});

const reasons = ["Your validator needs version 1.13.2 first. It's on 1.13.1.", 'Your validator needs version 1.13.2 first.',
  "Your validator isn't answering right now.", 'Your validator is changing its keys. Try again in an hour.',
  "Your validator didn't confirm this. Check that it runs as it should.", "Your validator isn't on the network right now.",
  'This validator is full.', 'Only 250 ORN fits.', 'Only the first 7,419 ORN adds room right now.', "This won't add room right now."];

test('why more can’t be added to a stake, or how much helps, is said in every language', () => {
  for (const [code, pack] of Object.entries(readPacks())) {
    const t: Display['t'] = key => pack.labels[key] ?? key;
    const format: Display['format'] = (key, ...values) => t(key).replace(/\{(\d+)\}/g, (_, i) => String(values[i]));
    for (const text of reasons) {
      const shown = stakingMessage(text, t, format);
      if (code === 'en') assert.equal(shown, text); else assert.notEqual(shown, text, `${code}: ${text}`);
    }
    assert.ok(stakingMessage(reasons[0]!, t, format).includes('1.13.1'), code);
    assert.ok(stakingMessage(reasons[8]!, t, format).includes('7,419'), code);
  }
  assert.deepEqual(reasons.filter(outdated), reasons.slice(0, 2), 'only these are solved by updating');
});

test('the version line says whether to wait, update or do nothing', () => {
  const own = (release: string | null, updates_itself: boolean | null, issue: string | null = null): OwnNode => ({ release, updates_itself, issue });
  const listed = (release: string | null, current: boolean) => ({ release, checks: [{ id: 'current', ok: current, says: '' }] }) as unknown as Listed;
  const line = (...args: Parameters<typeof versionLine>) => { const { label, values, running, command } = versionLine(...args) ?? {}; return [label, values?.[0] ?? running, !!command]; };
  const most = "Most validators update themselves. If yours doesn't, run this on its server:";

  assert.deepEqual(line(own('1.13.2', true), listed('1.13.2', true), '1.13.2'), ['Version {0}, up to date', '1.13.2', false]);
  assert.deepEqual(line(own('1.13.10', false), undefined, '1.13.9'), ['Version {0}, up to date', '1.13.10', false], 'counted as numbers');
  assert.deepEqual(line(own('1.13.2', true), listed('1.13.2', true), '1.13.3'), ['Version {0} is out. Yours will update itself soon.', '1.13.3', false]);
  assert.deepEqual(line(own('1.13.2', true), listed('1.13.2', false), '1.13.3'), ['Yours should have updated by now.', '1.13.2', true]);
  assert.deepEqual(line(own('1.13.2', false), listed('1.13.2', true), '1.13.3'), ['Version {0}. Update needed.', '1.13.2', true]);
  assert.deepEqual(line(own('1.13.1', null, reasons[0]!), listed('1.13.1', true), '1.13.2'), [most, '1.13.1', true]);
  // Nobody runs the version it needs yet, so the list can't call it old: the reason for the greyed-out button does.
  assert.deepEqual(line(own('1.13.1', null, reasons[0]!), listed('1.13.1', true), '1.13.1'), [most, '1.13.1', true]);
  assert.deepEqual(line(own(null, null, reasons[1]!)), [most, undefined, true]);
  // A failed check of a validator that didn't answer isn't about its version.
  assert.deepEqual(line(own('1.13.2', true), listed(null, false), '1.13.3'), ['Version {0} is out. Yours will update itself soon.', '1.13.3', false]);
  assert.deepEqual(line(own(null, null, reasons[2]!), listed(null, false), '1.13.2'), ["Your validator isn't answering right now.", undefined, false]);
  assert.deepEqual(line(undefined, listed('1.13.2', true), '1.13.3'), [undefined, '1.13.2', false], 'not asked yet');
  assert.equal(versionLine(undefined), undefined);
});

test('the sample operator’s room grows with its stake until its weight is what limits it', async () => {
  const sample = sampleStakes(() => 'sample-mining-only', 'ready');
  const now = await sample.now();
  assert.equal(now.own?.account, now.address);
  const ready = await sample.check({ action: 'add' });
  assert.deepEqual([ready.helps, ready.own?.issue, ready.room?.before], ['2000', null, now.own?.room]);
  assert.deepEqual((await sample.check(add('500'))).room, { before: '192,000', after: '202,000' });
  const most = await sample.check(add('2000')), past = await sample.check(add('2400'));
  assert.equal(most.caution, null);
  assert.equal(past.caution, 'Only the first 2,000 ORN adds room right now.');
  assert.ok(Number(past.room!.after.replace(',', '')) < Number(most.room!.after.replace(',', '')));
  await assert.rejects(async () => sampleStakes(() => 'sample-mining-only', 'offline').check(add('500')));
});
