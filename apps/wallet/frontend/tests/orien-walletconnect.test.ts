import assert from 'node:assert/strict';
import test from 'node:test';
import type { ISignClient, ProposalTypes } from '@walletconnect/types';
import { connectOrien, orienAddress, signInWithOrien } from '../examples/orien-walletconnect.ts';
import { authorized, namespaces, nativeChallenge, nativeNamespace, orienChain, requestsOrien, signInMethod, site }
  from '../src/features/walletconnect/protocol.ts';

const account = 'a'.repeat(64);
const nonce = '1234567890abcdef1234567890abcdef';
const origin = 'https://signin.example';
const peer = site(origin, { verified: { origin, verifyUrl: '', validation: 'VALID' } });
const orien = { chains: [orienChain], methods: [signInMethod], events: [] };
const proposal = (requiredNamespaces: ProposalTypes.RequiredNamespaces, optionalNamespaces = {}) =>
  ({ requiredNamespaces, optionalNamespaces } as ProposalTypes.Struct);

test('website requests only native Orien and receives a matching challenge response', async () => {
  const connect = (async ({requiredNamespaces}: {requiredNamespaces:ProposalTypes.RequiredNamespaces}) => ({
    approval: async () => ({ topic:'session', expiry:Date.now()/1000+90,
      namespaces:nativeNamespace(proposal(requiredNamespaces),account) }),
  })) as ISignClient['connect'];
  const {approval} = await connectOrien({connect});
  const session = await approval();
  assert.equal(orienAddress(session), account);
  const request = (async ({topic,chainId,request}: Parameters<ISignClient['request']>[0]) => {
    assert.equal(topic, session.topic);
    authorized(session, account, chainId, request.method);
    assert.deepEqual(nativeChallenge(request.params, account, peer), { origin, nonce, account });
    return {address:account, proof:'fixture'};
  }) as ISignClient['request'];
  assert.deepEqual(await signInWithOrien({request}, session, nonce), {address:account, proof:'fixture'});
});

test('an Orien address is never included in an EVM grant or a mixed proposal', () => {
  const eip155 = {chains:['eip155:1'], methods:['personal_sign'], events:[]};
  const evm = proposal({eip155},{orien});
  assert.equal(requestsOrien(evm),false);
  assert.deepEqual(Object.keys(namespaces(evm,[{chain:1,name:'Ethereum',units:['ETH']}],'0x'+'b'.repeat(40))),['eip155']);
  assert.throws(() => nativeNamespace(proposal({eip155,orien}),account));
  assert.throws(() => nativeNamespace(proposal({orien}), ''));
  assert.throws(() => nativeNamespace(proposal({orien:{...orien,methods:['orien_sendTransaction']}}),account));
  assert.throws(() => nativeNamespace(proposal({orien:{...orien,chains:['orien:testnet']}}),account));
});

test('connection alone never grants sign-in and native sign-in never grants spending', () => {
  const session = {expiry: Date.now()/1000+90, namespaces:nativeNamespace(proposal({orien}),account)};
  const readOnly = nativeNamespace(proposal({orien:{...orien,methods:[]}}), account);
  assert.throws(() => authorized({...session,namespaces:readOnly},account,orienChain,signInMethod));
  for (const method of ['eth_sendTransaction','personal_sign','orien_signMessage','orien_sendTransaction'])
    assert.throws(() => authorized(session,account,orienChain,method));
  assert.throws(() => authorized(session,'b'.repeat(64),orienChain,signInMethod));
  assert.throws(() => authorized(session,account,'eip155:1',signInMethod));
  assert.throws(() => authorized({...session,expiry:0},account,orienChain,signInMethod));
});

test('sign-in requires a verified origin, exact account and bounded nonce', () => {
  assert.throws(() => nativeChallenge({account,nonce},account,site(origin)));
  for (const params of [null,[],{nonce},{account,nonce:'short'},{account,nonce:'a'.repeat(129)},
    {account,nonce:nonce+'\n'},{account,nonce,origin},{account:'b'.repeat(64),nonce},{account,nonce,amount:5}])
    assert.throws(() => nativeChallenge(params,account,peer));
});
