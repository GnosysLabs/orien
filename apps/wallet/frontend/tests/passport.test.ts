import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  achievements, awardByKey, lifeRegister, orienverseRegister, makerRegister, discoveryRegister, stampDay,
} from '../src/features/passport/achievements.ts';

const profile = 'early bughunter streak verified referrer collector team validator holder'.split(' ');
const registers = [
  'words reply snapshot hatch help voice spark together film',
  'local regular legend family builder split rewind checkpoint carnival',
  'poll story curator clock vein seasons knots pennant anniversary',
  'signature exchange dedication circle bottle album globe friends telescope',
].map(row => row.split(' '));
const all = [...profile, ...registers.flat()];
const progress = (awards: Record<string, number | null>) => [
  lifeRegister(awards),
  orienverseRegister({ awards, fedDays: 100, projects: 3, battles: 10, chapters: [10, 10, 10] }),
  makerRegister({ awards, epochs: 24, days: 30, quarters: 4, weeks: 4, goals: 3 }),
  discoveryRegister({ awards, people: 25, countries: 25 }),
];

test('45 distinct stamp keys and no retired app notifications', () => {
  assert.equal(new Set(all).size, 45);
  assert.equal(all.length, 45);
  for (const key of all) {
    const stamp = awardByKey(key);
    assert.equal(stamp?.key, key);
    assert.ok(stamp?.title && stamp.story);
  }
  for (const key of ['arcade', 'premiere', 'unknown']) assert.equal(awardByKey(key), undefined);
  assert.equal(stampDay(Date.UTC(2026, 11, 31, 23, 59) / 1000), '31 DEC 2026');
});

for (const key of all) {
  test('Passport · ' + key, () => {
    const member = { id: 1, name: 'Robin', badges: [key, key], wallet_verified: key === 'verified' };
    assert.deepEqual(achievements(member).map(s => s.key), profile.includes(key) ? [key] : []);
    // Progress alone cannot unlock any stamp. Null confirms a historical grant with no date.
    for (const date of [null, 1798713000]) {
      const books = progress({ [key]: date, arcade: 1, premiere: 1 });
      const awards = books.flatMap(book => book.stamps);
      if (profile.includes(key)) assert.deepEqual(awards, []);
      else {
        assert.equal(awards.length, 1);
        assert.equal(awards[0]?.key, key);
        assert.equal(awards[0]?.earnedAt, date);
        assert.ok(!awards[0]?.hidden);
      }
      books.forEach((book, i) => {
        assert.deepEqual(book.entries.map(e => e.key), registers[i]);
        assert.equal(book.tally, registers[i]!.includes(key) ? '1 / 9' : '0 / 9');
        for (const entry of book.entries) {
          assert.equal(!!entry.hidden, entry.key === 'telescope' && key !== 'telescope');
        }
      });
    }
  });
}

test('a full passport retains the printed order even if badges arrive shuffled', () => {
  const member = { id: 1, name: 'Robin', badges: [...profile].reverse().filter(k => k !== 'verified'), wallet_verified: true };
  assert.deepEqual(achievements(member).map(s => s.key), profile);
  const books = progress(Object.fromEntries(all.map(key => [key, 123])));
  assert.ok(books.every(book => book.tally === '9 / 9'));
  assert.deepEqual(books.flatMap(book => book.stamps.map(s => s.key)), registers.flat());
});

test('Both books use permanent grants over live badges, including removed roles', () => {
  const member = { id: 1, name: 'Robin', badges: ['team'], wallet_verified: true,
    passportPages: { achievements: ['streak', 'collector'], awards: {}, received: [] } };
  assert.deepEqual(achievements(member).map(s => s.key), ['streak', 'collector']);
  assert.deepEqual(achievements(member, []).map(s => s.key), []);
  assert.deepEqual(achievements(member, ['holder']).map(s => s.key), ['holder']);
});

test('All 15 wallet languages have Passport text with matching placeholders', async () => {
  const { passportLabels } = await import('../src/features/passport/labels.ts');
  const { readPacks } = await import('../scripts/packs.ts');
  const packs = readPacks();
  const slots = (text: string) => (text.match(/\{\d+\}/g) ?? []).sort();
  assert.ok(Object.keys(packs).length >= 15);
  for (const [code, pack] of Object.entries(packs)) {
    for (const key of new Set(passportLabels)) {
      const value = code === 'en' ? key : pack.labels[key] ?? '';
      assert.ok(value?.trim(), code + ' · ' + key);
      assert.deepEqual(slots(value), slots(key), code + ' · ' + key);
    }
  }
});
