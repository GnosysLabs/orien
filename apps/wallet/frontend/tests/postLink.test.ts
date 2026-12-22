import test from 'node:test';
import assert from 'node:assert/strict';
import { captionOf } from '../src/features/collectables/share.ts';
import { linkedPost, postLine, postLink } from '../src/features/community/postLink.ts';

const url = postLink(64);
const said = (body: string, kind = 'post') => postLine({ kind, body, author: { id: 2, name: 'alex' } } as Parameters<typeof postLine>[0]);

test('a post sent in a direct message is its link, with the words for older apps taken out', () => {
  const line = said('Good morning\nminers');
  assert.equal(line, 'A post on Orien by alex: “Good morning miners”');
  assert.deepEqual(linkedPost(['Look at this', line, url].join('\n')), { post: 64, url, line: true, caption: 'Look at this' });
  assert.deepEqual(linkedPost(url), { post: 64, url, line: false, caption: '' });
  // Words the person typed themselves stay.
  assert.equal(linkedPost('A post on Orien I liked\n' + url)?.caption, 'A post on Orien I liked');
  const body = ['Schau\nmal', line, url].join('\n');
  assert.equal(captionOf(linkedPost(body), body), 'Schau\nmal');
});

test('every line made for older apps is recognised, and never carries a link of the post’s own', () => {
  for (const body of ['', 'https://youtu.be/abcdefghijk', 'She said “hi”\n\nand left', '🎉'.repeat(400), 'a\u2028b', 'x https://orien.network/c/crew?i=12345678 y']) {
    const line = said(body);
    assert(!/https?:/.test(line), line);
    assert(line.length < 260);
    assert.deepEqual(linkedPost(line + '\n' + url), { post: 64, url, line: true, caption: '' }, line);
  }
  assert.equal(said('', 'post'), 'A post on Orien by alex');
  assert.equal(said('anything', 'milestone'), 'A post on Orien');
});

test('only an exact post link on the last line counts', () => {
  for (const body of [undefined, null, '', url + '\nthanks', 'See ' + url, url + ' ', url + '&x=1', url + '/', url.replace('https:', 'http:'),
    url.replace('orien.network', 'orien.network.evil.io'), url.replace('64', '0'), url.replace('64', '064'), url.replace('64', '1234567890123')])
    assert.equal(linkedPost(body), undefined, String(body));
});
