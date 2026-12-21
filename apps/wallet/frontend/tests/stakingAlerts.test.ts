import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { readPacks } from '../scripts/packs.ts';
import { sampleSettings } from '../src/preview/settings.ts';

const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');

test('staking rewards have their own notification switch', async () => {
  const settings = sampleSettings();
  const off = await settings.request({ kind: 'set', key: 'staking', on: false }) as { staking: boolean; mining: boolean };
  assert.deepEqual([off.staking, off.mining], [false, true]);
  assert.match(read('../src/features/settings/Settings.svelte'), /preference\('staking', 'Staking rewards'/);
  for (const [code, { labels }] of Object.entries(readPacks())) if (code !== 'en') {
    assert.ok(labels['Staking rewards'], code);
    assert.ok(labels['New staking rewards for the selected wallet'], code);
  }
});

// The 1.x screen (Android) sends each switch's kind to the app, which
// refuses one it doesn't know and passes the rest to the Market server.
test('the 1.x switches, the app and the Market know the same kinds', () => {
  const page = read('../../ui/index.html');
  const kinds = [...page.matchAll(/id="st-n-([a-z]+)"/g)].map(match => match[1]!).sort();
  assert.ok(kinds.includes('staking'));
  const listed = (source: string, pattern: RegExp) => [...source.match(pattern)![1]!.matchAll(/"([a-z]+)"/g)].map(match => match[1]!).sort();
  assert.deepEqual(listed(page, /for \(const kind of \[([^\]]+)\]\) \$\(`st-n-/), kinds);
  assert.deepEqual(listed(read('../../src/lib.rs'), /!\[([^\]]+)\]\.contains\(&kind\.as_str\(\)\)/), kinds);
  assert.deepEqual(listed(read('../../../../crates/market/src/push.rs'), /pub const MUTABLE[^=]+= \[([^\]]+)\]/), kinds);
});
