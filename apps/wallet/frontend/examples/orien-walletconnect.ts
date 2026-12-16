// Website side. Supply a SignClient initialized for this HTTPS website.
// Show the pairing URI as a QR code only to the visitor who requested it.
import type { ISignClient, SessionTypes } from '@walletconnect/types';

const chainId = 'orien:mainnet';
const method = 'orien_signIn';

export async function connectOrien(client: Pick<ISignClient, 'connect'>) {
  return client.connect({
    requiredNamespaces: { orien: { chains: [chainId], methods: [method], events: [] } },
  });
}

export function orienAddress(session: Pick<SessionTypes.Struct, 'namespaces' | 'expiry'>) {
  const ns = session.namespaces.orien;
  const account = ns?.accounts[0];
  if (!account || ns.accounts.length !== 1 || !/^orien:mainnet:[0-9a-f]{64}$/.test(account) ||
    !ns.methods.includes(method) || session.expiry * 1000 <= Date.now()) {
    throw new Error('Connect an Orien account with sign-in permission.');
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
