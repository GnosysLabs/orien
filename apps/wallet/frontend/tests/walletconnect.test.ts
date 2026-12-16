import assert from 'node:assert/strict';
import test from 'node:test';
import type { Verify } from '@walletconnect/types';
import { amount, formUrl, payLink, paymentCall } from '../src/features/walletconnect/pay.ts';
import { authorized, pairing, site, switchTarget } from '../src/features/walletconnect/protocol.ts';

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
