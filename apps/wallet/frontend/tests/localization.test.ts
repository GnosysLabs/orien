import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { parse } from 'svelte/compiler';
import { readPacks } from '../scripts/packs.ts';
import { stakingMessage, stakingTime } from '../src/features/staking/copy.ts';
import type { Display } from '../src/preferences.svelte.ts';

// The pack validator can't see a label that never went through t() at all.
test('wallet forms, staking and gift cards have no untranslated static copy', () => {
  const literals = new Set(['ORN', 'SOL', 'ORN/SOL', 'Telegram', 'X', 'Discord', 'https://', '7-orbit-lantern']);
  for (const name of [
    'settings/LinkDevice', 'settings/ProfileEditor', 'settings/Wallets', 'settings/AddWallet',
    'staking/Staking', 'staking/Card', 'staking/Sheet', 'staking/Own', 'messages/Envelope',
    'exchange/Exchange', 'exchange/Book', 'exchange/Buy', 'exchange/Pay', 'exchange/MyOrders', 'exchange/OrderRow',
    'exchange/SellSheet', 'exchange/FindFunds', 'home/Exchanges',
  ]) {
    const source = readFileSync(new URL('../src/features/' + name + '.svelte', import.meta.url), 'utf8');
    function visit(node: unknown) {
      if (!node || typeof node !== 'object') return;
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
    assert.equal(stakingMessage('Unknown diagnostic', t, format), 'Unknown diagnostic');
  }
});
