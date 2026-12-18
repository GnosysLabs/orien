import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { parse } from 'svelte/compiler';
import { readPacks } from '../scripts/packs.ts';
import { labels } from '../src/labels.ts';
import { byId, lookWords, signDates } from '../src/features/looks/looks.ts';
import { stakingMessage, stakingTime } from '../src/features/staking/copy.ts';
import type { Display } from '../src/preferences.svelte.ts';

// The pack validator can't see a label that never went through t() at all.
test('wallet forms, staking, gift cards, the exchange and the Rays shop have no untranslated static copy', () => {
  const literals = new Set(['ORN', 'SOL', 'ORN/SOL', 'ORN / SOL', 'Telegram', 'X', 'Discord', 'https://', '7-orbit-lantern', 'Rays', 'Orien Rays', 'Aa']);
  for (const name of [
    'settings/LinkDevice', 'settings/ProfileEditor', 'settings/Wallets', 'settings/AddWallet',
    'staking/Staking', 'staking/Card', 'staking/Sheet', 'staking/Own', 'messages/Envelope', 'messages/Wheel', 'messages/Wins',
    'exchange/Exchange', 'exchange/Chart', 'exchange/OrderBook', 'exchange/Ticket', 'exchange/Trades', 'exchange/Orders',
    'exchange/Detail', 'exchange/Others',
    'community/Shop', 'community/ShopPay', 'community/Rays', 'community/Spotlight', 'looks/Sample',
  ]) {
    const source = readFileSync(new URL('../src/features/' + name + '.svelte', import.meta.url), 'utf8');
    function visit(node: unknown) {
      if (!node || typeof node !== 'object') return;
      if ('type' in node && node.type === 'StyleDirective') return;
      if ('type' in node && node.type === 'Attribute' && 'name' in node
        && !['label', 'aria-label', 'title', 'placeholder'].includes(String(node.name))) return;
      if ('type' in node && node.type === 'Text' && 'data' in node) {
        const text = String(node.data).trim();
        if (/[a-z]/i.test(text)) assert.ok(literals.has(text), name + ' — ' + text);
      } else Object.values(node).forEach(visit);
    }
    visit(parse(source, { modern: true }).fragment);
  }
});

test('staking time and native warnings keep the values in each language', () => {
  for (const [code, pack] of Object.entries(readPacks())) {
    const t: Display['t'] = key => pack.labels[key] ?? key;
    const format: Display['format'] = (key, ...values) => t(key).replace(/\{(\d+)\}/g, (_, i) => String(values[i]));
    const time = stakingTime(t, format);
    assert.equal(time.when(1), t('in about an hour'));
    assert.equal(time.long(48), format('About {0} days', 2));
    const warning = 'Only 1.000000001 more behind that validator would still count. The rest would be locked without adding to what you earn.';
    const rendered = stakingMessage(warning, t, format);
    assert.ok(rendered.includes('1.000000001'));
    if (code !== 'en') assert.notEqual(rendered, warning);
    const detail = stakingMessage('Agreed on only 13 of its last 24 checkpoints. It is often offline or behind.', t, format);
    assert.equal(detail, format('It agreed on {0} of the last {1} checkpoints. It is often offline or behind.', '13', '24'));
    // The Market's reach check, counted in miners or, before anyone counts as one, in reports.
    const tail = 'this hour. Open that port to everyone, and allow enough connections for all of them.';
    const miners = stakingMessage(`61 of 85 miners (37% of the mining) could not reach this validator at 91.86.200.27:7101 ${tail}`, t, format);
    assert.equal(miners, format(`{0} of {1} miners ({2}% of the mining) could not reach {3} ${tail}`, '61', '85', '37', '91.86.200.27:7101'));
    const reports = stakingMessage(`Miners in 600 of 900 reports could not reach this validator at 1.2.3.4:7101 ${tail}`, t, format);
    assert.equal(reports, format(`Miners in {0} of {1} reports could not reach {2} ${tail}`, '600', '900', '1.2.3.4:7101'));
    for (const text of [miners, reports]) assert.ok(text.includes(':7101') && !/\{\d\}/.test(text), `${code}: ${text}`);
    if (code !== 'en') assert.ok(!miners.includes('could not reach') && !reports.includes('could not reach'), code);
    assert.equal(stakingMessage('Unknown diagnostic', t, format), 'Unknown diagnostic');
  }
});

test('the Rays shop speaks every language: items, groups, tabs and star sign dates', () => {
  const packs = readPacks();
  for (const [code, pack] of Object.entries(packs)) {
    if (code === 'en') continue;
    // readPacks refuses a pack missing any of them; spot-check they are really in place.
    assert.equal(Object.keys(pack.looks ?? {}).length, lookWords.length, code);
  }
  const zh = packs.zh!;
  assert.equal(zh.looks?.['Aries'], '白羊座');
  assert.equal(zh.looks?.['Frames'], '头像框');
  const format = (pack: typeof zh) => (key: '{0} to {1}', ...values: string[]) =>
    (pack.labels[key] ?? key).replace(/\{(\d+)\}/g, (_, i) => values[Number(i)]!);
  const aries = byId.get('sign-aries')!;
  assert.equal(signDates(aries, 'zh', format(zh)), '3月21日至4月19日');
  assert.equal(signDates(aries, 'en', format(packs.en!)), '21 Mar to 19 Apr');
});

// The Market writes why someone can't earn or shop, and why a Ray was dropped,
// in its own English. The app shows those words translated, so each one must be a label.
test('every reason the Market gives for Rays is translated', () => {
  const server = readFileSync(new URL('../../../../crates/market/src/rays.rs', import.meta.url), 'utf8');
  const body = (name: string) => server.slice(server.indexOf('fn ' + name), server.indexOf('\n    }\n', server.indexOf('fn ' + name)));
  const reasons = [...new Set([body('rays_why_not'), body('rays_gone')]
    .flatMap(text => [...text.matchAll(/Some\("([^"]+)"/g)].map(m => m[1]!)))];
  assert.ok(reasons.length >= 10, String(reasons.length));
  const known = new Set<string>(labels);
  for (const reason of reasons) assert.ok(known.has(reason), 'not a label: ' + reason);
});

// A refused super reaction (crates/market/src/supers.rs) reaches the app as
// a code (src-tauri messages.rs) and is said again in the person's language:
// each sentence the Market can give is a label, its reasons too. Too few
// Rays is the shop's own "short", said as 'You need {0} more ready Rays.'.
test('every refusal the Market gives for a super reaction is translated', () => {
  const server = readFileSync(new URL('../../../../crates/market/src/supers.rs', import.meta.url), 'utf8');
  const said = [...server.matchAll(/bail!\("([^"]+)"/g)].map(m => m[1]!.replace(/\{[a-z_]*\}/g, '{0}'));
  assert.ok(said.length >= 4, String(said.length));
  const known = new Set<string>(labels);
  for (const sentence of said) {
    if (sentence.includes('settled Rays')) assert.ok(known.has('You need {0} more ready Rays.'));
    else assert.ok(known.has(sentence), 'not a label: ' + sentence);
  }
  for (const reason of ['verify a wallet to earn Rays', "this account can't earn Rays right now"]) assert.ok(known.has(reason), reason);
  const zh = readPacks().zh!;
  assert.equal(zh.labels["You can't super react right now: {0}."], '暂时无法超级回应：{0}。');
});
