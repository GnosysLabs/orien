import { buildApprovedNamespaces } from '@walletconnect/utils';
import type { ProposalTypes, SessionTypes, Verify } from '@walletconnect/types';
import type { Network } from '../../services/portfolio.ts';

const methods = ['personal_sign', 'eth_signTypedData_v4', 'eth_sendTransaction', 'wallet_switchEthereumChain'];
export const unsupported = 'This app requires unsupported networks or permissions.';
export const expired = 'Request expired or disconnected.';

export function pairing(input: string) {
  let uri = input.trim();
  if (uri.length > 4096) throw 'Invalid WalletConnect link.';
  if (uri.startsWith('orienwallet://')) {
    const link = new URL(uri);
    if (link.host !== 'wc' || !['', '/'].includes(link.pathname) || link.username || link.password)
      throw 'Invalid wallet link.';
    uri = link.searchParams.get('uri') ?? '';
    if (!uri) return ''; // Wake-up for an existing session
  }
  if (!/^wc:[a-f0-9]{64}@2\?[^#\s]+$/.test(uri)) throw 'Use a WalletConnect v2 link or QR code.';
  const query = new URLSearchParams(uri.slice(uri.indexOf('?') + 1));
  if (!/^[a-f0-9]{64}$/.test(query.get('symKey') ?? '') || query.get('relay-protocol') !== 'irn'
    || [...query.keys()].some(k => query.getAll(k).length !== 1 || !['symKey','relay-protocol','expiryTimestamp','methods'].includes(k)))
    throw 'Invalid WalletConnect link.';
  const expiry = query.get('expiryTimestamp');
  if (expiry !== null && !(Number(expiry) * 1000 > Date.now())) throw expired;
  return uri;
}

export function site(url: string, verify?: Verify.Context) {
  const parsed = new URL(url);
  const check = verify?.verified;
  if (parsed.protocol !== 'https:' || parsed.username || parsed.password || check?.isScam ||
    check?.validation === 'INVALID' || (check?.validation === 'VALID' && new URL(check.origin).origin !== parsed.origin))
    throw 'Blocked a suspicious or mismatched website.';
  return { origin: parsed.origin, verified: check?.validation === 'VALID' };
}

export function namespaces(proposal: ProposalTypes.Struct, networks: Network[], address: string) {
  const chains = networks.filter(n => n.chain > 0).map(n => 'eip155:' + n.chain);
  try {
    const approved = buildApprovedNamespaces({ proposal, supportedNamespaces: {
      eip155: { chains, accounts: chains.map(c => c + ':' + address), methods: [...methods], events: ['accountsChanged', 'chainChanged'] },
    } });
    const ns = approved.eip155;
    if (!ns?.accounts.length || Object.keys(approved).length !== 1 || !ns.methods.every(m => methods.includes(m)) ||
      !ns.accounts.every(a => chains.some(c => a === c + ':' + address))) throw unsupported;
    return approved;
  } catch { throw unsupported; }
}

export function authorized(session: Pick<SessionTypes.Struct, 'expiry' | 'namespaces'> | undefined, address: string, chain: string, method: string) {
  if (!session || session.expiry * 1000 <= Date.now()) throw expired;
  const ns = session.namespaces.eip155;
  if (!ns?.accounts.includes(chain + ':' + address)) throw 'This wallet or network is not connected to the app.';
  if (!ns.methods.includes(method) || !methods.includes(method)) throw unsupported;
}

export function switchTarget(params: unknown, networks: Network[]) {
  const value = Array.isArray(params) && params.length === 1 && params[0]?.chainId;
  const target = typeof value === 'string' && /^0x[\da-f]+$/i.test(value) &&
    networks.find(n => n.chain > 0 && n.chain === Number(value));
  if (!target) throw unsupported;
  return target;
}
