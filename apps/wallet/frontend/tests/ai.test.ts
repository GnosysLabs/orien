import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { readPacks } from '../scripts/packs.ts';
import type { Act, AiApp, AiState } from '../src/services/ai.ts';
import { aiProblem } from '../src/services/ai.ts';
import { labels, type Label } from '../src/labels.ts';
import { engineText, engineTexts } from '../src/features/exchange/engine.ts';
import { askLines, askTitle, commandLine, configText, didLine, logLine, needsPerson, readLimit, share, split, total, triedLine } from '../src/features/settings/ai.ts';

const known = new Set<string>(labels);
const t = (key: string) => { assert.ok(known.has(key), 'not a label: ' + key); return key; };
const d = {
  t, pack: { name: 'English', labels: {}, behind: '' },
  format: (key: string, ...values: (string | number | undefined)[]) => t(key).replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)] ?? '—')),
  join: (...parts: (string | false | undefined)[]) => parts.filter(Boolean).join(' '),
} as Parameters<typeof logLine>[1];

const acts: Act[] = [
  { kind: 'buy_order', orn: '1,250.5', sol: '5', price: '0.004' }, { kind: 'sell_order', orn: '620', sol: '2.542', price: '0.0041' },
  { kind: 'buy_now', orn: '100', sol: '0.39', price: '0.0039' }, { kind: 'sell_now', orn: '100', sol: '0.38', price: '0.0038' },
  { kind: 'cancel', side: 'buy', orn: '500', price: '0.0037' }, { kind: 'cancel', side: 'sell', orn: '500', price: '0.0041' },
  { kind: 'reprice', side: 'buy', orn: '500', was: '0.0037', price: '0.0038' }, { kind: 'reprice', side: 'sell', orn: '500', was: '0.0041', price: '0.004' },
];

test('everything an AI does has a sentence, with every value in it', () => {
  for (const act of acts) {
    for (const line of [didLine(act, d), triedLine(act, d), askTitle('Claude', act, d)]) {
      assert.ok(line && !line.includes('—') && !/\{\d\}|undefined/.test(line), act.kind + ': ' + line);
    }
    assert.ok(askTitle('Claude', act, d).startsWith('Claude wants to '), act.kind);
  }
  assert.equal(didLine(acts[0]!, d), 'Placed a buy order: 1,250.5 ORN at 0.004 SOL each');
  assert.equal(didLine(acts[3]!, d), 'Sold 100 ORN for 0.38 SOL');
  assert.equal(didLine(acts[5]!, d), 'Cancelled a sell order: 500 ORN at 0.0041 SOL each');
  assert.equal(didLine(acts[7]!, d), 'Changed the price of a sell order from 0.0041 to 0.004 SOL');
});

test('what was not done never reads as if it had been', () => {
  const failed = logLine({ act: acts[0]!, ok: false, why: 'That would go over your limit.' }, d);
  assert.deepEqual(failed, { text: 'Buy 1,250.5 ORN for 5 SOL', why: 'Not done. That would go over your limit.' });
  assert.deepEqual(logLine({ act: acts[7]!, ok: false }, d), { text: 'Change price · 500 ORN · 0.004 SOL', why: 'Not done.' });
  assert.deepEqual(logLine({ act: acts[2]!, ok: true }, d), { text: 'Bought 100 ORN for 0.39 SOL' });
  for (const act of acts) assert.ok(!/placed|sold|bought|cancelled|changed/i.test(triedLine(act, d)), act.kind);
});

test('why something was not done is said in the person’s language, with its amounts', () => {
  const packs = readPacks();
  const de = { ...d, t: (key: string) => packs.de!.labels[key as Label] ?? key, pack: packs.de! } as typeof d;
  const why = (text: string) => logLine({ act: acts[0]!, ok: false, why: text }, de).why;
  assert.equal(why('That would go over your limit of 0.2 SOL in 24 hours.'), 'Nicht ausgeführt. Damit wäre deine Grenze von 0.2 SOL in 24 Stunden überschritten.');
  assert.equal(why('You didn’t allow it.'), 'Nicht ausgeführt. Du hast es nicht zugelassen.');
  // What the Exchange itself says goes the same way, and what nobody knows stays as it came.
  assert.equal(why('Could not find that order.'), 'Nicht ausgeführt. ' + packs.de!.labels['Could not find that order.']);
  assert.equal(why('Something new.'), 'Nicht ausgeführt. Something new.');
});

// Settings shows what connect.rs says when an AI app's settings file couldn't be changed.
test('every reason an app could not be connected is translated', () => {
  const native = readFileSync(new URL('../src-tauri/src/ai/connect.rs', import.meta.url), 'utf8').split('\n#[cfg(test)]')[0]!;
  const said = [...native.matchAll(/(?:ok_or\(|format!\(|: &str = )"([A-Z{](?:[^"\\]|\\.)*?\.(?: \{by_hand\})?)"/g)].map(m => {
    // Rust names its values; a label numbers them, the same one the same way.
    const names: string[] = [];
    return m[1]!.replace(/\\"/g, '"').replace(/\{(\w*)\}/g, (_, name: string) => {
      if (!names.includes(name)) names.push(name);
      return `{${names.indexOf(name)}}`;
    });
  });
  assert.ok(said.length >= 8, String(said.length));
  const texts = new Set<string>(engineTexts);
  for (const sentence of said) assert.ok(texts.has(sentence), 'not in engineTexts: ' + sentence);
  const de = { pack: readPacks().de! };
  const problem = "Orien couldn't read Claude's settings file, so nothing was changed. Use the line under Another app instead.";
  assert.equal(aiProblem(problem, text => engineText(text, de)),
    'Orien konnte die Einstellungsdatei von Claude nicht lesen, deshalb wurde nichts geändert. Verwende stattdessen die Zeile unter „Eine andere App“.');
});

test('the question shows an order’s amount, price and total', () => {
  assert.deepEqual(askLines(acts[0]!).map(line => [line.label, line.value]), [['Amount', '1,250.5 ORN'], ['Price per ORN', '0.004 SOL'], ['Total', '5 SOL']]);
  assert.deepEqual(askLines(acts[7]!).map(line => [line.label, line.value]), [['Amount', '500 ORN'], ['Price now', '0.0041 SOL'], ['New price', '0.004 SOL'], ['Total', '2 SOL']]);
  // One that trades at once: the price and the sum are the worst it can come to, and say so.
  assert.deepEqual(askLines(acts[2]!).map(line => [line.label, line.value]), [['Amount', '100 ORN'], ['Highest price per ORN', '0.0039 SOL'], ['You pay at most', '0.39 SOL']]);
  assert.deepEqual(askLines(acts[3]!).map(line => [line.label, line.value]), [['Amount', '100 ORN'], ['Lowest price per ORN', '0.0038 SOL'], ['You get at least', '0.38 SOL']]);
  for (const act of acts) for (const line of askLines(act)) t(line.label);
  assert.equal(total({ kind: 'cancel', orn: '1,000', price: '0.0035' }), '3.5');
  assert.equal(total({ kind: 'cancel', orn: '1,000' }), undefined);
});

test('limits: a decimal comma is never read as ten times more', () => {
  const units = (text: string) => { const n = readLimit(text); return n === null ? null : Number(n) / 1e9; };
  assert.equal(units('0.2'), 0.2);
  assert.equal(units('0,2'), 0.2);
  assert.equal(units('0,200'), 0.2);
  assert.equal(units('1,5'), 1.5);
  assert.equal(units('1,000'), 1000);
  assert.equal(units('12,345.5'), 12345.5);
  assert.equal(units(' 1000 '), 1000);
  assert.equal(units('0'), 0);
  for (const bad of ['', 'abc', '1,2,3', '1.2,3', '-1', ',']) assert.equal(units(bad), null, bad);
  assert.equal(share('0.05', '0.2'), 0.25);
  assert.equal(share('1,200', '1,000'), 1);
  assert.equal(share('0', '0'), 0);
});

const state: AiState = {
  available: true, running: true, needsApproval: false, trade: 'ask', solDay: '0.2', ornDay: '1,000', solUsed: '0', ornUsed: '0',
  wallet: { name: 'Main wallet', address: 'a' }, apps: [], line: { command: '/Applications/Orien Wallet.app/orien-wallet', args: ['--mcp', 'other'] }, log: [],
};

test('the approval wait is said only when more is being allowed', () => {
  const next = { trade: state.trade, solDay: '0.2', ornDay: '1000' };
  assert.equal(needsPerson(state, next), false);
  assert.equal(needsPerson(state, { ...next, trade: 'on' }), true);
  assert.equal(needsPerson(state, { ...next, solDay: '0.3' }), true);
  assert.equal(needsPerson(state, { ...next, ornDay: '900' }), false);
  assert.equal(needsPerson(state, { ...next, trade: 'off', solDay: '9' }), false);
  assert.equal(needsPerson({ ...state, trade: 'off' }, next), true);
  assert.equal(needsPerson({ ...state, trade: 'on' }, next), false);
  assert.equal(needsPerson({ ...state, needsApproval: true }, next), true);
});

test('apps this computer has are told from the ones it lacks', () => {
  const app = (id: string, found: boolean, connected = false): AiApp => ({ id, name: id, found, connected, lastSeen: null });
  const { here, missing, other } = split([app('a', false), app('b', true), app('c', false, true), app('d', true)]);
  assert.deepEqual([here.map(x => x.id), missing.map(x => x.id), other], [['b', 'c', 'd'], ['a'], undefined]);
  // The one set up by hand has its own place, and only while it is connected.
  const by = split([app('other', false, true), app('b', true)]);
  assert.deepEqual([by.here.map(x => x.id), by.missing, by.other?.id], [['b'], [], 'other']);
  assert.deepEqual(split([app('other', false)]), { here: [], missing: [], other: undefined });
});

test('the line for another app survives a space in the path, and its settings are JSON', () => {
  assert.equal(commandLine(state.line), '"/Applications/Orien Wallet.app/orien-wallet" --mcp other');
  const line = { command: 'C:\\Program Files\\Orien Wallet\\orien-wallet.exe', args: ['--mcp', 'other'] };
  assert.deepEqual(JSON.parse(configText(line)), { mcpServers: { orien: line } });
});

test('a change of mind says nothing; everything else says why', () => {
  const tr = (text: string) => text;
  assert.equal(aiProblem('cancelled', tr), '');
  assert.equal(aiProblem('locked', tr), 'Unlock your wallet to continue.');
  assert.equal(aiProblem('Claude’s settings file can’t be read.', tr), 'Claude’s settings file can’t be read.');
  assert.equal(aiProblem('Command ai_request not found', tr), 'Open the latest Wallet 2.0 desktop build to use these settings.');
  assert.equal(aiProblem(undefined, tr), 'That didn’t work. Try again.');
  for (const text of ['Unlock your wallet to continue.', 'Open the latest Wallet 2.0 desktop build to use these settings.', 'That didn’t work. Try again.']) assert.ok(known.has(text));
});
