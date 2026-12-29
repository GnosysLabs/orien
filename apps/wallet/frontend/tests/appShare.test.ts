import test from 'node:test';
import assert from 'node:assert/strict';
import { captionOf } from '../src/features/collectables/share.ts';
import { appLine, appLink, describe, findApp, marketApps, sharedApp, type AppSource } from '../src/features/apps/share.ts';
import type { Listing } from '../src/services/apps.ts';

const url = appLink('voxel-racer');
const line = appLine('Voxel  Racer');

test('a shared app is its link, with the words for older wallets taken out', () => {
  assert.equal(line, 'Voxel Racer, an app in Orien Wallet');
  assert.deepEqual(sharedApp(['Try this', line, url].join('\n')), { app: 'voxel-racer', url, line: true, caption: 'Try this' });
  assert.deepEqual(sharedApp(line + '\n' + url), { app: 'voxel-racer', url, line: true, caption: '' });
  assert.deepEqual(sharedApp(url), { app: 'voxel-racer', url, line: false, caption: '' });
  const body = ['Try this', line, url].join('\n');
  assert.equal(captionOf(sharedApp(body), ['Probier das', 'Voxel Racer, eine App in Orien Wallet', url].join('\n')), 'Probier das');
});

test('only an exact app link on the last line counts', () => {
  for (const body of [undefined, null, '', line, url + '\nthanks', 'See ' + url, url + ' ', url + '&x=1', url + '#top', url + '/', url + '-',
    url.replace('https:', 'http:'), url.replace('orien.network', 'orien.network.evil.io'), appLink('Voxel'), appLink('ab'), appLink('a'.repeat(41)),
    appLink('../x'), appLink('game_dev')]) assert.equal(sharedApp(body), undefined, String(body));
});

test('cards share one read of Discover, and a failed read is tried again', async () => {
  const app = { id: 'voxel-racer', name: 'Voxel Racer', description: 'Race.' } as Listing;
  let reads = 0, asked = 0;
  const source: AppSource = { artwork: async path => path,
    discover: async () => { if (++reads === 1) throw 'unavailable'; return [app]; },
    words: async (_, ids) => { asked++; return { descriptions: { [ids[0]!]: 'Fahr.' }, about: {} }; } };
  await assert.rejects(findApp(source, 'voxel-racer'));
  assert.deepEqual(await Promise.all([findApp(source, 'voxel-racer'), findApp(source, 'voxel-racer'), findApp(source, 'missing')]), [app, app, undefined]);
  assert.equal(reads, 2);
  assert.deepEqual(await Promise.all([describe(source, 'de', app), describe(source, 'de', app)]), ['Fahr.', 'Fahr.']);
  assert.equal(asked, 1);
  await assert.rejects(marketApps(async () => ({})).discover());
});
