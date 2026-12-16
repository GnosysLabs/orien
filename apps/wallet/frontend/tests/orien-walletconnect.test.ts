import assert from 'node:assert/strict';
import test from 'node:test';
import type { ISignClient, ProposalTypes } from '@walletconnect/types';
import { connectOrien, orienAddress, requestOrnPayment, signInWithOrien } from '../examples/orien-walletconnect.ts';
import { linkMethod, nativeLink, authorized, namespaces, nativeChallenge, nativeNamespace, nativePayment, orienChain, paymentMethod, requestsOrien, sessionChains, sessionMatches, signInMethod, site }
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

test('a required EVM namespace with separately optional ORIEN shares only EVM', () => {
  const eip155 = {chains:['eip155:1'], methods:['personal_sign'], events:[]};
  const evm = proposal({eip155},{orien});
  assert.equal(requestsOrien(evm),false);
  assert.deepEqual(Object.keys(namespaces(evm,[{chain:1,name:'Ethereum',units:['ETH']}],'0x'+'b'.repeat(40), account)),['eip155']);
  assert.throws(() => nativeNamespace(proposal({eip155,orien}),account));
  assert.throws(() => nativeNamespace(proposal({orien}), ''));
  assert.throws(() => nativeNamespace(proposal({orien:{...orien,methods:['orien_signTransaction']}}),account));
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

test('one session exposes only approved addresses and methods across ORIEN and all seven EVM chains', async () => {
  const evmChains = [1, 137, 42161, 10, 8453, 56, 43114];
  const networks = evmChains.map(chain => ({chain,name:'Network',units:[]}));
  const address = '0x'+'b'.repeat(40);
  const connect = (async ({requiredNamespaces}: {requiredNamespaces:ProposalTypes.RequiredNamespaces}) => ({
    approval: async () => ({topic:'combined', expiry:Date.now()/1000+90,
      namespaces:namespaces(proposal(requiredNamespaces),networks,address,account)}),
  })) as ISignClient['connect'];
  const session = await (await connectOrien({connect},{evmChains,evmMethods:['personal_sign'],payments:true})).approval();
  const ns = session.namespaces;
  // SignClient 2.26 transmits these as optional, including explicit ORIEN methods.
  const eip155 = {chains:evmChains.map(id => 'eip155:'+id),methods:['personal_sign'],events:[]};
  const normalized = proposal({}, {orien:{...orien,methods:[signInMethod,paymentMethod]},eip155});
  assert.deepEqual(namespaces(normalized,networks,address,account),ns);
  assert.deepEqual(Object.keys(namespaces(normalized,networks,address)),['eip155']);
  assert.deepEqual(Object.keys(namespaces(proposal({}, {eip155,orien:{...orien,methods:[]}}),networks,address,account)),['eip155']);
  assert.equal(sessionChains(ns).length,8);
  assert.ok(sessionMatches(ns,account,address));
  assert.ok(!sessionMatches(ns,'c'.repeat(64),address));
  assert.ok(!sessionMatches(ns,account,'0x'+'d'.repeat(40)));
  authorized(session,account,orienChain,signInMethod);
  authorized(session,account,orienChain,paymentMethod);
  for (const id of evmChains) authorized(session,address,'eip155:'+id,'personal_sign');
  for (const method of [signInMethod,paymentMethod,'eth_sendTransaction'])
    assert.throws(() => authorized(session,address,'eip155:1',method));
  assert.throws(() => authorized(session,account,orienChain,'personal_sign'));
  assert.throws(() => authorized(session,address,orienChain,paymentMethod));
  const to = 'd'.repeat(64);
  const request = (async ({topic,chainId,request}: Parameters<ISignClient['request']>[0]) => {
    assert.equal(topic, session.topic);
    assert.equal(chainId, orienChain);
    assert.equal(request.method,paymentMethod);
    assert.deepEqual(nativePayment(request.params,account,peer), {origin,account,to,amount:'0.25'});
    return {reference:account+'/12'};
  }) as ISignClient['request'];
  assert.equal(await requestOrnPayment({request},session,to,'0.25'),account+'/12');
  const signInOnly = await (await connectOrien({connect},{evmChains})).approval();
  assert.throws(() => authorized(signInOnly,account,orienChain,paymentMethod));
  await assert.rejects(requestOrnPayment({request},signInOnly,to,'0.25'));
});

test('native transfers require verified origin, explicit account and exact decimal strings', () => {
  const valid = {account, to:'c'.repeat(64), amount:'0.000000001'};
  assert.throws(() => nativePayment(valid,account,site(origin)));
  for (const params of [null,[valid],{...valid,fee:'0'}, {...valid,to:account},{...valid,to:'short'},
    {...valid,account:'a'}, ...[0,1,'0','1.0','1e2','0.0000000001','-2','1,000'].map(amount=>({...valid,amount}))])
    assert.throws(() => nativePayment(params,account,peer));
});

test('profile publication requires its own permission, verified ORIEN origin and the reviewed wallet', () => {
  const expiry = Math.floor(Date.now()/1000) + 100;
  const c = { account: 12, name:'maya', orn:account, nonce:'f'.repeat(64), expires:expiry };
  const origin = 'https://orien.network';
  const verified = site(origin, { verified: { origin, verifyUrl:'', validation:'VALID' } });
  const connection = (methods:string[]) => ({expiry,namespaces:nativeNamespace(proposal({orien:{...orien,methods}}),account)});
  assert.throws(() => authorized(connection([signInMethod]),account,orienChain,linkMethod));
  const session = connection([linkMethod]);
  authorized(session,account,orienChain,linkMethod);
  assert.throws(() => authorized(session,account,orienChain,paymentMethod));
  assert.deepEqual(nativeLink(c,account,verified),c);
  assert.throws(() => nativeLink(c,account,peer));
  assert.throws(() => nativeLink(c,account,site(origin)));
  assert.throws(() => nativeLink(c,'b'.repeat(64),verified));
  assert.throws(() => nativeLink({...c,expires:0},account,verified));
  assert.throws(() => nativeLink({...c,name:'x\nPay'},account,verified));
});
