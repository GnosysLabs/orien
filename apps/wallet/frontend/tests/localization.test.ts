import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { parse } from 'svelte/compiler';
import { readPacks } from '../scripts/packs.ts';
import { labels } from '../src/labels.ts';
import { pending } from '../src/labels-pending.ts';
import { achievementLabels } from '../src/features/passport/achievements.ts';
import { colours, pictures, shapes } from '../src/features/passport/personal.ts';
import { marketMessage, marketTemplates } from '../src/features/pets/copy.ts';
import { byId, lookWords, signDates } from '../src/features/looks/looks.ts';
import { checkText, stakingMessage, stakingTime } from '../src/features/staking/copy.ts';
import { sendMessage } from '../src/features/send/copy.ts';
import { callDetails, say } from '../src/features/walletconnect/copy.ts';
import type { Display } from '../src/preferences.svelte.ts';

// The pack validator can't see a label that never went through t() at all.
test('wallet forms, staking, gift cards, the exchange, the Rays shop, nesting, houses, Passport and the Arena have no untranslated static copy', () => {
  const literals = new Set(['ORN', 'SOL', 'ORN/SOL', 'ORN / SOL', 'Telegram', 'X', 'Discord', 'https://', '7-orbit-lantern', 'Rays', 'Orien Rays', 'Aa', 'v', '→ v',
    // WalletConnect: its names, and the copyright line of its license.
    'WalletConnect', 'WalletConnect Pay', 'Portions © 2025 Reown, Inc. All Rights Reserved']);
  for (const name of [
    'settings/ConnectAi', 'settings/LinkDevice', 'settings/ProfileEditor', 'settings/Featured', 'settings/Wallets', 'settings/AddWallet',
    'staking/Staking', 'staking/Card', 'staking/Sheet', 'staking/Own', 'messages/Envelope', 'messages/Wheel', 'messages/Wins',
    'exchange/Exchange', 'exchange/Chart', 'exchange/OrderBook', 'exchange/Ticket', 'exchange/Trades', 'exchange/Orders',
    'exchange/Detail', 'exchange/Others', 'exchange/OfferCard', 'exchange/ShareOffer', 'exchange/TradesGoal',
    'community/Shop', 'community/Rays', 'community/Spotlight', 'looks/Sample',
    'collectables/Collectables', 'collectables/Clip', 'collectables/Viewer', 'collectables/Details', 'community/Pieces', 'pets/NestingPage', 'pets/TwinAsk', 'battle/Arena', 'battle/Adventure', 'orienverse/House',
    'orientube/OrienTube', 'orientube/Comments', 'orientube/CommentComposer', 'orientube/Creator', 'orientube/Maker', 'orientube/Follow', 'orientube/VideoCard',
    'passport/Passport', 'passport/Cover', 'passport/IdentityPage', 'passport/ExchangeRecord',
    'passport/StampRegister', 'passport/StampCreator', 'passport/StampInbox', 'passport/StampExchange', 'passport/StampAlerts',
    'apps/Apps', 'apps/Library', 'apps/AppCard',
    'walletconnect/Connections', 'walletconnect/WalletConnect', 'walletconnect/Pay',
  ]) {
    const source = readFileSync(new URL('../src/features/' + name + '.svelte', import.meta.url), 'utf8');
    function visit(node: unknown) {
      if (!node || typeof node !== 'object') return;
      if ('type' in node && node.type === 'StyleDirective') return;
      if ('type' in node && node.type === 'Attribute' && 'name' in node
        && !['label', 'aria-label', 'title', 'placeholder'].includes(String(node.name))) return;
      if ('type' in node && node.type === 'Text' && 'data' in node) {
        const text = String(node.data).trim();
        if (name.startsWith('passport/') && ['ID', 'I', 'Orien Network', '· Orien Network'].includes(text)) return;
        if (/[a-z]/i.test(text)) assert.ok(literals.has(text), name + ' — ' + text);
      } else Object.values(node).forEach(visit);
    }
    visit(parse(source, { modern: true }).fragment);
  }
});

test('Passport translates the 45 achievement titles and rules and every personal stamp option', () => {
  assert.equal(achievementLabels.length, 45 * 2);
  for (const [code, pack] of Object.entries(readPacks())) {
    if (code === 'en') continue;
    for (const key of [...achievementLabels, ...colours, ...pictures, ...shapes]) {
      assert.ok(pack.labels[key]?.trim(), code + ' — ' + key);
    }
  }
});

test('staking time and native warnings keep the values in each language', () => {
  for (const [code, pack] of Object.entries(readPacks())) {
    const t: Display['t'] = key => pack.labels[key] ?? key;
    const format: Display['format'] = (key, ...values) => t(key).replace(/\{(\d+)\}/g, (_, i) => String(values[i]));
    const time = stakingTime(t, format);
    assert.equal(time.when(1), t('in about an hour'));
    assert.equal(time.long(48), format('About {0} days', 2));
    const warning = 'Only 14,225 ORN fits.';
    const rendered = stakingMessage(warning, t, format);
    assert.ok(rendered.includes('14,225'));
    if (code !== 'en') assert.notEqual(rendered, warning);
    const late = checkText({ label: 'Missed {0} of its last {1} checkpoints.', values: ['11', '24'] }, t, format);
    assert.ok(late.includes('11') && late.includes('24'));
    if (code !== 'en') assert.notEqual(late, 'Missed 11 of its last 24 checkpoints.');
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

test('a SOL send that is sure to fail says why in each language, on computers and phones', () => {
  const rust = readFileSync(new URL('../../src/solana_send/transfer.rs', import.meta.url), 'utf8').replaceAll('{TOO_LITTLE_LEFT}', 'This leaves too little SOL in your wallet.');
  for (const [said, source] of [
    ['This leaves too little SOL in your wallet. Press Max to send it all, or send 1.06821767 SOL or less.', 'Press Max to send it all, or send {} SOL or less.'],
    ['This leaves too little SOL in your wallet. Press Max to send it all.', 'Press Max to send it all.")'],
    ['That wallet is empty. Send it at least 0.00089088 SOL.', 'That wallet is empty. Send it at least {} SOL.'],
  ] as const) {
    assert.ok(rust.includes(source), source);
    const amount = /\d+\.\d+/.exec(said)?.[0] ?? '';
    for (const [code, pack] of Object.entries(readPacks())) {
      const t: Display['t'] = key => pack.labels[key] ?? key;
      const format: Display['format'] = (key, ...values) => t(key).replace(/\{(\d+)\}/g, (_, i) => String(values[i]));
      const shown = sendMessage(said, t, format);
      assert.ok(shown.includes(amount), code);
      if (code === 'en') { assert.equal(shown, said); continue; }
      assert.notEqual(shown, said, code);
      const phone = JSON.parse(readFileSync(new URL(`../../ui/lang/${code}.json`, import.meta.url), 'utf8'));
      const pattern = phone._patterns.find(([source]: string[]) => new RegExp(source!).test(said));
      assert.equal(phone[said] ?? pattern[1].replace('{0}', amount), shown, code);
    }
  }
  assert.equal(sendMessage('Enter a Solana wallet address.', k => k, k => k), 'Enter a Solana wallet address.');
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

// Nesting, extra houses and the Carnival Arena go straight to Orien Network (market_call), which
// refuses and explains in its own English. The app says those words again in the person's
// language (features/pets/copy.ts), so each sentence must be a label, and one that carries a
// value must also be a template the app can match.
test('every sentence the Market gives about nesting, extra houses, Passport and the Arena is translated', () => {
  const read = (file: string) => readFileSync(new URL('../../../../crates/market/src/' + file, import.meta.url), 'utf8')
    .split('\n#[cfg(test)]')[0]!;
  const house = read('pets/house.rs');
  const buying = house.slice(house.indexOf('fn buy_house'), house.indexOf('\n    }\n', house.indexOf('fn buy_house')));
  const text = '"((?:[^"\\\\]|\\\\.)*)"';
  const last = (code: string) => [...code.matchAll(new RegExp(text, 'g'))].at(-1)?.[1];
  const said = [...new Set([read('pets/nesting.rs'), buying, read('battle/arena.rs')].flatMap(code => [
    ...[...code.matchAll(/ensure!\(([\s\S]*?)\);/g)].map(m => last(m[1]!)),
    ...[...code.matchAll(new RegExp('bail!\\(\\s*' + text, 'g'))].map(m => m[1]),
    ...[...code.matchAll(new RegExp('\\.context\\(\\s*' + text + '\\s*\\)', 'g'))].map(m => m[1]),
    ...[...code.matchAll(new RegExp('Block::\\w+ => (?:format!\\()?' + text, 'g'))].map(m => m[1]),
    // A sentence kept as a constant: const NOT_YOURSELF: &str = "You cannot challenge yourself.";
    ...[...code.matchAll(/const \w+: &str = "([A-Z](?:[^"\\]|\\.)*[.!?])";/g)].map(m => m[1]),
  ]).filter((s): s is string => !!s).map(s => {
    // Rust names its values ({fed_days}); a label numbers them in the same order.
    let n = 0;
    return s.replace(/\\"/g, '"').replace(/\{[A-Za-z_]*\}/g, () => `{${n++}}`);
  }).filter(s => s.includes(' ') && /[a-z]/i.test(s.replace(/\{\d+\}/g, ''))))];
  assert.ok(said.length >= 30, String(said.length));
  // Until its translations are in, a new sentence waits in labels-pending.ts.
  const known = new Set<string>([...labels, ...pending]);
  for (const sentence of said) {
    // The Arena page says this one in its own words.
    if (sentence === 'sign in required') { assert.ok(known.has('Sign in to Orien first, then try again.')); continue; }
    // Internal 500 errors (Failure::Broken) are never shown verbatim to players.
    if (sentence === 'Arena clock moved behind the current season.' || sentence === 'Arena battle did not reach an outcome.') continue;
    assert.ok(known.has(sentence), 'not a label: ' + sentence);
    if (/\{\d+\}/.test(sentence)) assert.ok((marketTemplates as string[]).includes(sentence), 'not a template the app matches: ' + sentence);
  }
  // A sentence with a value keeps the value, an unknown one is shown as it came.
  const t: Display['t'] = key => key;
  const format: Display['format'] = (key, ...values) => t(key).replace(/\{(\d+)\}/g, (_, i) => '<' + String(values[i]) + '>');
  assert.equal(marketMessage('Needs 7 fed days (3 so far)', t, format), 'Needs <7> fed days (<3> so far)');
  assert.equal(marketMessage('Not enough ready Rays. You need 45 Rays to nest.', t, format), 'Not enough ready Rays. You need <45> Rays to nest.');
  assert.equal(marketMessage('You already have the maximum of 4 houses.', t, format), 'You already have the maximum of <4> houses.');
  assert.equal(marketMessage('Feed it today first', key => key === 'Feed it today first' ? 'translated' : key, format), 'translated');
  assert.equal(marketMessage('Market returned HTTP 502', t, format), 'Market returned HTTP 502');
});

// A key in labels-pending.ts shows its English in every language. scripts/packs.ts cannot check it,
// so this does: nothing ships while copy is still waiting for its translations.
test('no copy is still waiting for its translations', () => {
  assert.equal(pending.length, 0, pending.length + ' keys in src/labels-pending.ts have no translations yet: '
    + 'add each to the 14 packs in src/locales, then move them into labels in src/labels.ts');
  const listed = new Set<string>(labels);
  for (const key of pending) assert.ok(!listed.has(key), 'in both labels and pending: ' + key);
});

// The Market explains a refused video or comment in its own English, and the
// uploader its own troubles. OrienTube shows them translated.
test('every reason OrienTube gives is translated', () => {
  const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8').split('mod tests')[0]!;
  const server = read('../../../../crates/market/src/orientube.rs') + read('../../../../crates/market/src/orientube/comments.rs');
  const reasons = [...server.matchAll(/Failure::(?:Refused|Forbidden)\(\s*"([^"]+)"/g)].map(m => m[1]!);
  assert.ok(reasons.length >= 10, String(reasons.length));
  const known = new Set<string>(labels);
  for (const reason of reasons) assert.ok(known.has(reason), 'not a label: ' + reason);
});

// The wallet's own code speaks English to WalletConnect's screens (features/walletconnect/copy.ts).
test('everything WalletConnect says is translated: refusals, notices and decoded contract calls', () => {
  const read = (file: string) => readFileSync(new URL('../' + file, import.meta.url), 'utf8').split('\n#[cfg(test)]')[0]!;
  const known = new Set<string>(labels);
  const web = ['WalletConnect.svelte', 'Pay.svelte', 'pay.ts', 'protocol.ts'].map(f => read('src/features/walletconnect/' + f)).join('\n');
  const said = [
    ...[...web.matchAll(/(?:throw|note =|status =|error =|unsupported =|expired =|warning =) '([^']+)'/g)].map(m => m[1]!.trim()),
    ...['dapp.rs'].flatMap(f => [...read('../src/chains/evm/' + f).matchAll(/: &str = "([^"]+)"|^\s+"([A-Z][^"\\{}]+\.)"$/gm)].map(m => m[1] ?? m[2]!)),
    ...['orien.rs', 'orien/link.rs', 'orien/payment.rs'].flatMap(f => [...read('../src/chains/' + f).matchAll(/"([A-Z][^"\\{}]+\.)"/g)].map(m => m[1]!)),
  ];
  assert.ok(said.length > 60, String(said.length));
  for (const sentence of said) assert.ok(known.has(sentence), 'not a label: ' + sentence);
  const a = '0x' + 'a1'.repeat(20);
  const calls = [
    `Send 1.5 ETH to\n${a}`,
    `Approve spender\n${a}\nAllowance or NFT ID\nUNLIMITED\nThis may allow future transfers without another prompt.`,
    `Transfer 500 raw units to\n${a}`, `Transfer from ${a}\nTo ${a}\nRaw amount or NFT ID 7`,
    `Approve ALL assets in this collection for operator\n${a}`, `Revoke approval for ALL assets in this collection for operator\n${a}`,
    'Deposit native currency', 'Withdraw 9 raw units',
    `Exact input swap\nFrom ${a}\nTo ${a}\nPool fee 500\nRecipient ${a}\nInput 5 raw units\nMinimum output 4 raw units\nPrice limit 0\nDeadline 99`,
    `Route\n${a}\n→ ${a}\n\nContract\n${a}\nNative value 0 ETH\nSelector 0x095ea7b3\nCheck the contract address. Decoding cannot guarantee what it will do.`,
  ];
  for (const [code, pack] of Object.entries(readPacks())) {
    const words = { tr: (text: string) => pack.labels[text as keyof typeof pack.labels] ?? text,
      format: ((key: string, ...values: unknown[]) => words.tr(key).replace(/\{(\d+)\}/g, (_, i) => String(values[i]))) as Display['format'] };
    for (const call of calls) {
      const shown = callDetails(call, words);
      if (code === 'en') { assert.equal(shown, call); continue; }
      const values = (text: string) => (text.match(/0x\w+|\d+(?:\.\d+)?/g) ?? []).sort();
      assert.deepEqual(values(shown), values(call), code);
      shown.split('\n').forEach((line, i) => {
        // One word can be the same in both languages: Route, Contract, Selector.
        if (/[a-z]+ [a-z]+/i.test(call.split('\n')[i]!.replace(/0x\w+|ETH/g, ''))) assert.notEqual(line, call.split('\n')[i], `${code}: ${line}`);
      });
    }
    const lost = 'Broadcast not confirmed. Check Activity before trying again. 0xab12';
    assert.ok(say(lost, words).endsWith(' 0xab12'));
    if (code !== 'en') assert.notEqual(say(lost, words), lost);
    assert.equal(say('Something new', words), 'Something new');
  }
});
