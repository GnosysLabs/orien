import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readPacks } from '../scripts/packs.ts';
import { glyphLabel, glyphMatches } from '../src/features/crew/glyph-text.ts';
import { crewNotice, grantNames } from '../src/features/crew/notices.ts';
import { messageText } from '../src/services/messages.ts';
import type { Label } from '../src/labels.ts';

const packs = readPacks();
test('only system notices translate, preserving crew names and historical wins', () => {
  for (const { labels } of Object.values(packs)) {
    const t = (key: Label) => labels[key] ?? key;
    const name = 'First Light';
    const message = { id: 1, created: 0, body: 'Mira started the crew “' + name + '”' };
    assert.equal(messageText(message, t), message.body);
    const system = messageText({ ...message, kind: 'system' }, t);
    assert.ok(system.includes(name) && system.includes('Mira'));
    assert.ok(crewNotice('🎉 First Light reached Level 4: 50 seats, and an animated banner', t).includes(t('Animated banner')));
    for (const title of grantNames) {
      const win = '🏆 Goal met: ' + title + '. Up to 50 Rays for eligible members';
      const rendered = crewNotice(win, t);
      assert.equal(rendered, crewNotice(win + ' after the 3-day hold', t));
      assert.ok(rendered.includes(t(title)) && rendered.includes('50') && !rendered.includes('Goal met:'));
    }
  }
});

test('emblem searches accept localized names, accents and original Lucide ids', () => {
  const names = ['moon', 'sunrise', 'orbit', 'heart', 'star', 'sun', 'arrow-up'];
  for (const language of Object.keys(packs)) {
    const name = glyphLabel('sunrise', language);
    if (language !== 'en') assert.notEqual(name, 'Sunrise');
    assert.equal(glyphMatches(names, name, language, 1)[0], 'sunrise');
    assert.equal(glyphMatches(names, 'sunrise', language, 1)[0], 'sunrise');
  }
  assert.deepEqual(glyphMatches(names, 'orbita', 'es', 1), ['orbit']);
  assert.deepEqual(glyphMatches(names, 'coeur', 'fr', 1), ['heart']);
  assert.deepEqual(glyphMatches(names, 'flecha arriba', 'es', 1), ['arrow-up']);
});
