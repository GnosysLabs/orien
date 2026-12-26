import assert from 'node:assert/strict';
import test from 'node:test';
import type { ProposalTypes, Verify } from '@walletconnect/types';
import { callParts } from '../src/features/walletconnect/copy.ts';
import { amount, formUrl, payLink, paymentCall, paymentNetwork, readCode, solanaPaymentCall } from '../src/features/walletconnect/pay.ts';
import { authorized, namespaces, pairing, requestsEvm, requestsOrien, requestsSolana, sessionChains, sessionMatches, site, solanaChain, solanaResult, switchTarget } from '../src/features/walletconnect/protocol.ts';

test('Only WalletConnect v2 codes can start a session', () => {
  const uri = 'wc:' + 'a'.repeat(64) + '@2?relay-protocol=irn&symKey=' + 'b'.repeat(64);
  assert.equal(pairing(uri), uri);
  assert.equal(pairing('orienwallet://wc?uri=' + encodeURIComponent(uri)), uri);
  for (const input of ['123456', 'orien:payment', uri + '&expiryTimestamp=1', uri + '&symKey=duplicate',
    uri + '&relay-url=https://example.org', uri.replace('@2','@1')]) assert.throws(() => pairing(input));
});

test('Verify mismatches and flagged sites are blocked', () => {
  const verified: Verify.Context['verified'] = { origin: 'https://app.example', validation:'VALID', verifyUrl:'' };
  assert.equal(site(verified.origin, {verified}).verified, true);
  assert.equal(site(verified.origin).verified, false);
  assert.throws(() => site('https://other.example', {verified}));
  assert.throws(() => site(verified.origin, {verified:{...verified, isScam:true}}));
  assert.throws(() => site('https://app.example@other.example'));
});

test('A signing permission applies only to the approved account, method and chain', () => {
  const address = '0x' + 'a'.repeat(40);
  const session = {expiry: Date.now()/1000+90, namespaces: {eip155:{
    accounts:['eip155:1:'+address],methods:['personal_sign'],events:[]
  }}};
  authorized(session, address, 'eip155:1', 'personal_sign');
  assert.throws(() => authorized(session, address, 'eip155:10', 'personal_sign'));
  assert.throws(() => authorized(session, 'other', 'eip155:1', 'personal_sign'));
  assert.throws(() => authorized(session, address, 'eip155:1', 'eth_sendTransaction'));
  assert.throws(() => authorized({...session,expiry:0}, address, 'eip155:1', 'personal_sign'));
  const networks = [{chain:8453,name:'Base',units:['ETH']}];
  assert.equal(switchTarget([{chainId:'0x2105'}], networks).chain,8453);
  assert.throws(() => switchTarget([{chainId:'0x1'}], networks));
});

test('Pay links are normalized without forwarding pairing secrets or foreign origins', () => {
  const link = 'https://pay.walletconnect.com/?pid=pay_example';
  assert.equal(payLink(link), link);
  assert.equal(payLink('pay_example'), link);
  assert.equal(payLink('orienwallet://wc?uri=' + encodeURIComponent(link)), link);
  assert.equal(payLink('wc:topic@2?pay=pay_example&symKey=private'), link);
  assert.equal(payLink('wc:topic@2?symKey=private'), undefined);
  assert.throws(() => payLink('https://pay.walletconnect.com.example.org/?pid=pay_example'));
  assert.throws(() => formUrl('https://pay.walletconnect.com@other.example/'));
  assert.equal(formUrl('https://pay.walletconnect.com/form'), 'https://pay.walletconnect.com/form');
});

test('Pay and Connect app both take either kind of code', () => {
  const uri = 'wc:' + 'a'.repeat(64) + '@2?relay-protocol=irn&symKey=' + 'b'.repeat(64);
  const fresh = 'wc:' + 'a'.repeat(64) + '@2?expiryTimestamp=' + (Math.floor(Date.now()/1000) + 300) + '&relay-protocol=irn&symKey=' + 'b'.repeat(64);
  const link = 'https://pay.walletconnect.com/?pid=pay_example';
  for (const payOnly of [true, false]) {
    assert.deepEqual(readCode(uri, payOnly), { pair: uri });
    assert.deepEqual(readCode(' ' + fresh + '\n', payOnly), { pair: fresh });
    assert.deepEqual(readCode('orienwallet://wc?uri=' + encodeURIComponent(uri), payOnly), { pair: uri });
    assert.deepEqual(readCode(link, payOnly), { pay: link });
    assert.deepEqual(readCode('wc:topic@2?pay=pay_example&symKey=private', payOnly), { pay: link });
    // Nothing looser gets in through Pay: expired, altered, v1 and foreign links are still refused.
    for (const bad of ['', 'hello', 'https://example.org/?pid=pay_example', 'orienwallet://wc', uri + '&expiryTimestamp=1',
      uri + '&relay-url=https://example.org', uri.replace('@2', '@1'), 'wc:topic@2?symKey=private'])
      assert.throws(() => readCode(bad, payOnly));
  }
  assert.throws(() => readCode('0x' + 'a'.repeat(40), true), /^Scan or paste a WalletConnect Pay link\.$/);
});

test('Pay preserves exact amounts and restricts each step to the chosen network and account', () => {
  const display = {assetSymbol:'USDC', assetName:'USD Coin', decimals:6};
  assert.equal(amount({value:'12500000000000000001', display, unit:'token'}), '12500000000000.000001 USDC');
  const account = '0x' + 'a'.repeat(40);
  const action = { chainId:'eip155:8453', method:'eth_signTypedData_v4', params:JSON.stringify([account,{}]) };
  assert.equal(paymentCall(action,8453,account).origin, 'https://pay.walletconnect.com');
  assert.throws(() => paymentCall(action,1,account));
  assert.throws(() => paymentCall(action,8453,'0x' + 'b'.repeat(40)));
  assert.throws(() => paymentCall({...action,method:'eth_sign'},8453,account));
  assert.throws(() => paymentCall({...action,method:'eth_sendTransaction',params:'[{}]'},8453,account));
});

const sol = 'H8sMJSCQxfKiFTCfDR3DUMLPwcRbM61LGFJ8N4dK3WjS';
const evm = '0x' + 'ab'.repeat(20);
const orn = 'be'.repeat(32);
const nets = [1, 8453].map(chain => ({ chain, name: 'Network', units: [] }));
const ask = (requiredNamespaces: object, optionalNamespaces: object = {}) => ({ requiredNamespaces, optionalNamespaces }) as ProposalTypes.Struct;
const eipAsk = { chains: ['eip155:1'], methods: ['eth_sendTransaction'], events: [] };
const solAsk = { chains: [solanaChain], methods: ['solana_signTransaction', 'solana_signAllTransactions', 'solana_signAndSendTransaction', 'solana_signMessage'], events: [] };

test('A checkout that takes Ethereum networks and Solana gets both addresses', () => {
  for (const proposal of [ask({}, { eip155: eipAsk, solana: solAsk }), ask({ eip155: eipAsk }, { solana: solAsk })]) {
    const ns = namespaces(proposal, nets, evm, orn, sol);
    assert.deepEqual(Object.keys(ns).sort(), ['eip155', 'solana']);
    assert.deepEqual(ns.solana!.accounts, [solanaChain + ':' + sol]);
    assert.deepEqual([...ns.solana!.methods].sort(), ['solana_signAndSendTransaction', 'solana_signMessage', 'solana_signTransaction']);
    assert.ok(sessionMatches(ns, orn, evm, sol));
    assert.ok(sessionChains(ns).includes(solanaChain));
    // Another wallet's session is never this one's.
    assert.ok(!sessionMatches(ns, orn, evm, sol.replace('H8', 'H9')));
    assert.ok(!sessionMatches(ns, orn, evm));
  }
});

test('A Solana-only website gets only the Solana address, on mainnet only', () => {
  for (const proposal of [ask({ solana: solAsk }, {}), ask({}, { solana: solAsk })]) {
    assert.ok(requestsSolana(proposal) && !requestsEvm(proposal) && !requestsOrien(proposal));
    if (Object.keys(proposal.requiredNamespaces).length)
      assert.throws(() => namespaces(proposal, nets, evm, orn, sol), 'a required method we lack is refused');
    else assert.deepEqual(Object.keys(namespaces(proposal, nets, evm, orn, sol)), ['solana']);
  }
  const required = ask({ solana: { ...solAsk, methods: ['solana_signTransaction'] } });
  assert.deepEqual(Object.keys(namespaces(required, nets, evm, orn, sol)), ['solana']);
  assert.throws(() => namespaces(required, nets, evm, orn));
  assert.throws(() => namespaces(ask({ solana: { ...solAsk, chains: ['solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1'] } }), nets, evm, orn, sol));
  assert.throws(() => namespaces(ask({}, { solana: { ...solAsk, chains: ['solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1'] } }), nets, evm, orn, sol));
  assert.throws(() => namespaces(ask({}, { cosmos: { chains: ['cosmos:hub'], methods: [], events: [] } }), nets, evm, orn, sol));
});

test('Asking for Solana never slips the ORIEN address in', () => {
  const quiet = ask({}, { eip155: eipAsk, solana: solAsk, orien: { chains: ['orien:mainnet'], methods: [], events: [] } });
  assert.deepEqual(Object.keys(namespaces(quiet, nets, evm, orn, sol)).sort(), ['eip155', 'solana']);
});

test('Solana permission covers one address, one network and the approved methods', () => {
  const ns = namespaces(ask({}, { solana: { ...solAsk, methods: ['solana_signTransaction'] } }), nets, evm, orn, sol);
  const session = { expiry: Date.now() / 1000 + 90, namespaces: ns };
  authorized(session, sol, solanaChain, 'solana_signTransaction');
  assert.throws(() => authorized(session, sol, solanaChain, 'solana_signMessage'));
  assert.throws(() => authorized(session, sol, solanaChain, 'solana_signAllTransactions'));
  assert.throws(() => authorized(session, sol, solanaChain, 'eth_sendTransaction'));
  assert.throws(() => authorized(session, sol.replace('H8', 'H9'), solanaChain, 'solana_signTransaction'));
  assert.throws(() => authorized(session, sol, 'solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1', 'solana_signTransaction'));
  assert.throws(() => authorized(session, evm, 'eip155:1', 'eth_sendTransaction'));
  assert.throws(() => authorized({ ...session, expiry: 0 }, sol, solanaChain, 'solana_signTransaction'));
});

test('A website gets a Solana answer only in the shape it asked for', () => {
  const signature = '5'.repeat(88);
  assert.deepEqual(solanaResult('solana_signTransaction', { signature, transaction: 'AQ==' }), { signature, transaction: 'AQ==' });
  assert.deepEqual(solanaResult('solana_signMessage', { signature }), { signature });
  assert.deepEqual(solanaResult('solana_signAndSendTransaction', { hash: signature, status: 'Pending' }), { signature });
  assert.throws(() => solanaResult('solana_signAndSendTransaction', { hash: signature, status: 'Unknown' }), /Broadcast not confirmed/);
  assert.throws(() => solanaResult('solana_signTransaction', { signature }));
  assert.throws(() => solanaResult('solana_signTransaction', { hash: signature, status: 'Pending' }));
  assert.throws(() => solanaResult('solana_signAllTransactions', { signature }));
});

test('WalletConnect Pay can be paid from Solana', () => {
  const option = { account: solanaChain + ':' + sol } as Parameters<typeof paymentNetwork>[0];
  assert.equal(paymentNetwork(option, evm, nets, sol)?.name, 'Solana');
  assert.equal(paymentNetwork(option, evm, nets), undefined);
  assert.equal(paymentNetwork(option, evm, nets, sol.replace('H8', 'H9')), undefined);
  const action = { chainId: solanaChain, method: 'solana_signTransaction', params: JSON.stringify([{ transaction: 'AQ==' }]) };
  assert.deepEqual(solanaPaymentCall(action, sol), { method: action.method, account: sol, params: { transaction: 'AQ==' }, origin: 'https://pay.walletconnect.com' });
  for (const bad of [{ method: 'solana_signAndSendTransaction' }, { chainId: 'eip155:1' }, { params: '[]' }, { params: '[{}]' }, { params: '{"transaction":"AQ=="}' }])
    assert.throws(() => solanaPaymentCall({ ...action, ...bad }, sol));
});

test('a review leads with the money and tucks away only the contract of a plain transfer', () => {
  const to = '0x' + 'ab'.repeat(20), tail = (value: string) => `Contract\n${to}\nNative value ${value} ETH\nSelector 0xa9059cbb\nCheck the contract address. Decoding cannot guarantee what it will do.`;
  assert.deepEqual(callParts(`Transfer 42 USDC to\n${to}\n\n${tail('0')}`), { money: ['Transfer 42 USDC to'], main: to, more: tail('0') });
  assert.deepEqual(callParts(`You pay 8.4 USDC\nTo ${sol}\n\nMemo order 7`), { money: ['You pay 8.4 USDC'], main: `To ${sol}\n\nMemo order 7`, more: '' });
  // An unknown coin, coins sent along, an allowance or a program of the site's own: all of it is shown.
  for (const text of [`Transfer 42 raw units to\n${to}\n\n${tail('0')}`, `Transfer 42 USDC to\n${to}\n\n${tail('1')}`,
    `Approve spender\n${to}\nAllowance or NFT ID\nUNLIMITED\nThis may allow future transfers without another prompt.\n\n${tail('0')}`,
    `You pay 5 USDC\n\nProgram ${sol}\nThis app uses its own Solana program. Orien tested it, but cannot guarantee what it will do.`]) {
    const { money, main, more } = callParts(text);
    assert.equal(more, '');
    assert.equal([...money, main].join('\n').replace(/\n+/g, '\n'), text.replace(/\n+/g, '\n'));
  }
});
