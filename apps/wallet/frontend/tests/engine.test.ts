import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readPacks } from '../scripts/packs.ts';
import { engineText, engineTexts, engineTranslations } from '../src/features/exchange/engine.ts';
import type { Display } from '../src/preferences.svelte.ts';

const packs = readPacks();
const shown = (code: string) => ({ pack: packs[code]! }) as Display;

test('every pack translates every engine text', () => {
  for (const [code, pack] of Object.entries(packs)) {
    if (code === 'en') continue;
    for (const text of engineTexts) assert.ok(pack.labels[text], `${code}: ${text}`);
  }
});

test('engine text is translated exactly, by template, or left as it came', () => {
  const de = shown('de');
  // Exact.
  assert.equal(engineText('Approval cancelled.', de), 'Freigabe abgebrochen.');
  // A template with its numbers put back.
  assert.equal(engineText('Paid: 0.125 SOL is on its way to your SOL address.', de), 'Bezahlt: 0.125 SOL sind unterwegs zu deiner SOL-Adresse.');
  assert.equal(engineText('Bought 1,250.5 ORN for 0.625 SOL. They\'re in your wallet.', de), '1,250.5 ORN für 0.625 SOL gekauft. Sie sind in deiner Wallet.');
  // A reason inside a template is itself translated.
  assert.equal(engineText('Stopped: the SOL did not arrive in time; your ORN came back.', de), 'Gestoppt: das SOL kam nicht rechtzeitig an; deine ORN kamen zurück.');
  assert.equal(engineText('order expired; SOL returned to your wallet', de), 'Order abgelaufen; SOL an deine Wallet zurückgegeben');
  // Capitalised and closed with a full stop, as the alerts say it.
  assert.equal(engineText('Your buy order stopped. Order expired; SOL returned to your wallet.', de),
    'Deine Kauforder wurde gestoppt. Order abgelaufen; SOL an deine Wallet zurückgegeben.');
  // Two sentences around a price, and an apostrophe.
  assert.equal(engineText('A buyer is paying 0.42 SOL. It arrives by itself, also with this app closed.', de),
    'Ein Käufer bezahlt 0.42 SOL. Sie kommen von selbst an, auch wenn diese App geschlossen ist.');
  assert.equal(engineText("This wallet has 1,000 ORN free. The most it can list is 999.99 ORN: the rest covers the network's fees.", de),
    'Diese Wallet hat 1,000 ORN frei. Höchstens 999.99 ORN können angeboten werden: Der Rest deckt die Netzwerkgebühren.');
  // Unknown text, and English, stay as they came.
  assert.equal(engineText('Could not reach Solana: timed out', shown('en')), 'Could not reach Solana: timed out');
  assert.equal(engineText('Something only the network says.', de), 'Something only the network says.');
  assert.equal(engineText(null, de), '');
  // The alerts get every template.
  assert.equal(Object.keys(engineTranslations(de)).length, engineTexts.length);
});
