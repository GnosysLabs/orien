// First run: pnpm exec playwright install webkit chromium. Then pnpm test:passport.
// PASSPORT_PROOF=/path/to/folder saves screenshots from the disposable accounts.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { createServer } from 'vite';
import { chromium, webkit } from 'playwright';
import { mobile } from './mobile.mjs';

const root = resolve('../../..');
const proof = process.env.PASSPORT_PROOF;
const binary = 'passport_offline';
const build = execFileSync('cargo', ['build', '--locked', '-p', 'orien-market', '--example', binary,
  '--message-format=json-render-diagnostics'], { cwd: root, encoding: 'utf8', maxBuffer: 16 << 20 });
const exe = build.trim().split('\n').map(line => JSON.parse(line))
  .find(item => item.executable && item.target.name === binary).executable;

const tmp = mkdtempSync(join(tmpdir(), 'orien-passport-'));
const store = join(tmp, 'store');
mkdirSync(store);
const child = spawn(exe, [], { cwd: store, stdio: ['pipe', 'pipe', 'inherit'] });
const exited = once(child, 'exit');
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
async function read() {
  const { done, value } = await lines.next();
  if (done) throw Error('Offline Market stopped unexpectedly');
  return JSON.parse(value);
}
function send(message) {
  child.stdin.write(JSON.stringify(message) + '\n');
  return read();
}
const passport = 'community/passport';
async function journal(user, body, status = 200) {
  const response = await send({ user, path: passport, body });
  assert.equal(response.status, status, user + ' ' + (body?.action ?? 'journal') + ': ' + response.data?.error);
  return response.data;
}
function request(user, q) {
  switch (q.kind) {
    case 'passport': return send({ user, path: passport, body: q.change });
    case 'profile': return send({ user, path: 'users/' + encodeURIComponent(q.name) });
    case 'members': return send({ user, path: 'community/members?q=' + encodeURIComponent(q.term) });
    case 'stamp_inbox': return send({ user, path: passport + '/incoming' });
    case 'notices': return send({ user, path: 'notices?room=1&reacts=1&mentions=1&social=1&videos=1&trades=1&stakes=1' });
    case 'seen': return send({ user, path: 'notices/seen', body: {} });
    default: throw Error('Unexpected request ' + q.kind);
  }
}

let server, ids;
const browsers = [];
const errors = [];
async function login(name, compact = false, browser = browsers[0]) {
  const page = await browser.newPage({
    viewport: compact ? { width: 390, height: 790 } : { width: 1322, height: 714 },
    deviceScaleFactor: 1.5, reducedMotion: compact ? 'reduce' : 'no-preference',
  });
  const origin = server.resolvedUrls.local[0];
  await page.route('**/*', route => route.request().url().startsWith(origin) ? route.continue() : route.abort());
  page.on('pageerror', error => { errors.push(error); console.error(name, error.message); });
  page.setDefaultTimeout(10000);
  await page.exposeFunction('member', () => ({ name, viewer: ids[name] }));
  await page.exposeFunction('requestMarket', q => request(name, q));
  await page.goto(origin + 'tests/passport/index.html');
  await button(page, 'My Passport').waitFor();
  return page;
}

const button = (page, name) => page.getByRole('button', { name, exact: true });
const click = (page, name) => button(page, name).click();
const focus = page => page.evaluate(() => window.dispatchEvent(new Event('focus')));
async function imprint(page, title) {
  const stamp = page.locator('.seal.landing');
  await stamp.locator('.block').waitFor();
  assert.equal(await stamp.getAttribute('aria-label'), title);
  await stamp.waitFor({ state: 'detached' });
}
async function close(page) {
  await click(page, 'Close passport');
  await page.locator('.reader').waitFor({ state: 'detached' });
}
const robin = { picture: 'Rabbit', shape: 'Arch', ink: 'Plum', country: 'CA', motto: 'Follow the moon' };
const sage = { picture: 'Owl', shape: 'Hexagon', ink: 'Forest', country: 'JP', motto: 'Stay curious' };
const greeting = 'Hello from the maples!';
const reply = 'Meet you under the stars.';
async function design(page, seal) {
  await page.locator('.award .visit').click();
  await imprint(page, 'Linked wallet');
  const fits = await page.locator('.reader').evaluate(reader => {
    const book = reader.querySelector('.book').getBoundingClientRect();
    const detail = reader.querySelector('.detail').getBoundingClientRect();
    return reader.scrollHeight <= reader.clientHeight && detail.left >= book.right;
  });
  assert.ok(fits, 'The book and stamp details should fit side by side without scrolling');
  await click(page, 'My stamp');
  const lines = await page.locator('.studio footer button').evaluateAll(buttons => buttons.map(button => {
    const range = document.createRange();
    range.selectNodeContents(button.lastChild);
    return range.getClientRects().length;
  }));
  assert.deepEqual(lines, [1, 1], 'Cancel and Save stamp should each fit on one line');
  for (const option of [seal.picture, seal.shape, seal.ink]) await click(page, option);
  await page.locator('input[maxlength="24"]').fill(seal.motto);
  await page.locator('.studio select').selectOption(seal.country);
  await click(page, 'Save stamp');
  await imprint(page, 'Signature');
  await close(page);
}
async function offer(page, name, query, keyboard = false) {
  await click(page, 'My Passport');
  await click(page, 'Swap');
  const field = page.getByPlaceholder('@username');
  await field.fill(query);
  const match = page.getByRole('option', { name, exact: true });
  await match.waitFor();
  if (keyboard) {
    await field.press('ArrowDown');
    assert.equal(await match.getAttribute('aria-selected'), 'true');
    await field.press('Enter');
  } else {
    await match.click();
  }
  await page.getByText('For ' + name, { exact: true }).waitFor();
  const other = page.locator('.pair .party').last();
  if (name === 'Sage') {
    assert.match(await other.locator('svg[role="img"]').getAttribute('aria-label'), /Sage.*Owl.*STAY CURIOUS/);
    if (proof) await page.locator('.postal').screenshot({path:join(proof,'both-stamps.png')});
  } else await other.locator('.empty').waitFor();
  await page.locator('textarea').fill(greeting);
  await click(page, 'Send request');
  await button(page, 'Withdraw request').waitFor();
}
async function review(page, name) {
  await focus(page);
  await click(page, '1 pending stamp request');
  await page.locator('.exchange .row').filter({ hasText: name }).getByRole('button', { name:'Review request' }).click();
  assert.equal(await page.locator('.dedication').textContent(), greeting);
}

function invite(name) {
  return { action: 'send', to: ids[name], design: robin, note: greeting };
}

async function record(page, time, isRobin) {
  const details = page.locator('.detail .copy');
  const [who, region, received, sent] = isRobin ? ['Sage', 'Japan', reply, greeting] : ['Robin', 'Canada', greeting, reply];
  await page.locator('.seal[aria-label="' + who + '"]').waitFor();
  assert.equal(await page.locator('.paper[aria-label="Swap record"]').count(), 0);
  assert.equal(await details.locator('strong').textContent(), who + ' · ' + region);
  assert.deepEqual(await details.locator('.hand').allTextContents(), [received, sent]);
  const date = new Intl.DateTimeFormat('en-GB', {
    day: '2-digit', month: 'short', year: 'numeric', timeZone: 'UTC',
  });
  assert.ok((await details.locator('.date').textContent()).endsWith(date.format(time).toUpperCase()));
}

async function awards(page) {
  await close(page);
  await page.getByText('2 new passport stamps').waitFor();
  await click(page, 'Dismiss stamp notification');
  await page.reload();
  await click(page, 'Notifications');
  const entries = page.locator('button.entry');
  await entries.filter({ hasText: 'Kind Words' }).waitFor();
  await entries.filter({ hasText: 'First Swap' }).waitFor();
  assert.equal(await page.locator('.award').count(), 0, 'A reload must not repeat the banner');
  await entries.filter({ hasText: 'First Swap' }).click();
  await imprint(page, 'First Swap');
  assert.match(await page.locator('.turns').innerText(), /07–08/);
  await page.locator('.new-stamp').filter({ hasText: 'Kind Words' }).click();
  await imprint(page, 'Kind Words');
  await close(page);
}

async function declinedAndCancelled(a, b) {
  await offer(a, 'Piper', 'er', true);
  await click(a, 'Withdraw request');
  await a.getByText('Request withdrawn.').waitFor();
  await click(a, 'Close swap');
  await close(a);
  await journal('Fern', invite('Sage'));
  await review(b, 'Fern');
  await click(b, 'Decline');
  await b.getByText('Request declined. No stamps were added.').waitFor();
  await click(b, 'Close swap');
  await journal('Fern', invite('Sage'), 400);

  await journal('Fern', invite('Ivy'));
  const blocked = await send({ user: 'Ivy', path: 'accounts/' + ids.Fern + '/block', body: { block: true } });
  assert.equal(blocked.status, 200);
  await journal('Ivy', invite('Fern'), 400);
  await journal('Ash', invite('Lark'));
  await journal('Lark', { action: 'preference', enabled: false });
  await journal('Piper', invite('Lark'), 400);
  for (const user of Object.keys(ids)) {
    const book = await journal(user);
    assert.deepEqual(book.requests, []);
    const exchanged = user === 'Robin' || user === 'Sage';
    assert.equal(book.history.length, exchanged ? 1 : 0);
    // Only Robin and Sage saved personal designs. Using a default in a
    // request must not award Signature or consume its first-save alert.
    assert.equal(Object.hasOwn(book.discoveries.awards, 'signature'), exchanged);
    assert.equal(!!book.discoveries.awards.exchange, exchanged);
    assert.equal(!!book.discoveries.awards.dedication, exchanged);
  }
  console.log('✓ Withdrawal, decline, cooldown, block and opt-out left no stray requests or awards');
}

async function privacy(owner) {
  await click(owner, 'My Passport');
  const guest = await login('Fern');
  await click(guest, 'Visit Robin');
  await click(guest, 'Open Robin’s passport');
  await close(guest);
  await click(guest, 'Open Robin’s passport');
  assert.equal(await guest.locator('.turns span').textContent(), '01–02 / 12');
  assert.equal(await guest.locator('.record .entry, .new-stamp, .journal').count(), 0);
  const { data, status } = await request('Fern', { kind: 'profile', name: 'Robin' });
  assert.equal(status, 200);
  assert.equal(data.account.passportCover, 'Evergreen');
  assert.deepEqual(data.account.passportStamp, robin);
  const identity = async page => {
    const document = page.locator('.reader .document');
    await document.locator('.personal svg[role="img"]').waitFor();
    assert.equal(await document.locator('.rosette').count(), 1);
    assert.equal(await document.locator('.autograph svg').count(), 0);
    return document.locator('.personal svg[role="img"]').getAttribute('aria-label');
  };
  assert.equal(await identity(guest), await identity(owner));
  if (proof) await guest.locator('.reader .document').screenshot({path:join(proof,'visitor-identity.png')});
  await close(owner);
  const {awards, received} = data.account.passportPages;
  assert.ok(Object.hasOwn(awards, 'signature') && Object.hasOwn(awards, 'exchange'));
  assert.deepEqual(received.map(item => item.stamp), [{name:'Sage', design:sage}]);
  await click(guest, 'Index');
  await guest.locator('nav .journal').filter({ hasText:'Encounters & Discoveries' }).click();
  await guest.locator('.seal[aria-label="First Swap"]').waitFor();
  assert.equal(await button(guest, 'Replay stamp').count(), 0);
  await click(guest, 'Index');
  await guest.locator('nav .journal').filter({ hasText:'Personal swaps' }).click();
  await guest.locator('.seal[aria-label="Sage"]').waitFor();
  assert.equal(await guest.locator('.record, .hand').count(), 0);
  const visible = await guest.locator('.reader').textContent();
  for (const note of [greeting, reply]) {
    assert.ok(!JSON.stringify(data).includes(note));
    assert.ok(!visible.includes(note));
  }
  await guest.close();
  console.log('✓ Owner and visitor see both seals, and all public pages, while notes stay private');
}

async function reopen(first, second) {
  assert.deepEqual(await send({ restart: true }), { restarted: true });
  for (const [name, before] of [['Robin', first], ['Sage', second]]) {
    const book = await journal(name);
    assert.deepEqual(book.history, before.history);
    assert.deepEqual(book.settings, before.settings);
    assert.deepEqual(book.unreadStamps, []);
    const page = await login(name, name === 'Sage', name === 'Sage' ? browsers[0] : browsers[1]);
    await click(page, 'My Passport');
    await click(page, 'Index');
    await page.locator('nav .journal').filter({ hasText: 'Personal swaps' }).click();
    await record(page, first.history[0].time, name === 'Robin');
    assert.equal(await page.locator('.award, .new-stamp, .landing').count(), 0);
    await page.close();
  }
  console.log('✓ Fresh desktop and compact sessions restored both records after restart without repeat alerts');
}

async function exercise() {
  const a = await login('Robin');
  const b = await login('Sage', false, browsers[1]);
  await Promise.all([design(a, robin), design(b, sage)]);
  await click(a, 'My Passport');
  await click(a, 'Cover');
  await click(a, 'Evergreen');
  await a.locator('[aria-label="Evergreen"][aria-pressed=true]').waitFor();
  await close(a);
  console.log('✓ Created two personal stamps and saw both achievement animations');

  await offer(a, 'Sage', '@sa');
  const pending = await journal('Sage');
  assert.deepEqual((await journal('Fern')).requests, []);
  assert.equal(pending.requests.length, 1);
  assert.equal(pending.history.length, 0);
  assert.deepEqual(pending.unreadStamps, []);
  const accept = { action: 'accept', id: pending.requests[0].id, design: sage, note: reply };
  await journal('Fern', accept, 400);
  await journal('Robin', invite('Sage'), 400);
  await review(b, 'Robin');
  await b.locator('textarea').fill(reply);
  await click(b, 'Accept swap');
  await b.locator('.seal[aria-label="Robin"]').waitFor();
  await focus(a);
  await Promise.all([imprint(a, 'Sage'), imprint(b, 'Robin')]);
  await journal('Sage', accept, 400);
  await journal('Robin', invite('Sage'), 400);
  const first = await journal('Robin');
  const second = await journal('Sage');
  const { time } = first.history[0];
  assert.equal(time, second.history[0].time);
  assert.deepEqual(first.history[0].theirs.design, sage);
  assert.deepEqual(second.history[0].theirs.design, robin);
  for (const book of [first, second]) {
    assert.equal(book.history[0].id, accept.id);
    assert.equal(book.discoveries.countries, 1);
    assert.equal(book.discoveries.people, 1);
    assert.deepEqual(book.unreadStamps.toSorted(), ['dedication', 'exchange']);
  }
  await record(a, time, true);
  await record(b, time, false);
  console.log('✓ Both stamps landed with the right names, countries, notes and date');
  if (proof) {
    mkdirSync(proof, { recursive: true });
    await a.evaluate(() => document.fonts.ready.then(() => true));
    await a.locator('.reader').screenshot({ path: join(proof, 'passport-exchange.png') });
  }
  await Promise.all([awards(a), awards(b)]);
  console.log('✓ Reload kept both stamps in the bell without repeating the banner, and opened the right spread');
  await declinedAndCancelled(a, b);
  await privacy(a);
  await Promise.all([a.close(), b.close()]);
  const updated = await journal('Robin', {
    action: 'save_design', revision: first.settings.revision, existing: true, publish: true,
    design: { ...robin, picture: 'Fox' },
  });
  assert.equal(updated.settings.design.picture, 'Fox');
  const profile = await request('Fern', {kind:'profile', name:'Robin'});
  assert.equal(profile.data.account.passportStamp.picture, 'Fox');
  await reopen({ ...first, settings: updated.settings }, second);
}

try {
  ids = await read();
  server = await createServer({
    mode: 'desktop', cacheDir: join(tmp, 'vite'), logLevel: 'error',
    server: { host: '127.0.0.1', port: 0, open: false },
    optimizeDeps: { entries: ['tests/passport/entry.js'] },
  });
  await server.listen();
  browsers.push(await webkit.launch());
  browsers.push(await chromium.launch());
  await exercise();
  await mobile(browsers[0], false, 'Piper', ids, send, proof);
  await mobile(browsers[1], true, 'Ash', ids, send, proof);
  assert.deepEqual(errors, []);
} catch (error) {
  for (const context of browsers.flatMap(browser => browser.contexts())) {
    for (const page of context.pages()) console.error((await page.locator('body').innerText()).slice(0, 450));
  }
  throw error;
} finally {
  await Promise.allSettled(browsers.map(browser => browser.close()));
  child.stdin.end();
  await Promise.all([server?.close(), exited]);
  rmSync(tmp, { recursive: true, force: true });
}
