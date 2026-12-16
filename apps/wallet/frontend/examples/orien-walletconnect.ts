// Website side. Supply a SignClient initialized for this HTTPS website.
// Show the pairing URI as a QR code only to the visitor who requested it.
import type { ISignClient, SessionTypes } from '@walletconnect/types';

const chainId = 'orien:mainnet';
const method = 'orien_signIn';
const payment = 'orien_sendTransaction';

// Ask only for what the application uses. The default stays sign-in only.
export async function connectOrien(client: Pick<ISignClient, 'connect'>,
  options: { payments?: boolean; evmChains?: number[]; evmMethods?: string[] } = {}) {
  const chains = options.evmChains?.map(id => 'eip155:' + id);
  return client.connect({
    requiredNamespaces: {
      orien: { chains: [chainId], methods: options.payments ? [method, payment] : [method], events: [] },
      ...(chains?.length ? { eip155: { chains, methods: options.evmMethods ?? [], events: [] } } : {}),
    },
  });
}

export function orienAddress(session: Pick<SessionTypes.Struct, 'namespaces' | 'expiry'>, permission = method) {
  const ns = session.namespaces.orien;
  const account = ns?.accounts[0];
  if (!account || ns.accounts.length !== 1 || !/^orien:mainnet:[0-9a-f]{64}$/.test(account) ||
    !ns.methods.includes(permission) || session.expiry * 1000 <= Date.now()) {
    throw new Error('Connect an Orien account with the requested permission.');
  }
  return account.slice(chainId.length + 1);
}

// Have your server generate and store a new nonce for this browser session.
// Forward the answer to the server for verification before creating a login.
export async function signInWithOrien(client: Pick<ISignClient, 'request'>,
  session: Pick<SessionTypes.Struct, 'topic' | 'namespaces' | 'expiry'>, nonce: string) {
  const account = orienAddress(session);
  if (!/^[A-Za-z0-9_-]{16,128}$/.test(nonce)) throw new Error('Invalid sign-in challenge.');
  const reply = await client.request<{address:string; proof:string}>({
    topic: session.topic, chainId, request: { method, params: { account, nonce } },
  });
  if (reply?.address !== account || typeof reply.proof !== 'string' || !reply.proof) {
    throw new Error('Invalid Orien response.');
  }
  return { address: account, proof: reply.proof };
}

// Only invoke from a user action. The returned reference identifies an order.
// Merchants must independently verify finality, recipient and amount.
export async function requestOrnPayment(client: Pick<ISignClient, 'request'>,
  session: Pick<SessionTypes.Struct, 'topic' | 'namespaces' | 'expiry'>, to: string, amount: string) {
  const account = orienAddress(session, payment);
  if (!/^[0-9a-f]{64}$/.test(to) || to === account || amount === '0' ||
      !/^(0|[1-9][0-9]{0,10})(\.[0-9]{0,8}[1-9])?$/.test(amount)) throw new Error('Invalid recipient or amount.');
  const reply = await client.request<{reference:string}>({
    topic: session.topic, chainId, request: { method: payment, params: { account, to, amount } },
  });
  if (typeof reply?.reference !== 'string' || !reply.reference.startsWith(account + '/') ||
      !/^[0-9]{1,20}$/.test(reply.reference.slice(account.length + 1))) throw new Error('Invalid payment reference.');
  return reply.reference;
}
