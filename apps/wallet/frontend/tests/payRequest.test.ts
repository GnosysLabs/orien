import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

// The phone page's own code for paying a seller's request, run as it is written there.
const page = readFileSync(new URL('../../ui/index.html', import.meta.url), 'utf8');
const start = page.indexOf('  const PAY_NOTES = '), end = page.indexOf('  // Buyer: pay a request from this wallet', start);
const again = page.match(/ {2}const SEND_AGAIN = .+/)![0];

type Order = { seq: number; to: string; amount: number; kind?: string };
const REQUEST = { id: 5, kind: 'request', amount: 200_000_000_000 };

/** A phone, the network it pays on and the Market it tells. `kept` survives the app's restarts. */
function phone(kept = new Map<string, string>()) {
  const world = {
    kept, wallet: 'me', orders: [] as Order[], pending: undefined as Order | undefined, explorer: true, told: [] as { request: number; client_id: string }[],
    // What goes wrong with the next payment or note, if anything.
    pay: undefined as undefined | 'password' | 'signed, no answer' | 'went, no answer', note: undefined as undefined | string, now: 1_000_000_000_000,
  };
  const settle = (order: Order) => { world.orders.push(order); world.pending = undefined; };
  const invoke = async (command: string, args: { to: string; amount: string; at: number }) => {
    if (command === 'overview_now') return { quorum: true, address: world.wallet, payments: world.orders.length };
    if (command === 'explorer') {
      if (!world.explorer) throw "The explorer can't be reached.";
      return { payments_made: world.orders.length, more: false,
        activity: world.orders.filter(o => !o.kind).map(o => ({ kind: 'sent', seq: o.seq, amount: String(o.amount), counterparty: o.to })) };
    }
    assert.equal(command, 'send_payment_at');
    const how = world.pay; world.pay = undefined;
    if (how === 'password') throw 'password: wrong';
    if (args.at !== world.orders.length) throw 'Order number is not next';
    // As the wallet does it: what's signed under this number goes first.
    const wanted = { seq: args.at, to: args.to, amount: Number(args.amount) * 1e9 };
    const order = world.pending ?? wanted, earlier = order.to !== wanted.to || order.amount !== wanted.amount;
    if (how === 'signed, no answer') { world.pending = order; throw 'Not confirmed. Press Send again to finish it.'; }
    settle(order);
    if (how === 'went, no answer') throw 'the app closed';
    return { ...order, earlier };
  };
  const board = { me: { id: 7 } }, view = { get address() { return world.wallet; }, biometric: false };
  const chat = { id: 3, conv: { buying: true }, messages: [REQUEST] };
  const localStorage = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) };
  const mk = async (_: string, path: string, body: { request: number; client_id: string }) => {
    assert.equal(path, '/conversations/3/paid');
    const wrong = world.note; world.note = undefined;
    if (wrong) throw wrong;
    world.told.push(body);
  };
  const clock = { now: () => world.now };
  const run = new Function('invoke', 'board', 'view', 'chat', 'localStorage', 'mk', 'plainOrn', 'refreshChat', 'Date',
    again + '\n' + page.slice(start, end) + '\nreturn { payRequest, payTell, payNote };')(
    invoke, board, view, chat, localStorage, mk, (units: number) => String(units / 1e9), async () => {}, clock) as {
      payRequest(request: typeof REQUEST, to: string, password: string | null): Promise<boolean>; payTell(): Promise<void>; payNote(id: number): { sent?: boolean } | undefined };
  const paid = () => world.orders.filter(o => o.to === 'seller').length;
  return { ...run, world, paid, settle, pay: (to = 'seller') => run.payRequest(REQUEST, to, null) };
}

test('a payment that went through is only marked as paid after that, never made again', async () => {
  assert(start > 0 && end > start);
  const p = phone();
  assert.equal(await p.pay(), true);
  p.world.note = "Orien Network can't be reached.";
  await p.payTell();
  assert.deepEqual([p.world.told.length, p.payNote(5)?.sent], [0, true], 'still paid, not told yet');
  assert.equal(await p.pay(), true, 'pressed again');
  await p.payTell();
  await p.payTell();
  assert.deepEqual(p.world.told, [{ request: 5, client_id: 'paid-5-0' }]);
  assert.equal(p.paid(), 1);
});

test('an app closed right after paying finds the payment instead of making another', async () => {
  const p = phone();
  p.world.pay = 'went, no answer';
  await assert.rejects(p.pay(), undefined);
  const reopened = phone(p.world.kept);
  reopened.world.orders = p.world.orders;
  reopened.world.explorer = false;
  await assert.rejects(reopened.pay());
  assert.equal(reopened.paid(), 1, 'nobody can say yet: nothing is sent');
  reopened.world.explorer = true;
  assert.equal(await reopened.pay(), true);
  await reopened.payTell();
  assert.deepEqual([reopened.paid(), reopened.world.told.length], [1, 1]);
});

test('a payment signed and not confirmed is finished under its own number', async () => {
  const p = phone();
  p.world.pay = 'signed, no answer';
  await assert.rejects(p.pay());
  assert.equal(await p.pay(), true);
  assert.equal(p.paid(), 1);
  // The same when the seller changed address in between.
  const moved = phone();
  moved.world.pay = 'signed, no answer';
  await assert.rejects(moved.pay());
  assert.equal(await moved.pay('elsewhere'), true, 'the first one is the payment');
  assert.deepEqual(moved.world.orders.map(o => o.to), ['seller']);
});

test('another payment under that number leaves the request to pay', async () => {
  // One that was waiting goes first.
  const p = phone();
  p.world.pending = { seq: 0, to: 'friend', amount: 1 };
  assert.equal(await p.pay(), false);
  assert.equal(p.payNote(5), undefined);
  assert.equal(await p.pay(), true);
  assert.deepEqual(p.world.orders.map(o => o.to), ['friend', 'seller']);
  // One made after a try that never got an answer.
  const q = phone();
  q.world.pay = 'signed, no answer';
  await assert.rejects(q.pay());
  q.settle({ seq: 0, to: 'friend', amount: 1 });
  assert.equal(await q.pay(), false);
  assert.equal(await q.pay(), true);
  assert.equal(q.paid(), 1);
  // Staking isn't listed: not until its hour is surely on record.
  const r = phone();
  r.world.pay = 'signed, no answer';
  await assert.rejects(r.pay());
  r.settle({ seq: 0, to: 'validator', amount: 1, kind: 'stake' });
  await assert.rejects(r.pay(), (e: unknown) => /may have gone through/.test(String(e)));
  r.world.now += 3 * 3600e3;
  assert.equal(await r.pay(), false);
  assert.equal(await r.pay(), true);
});

test('a wrong password leaves nothing behind, and another wallet never pays what the first may have', async () => {
  const p = phone();
  p.world.pay = 'password';
  await assert.rejects(p.pay());
  assert.equal(p.payNote(5), undefined);
  p.world.pay = 'signed, no answer';
  await assert.rejects(p.pay());
  p.world.wallet = 'other';
  await assert.rejects(p.pay(), (e: unknown) => /may have gone through/.test(String(e)));
  assert.equal(p.paid(), 0);
});

test('a note the Market refuses for good is not sent forever', async () => {
  const p = phone();
  await p.pay();
  p.world.note = 'there is no such payment request';
  await p.payTell();
  await p.payTell();
  assert.deepEqual([p.world.told.length, p.payNote(5)?.sent], [0, true]);
});
