import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { readPacks } from '../scripts/packs.ts';
import { engineText, engineTexts } from '../src/features/exchange/engine.ts';
import { sampleCommunity } from '../src/preview/community.ts';
import { sampleSettings } from '../src/preview/settings.ts';
import { stakingGroups, stoppedLabel } from '../src/services/staking.ts';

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

// Said by the app itself (alerts/stops.rs), so each must be among the templates the window translates for it.
test('a stopped validator is told in the same words by the bell and the alert, in every language', () => {
  const said = [...read('../src-tauri/src/alerts/stops.rs').split('#[cfg(test)]')[0]!
    .matchAll(/"([^"]+Unstake it to stake elsewhere\.)"/g)].map(match => match[1]!.replace('{name}', '{0}')).sort();
  const bell = (['left', 'down'] as const).flatMap(why => [stoppedLabel(why, true), stoppedLabel(why, false)]).sort();
  assert.equal(said.length, 4);
  assert.deepEqual(said, bell);
  for (const label of bell) assert.ok((engineTexts as readonly string[]).includes(label), label);
  for (const [code, pack] of Object.entries(readPacks())) if (code !== 'en') for (const label of bell) {
    const shown = engineText(label.replace('{0}', 'Harbor Stake'), { pack } as Parameters<typeof engineText>[1]);
    assert.equal(shown, pack.labels[label]!.replace('{0}', 'Harbor Stake'), code);
    assert.notEqual(shown, label.replace('{0}', 'Harbor Stake'), code);
  }
});

test('the wallet asks for stopped validators in the bell, and the preview shows both kinds', async () => {
  assert.match(read('../src-tauri/src/community.rs'), /"notices\?[^"]*&stakes=1"/);
  const { notices } = await sampleCommunity(() => 0).request(1, { kind: 'notices' });
  assert.deepEqual(notices.filter(n => n.kind === 'validator').map(n => n.why), ['left', 'down']);
});

// Once an operator unstakes everything, neither the network nor Orien Network lists its validator any more.
test('a validator nobody lists any more stays on the Staking page while ORN is behind it', () => {
  const now = { address: 'me', behind: [{ validator: 'gone', amount: '5', plain: '5', fresh: null }] };
  assert.deepEqual(stakingGroups(now, 'me', []), { accounts: ['gone'], unavailable: [] });
  const page = read('../src/features/staking/Staking.svelte');
  // Its Unstake asks only for this wallet's own stake, never for the validator's place in a list. Those must be from this visit (`live`).
  assert.match(page, /disabled=\{!live \|\| !held\} onclick=\{\(\) => ask = \{ action: 'unstake', validator: account \}\}/);
});
