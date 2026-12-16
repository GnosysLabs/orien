import assert from 'node:assert/strict';
import test from 'node:test';
import type { Verify } from '@walletconnect/types';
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
