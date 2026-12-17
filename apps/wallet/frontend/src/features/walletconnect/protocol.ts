import type { ProfileChallenge } from '../../services/management.ts';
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

// SignClient 2.26 moves required namespaces into optionalNamespaces.
// In that format only include ORIEN alongside EVM for explicit ORIEN methods.
// With real required namespaces, never add a second, optional address.
export const orienChain = 'orien:mainnet';
export const signInMethod = 'orien_signIn';
export const paymentMethod = 'orien_sendTransaction';
export const linkMethod = 'orien_linkProfile';
const nativeMethods = [signInMethod, paymentMethod, linkMethod];
const orienAccount = /^[0-9a-f]{64}$/;
function requested(proposal: ProposalTypes.Struct) {
  return Object.keys(proposal.requiredNamespaces).length ? proposal.requiredNamespaces : proposal.optionalNamespaces ?? {};
}
export function requestsOrien(proposal: ProposalTypes.Struct) {
  const entries = Object.entries(requested(proposal));
  return entries.some(([key, ns]) => (key === 'orien' || key === orienChain) &&
    (entries.length === 1 || Object.keys(proposal.requiredNamespaces).length > 0 ||
      (Array.isArray(ns.methods) && ns.methods.some(method => nativeMethods.includes(method)))));
}

export function requestsEvm(proposal: ProposalTypes.Struct) {
  return !requestsOrien(proposal) || Object.keys(requested(proposal))
    .some(key => key === 'eip155' || key.startsWith('eip155:'));
}

export function sessionMatches(ns: SessionTypes.Namespaces, account: string, address: string) {
  const keys = Object.keys(ns);
  return keys.length > 0 && keys.every(key => key === 'orien' || key === 'eip155')
    && (!ns.orien || (orienAccount.test(account) && ns.orien.accounts.length === 1
      && ns.orien.accounts[0] === orienChain + ':' + account))
    && (!ns.eip155 || (!!address && ns.eip155.accounts.length > 0
      && ns.eip155.accounts.every(id => id.startsWith('eip155:') && id.endsWith(':' + address))));
}

export function sessionChains(ns: SessionTypes.Namespaces) {
  return [...new Set([...(ns.orien?.accounts ?? []), ...(ns.eip155?.accounts ?? [])]
    .map(id => id.split(':').slice(0, 2).join(':')))];
}

export function nativeNamespace(proposal: ProposalTypes.Struct, account: string) {
  if (!requestsOrien(proposal) || requestsEvm(proposal)) throw unsupported;
  return namespaces(proposal, [], '', account);
}

export function nativeChallenge(params: unknown, account: string, peer: ReturnType<typeof site>) {
  if (!peer.verified) throw 'WalletConnect could not verify this website. Sign-in blocked.';
  if (!params || typeof params !== 'object' || Array.isArray(params)) throw unsupported;
  const data = params as Record<string, unknown>;
  if (Object.keys(data).length !== 2 || data.account !== account || !orienAccount.test(account) ||
    typeof data.nonce !== 'string' || !/^[A-Za-z0-9_-]{16,128}$/.test(data.nonce)) throw unsupported;
  return { account, origin: peer.origin, nonce: data.nonce };
}

export function checkLinkSite(peer: ReturnType<typeof site>) {
  if (!peer.verified || peer.origin !== 'https://orien.network')
    throw 'Only the verified ORIEN Network website can request a profile link.';
}

export function nativeLink(params: unknown, owner: string, peer: ReturnType<typeof site>): ProfileChallenge {
  checkLinkSite(peer);
  if (!params || typeof params !== 'object' || Array.isArray(params)) throw unsupported;
  const c = params as ProfileChallenge;
  if (Object.keys(c).length !== 5 || c.orn !== owner || !orienAccount.test(owner) ||
      !Number.isSafeInteger(c.account) || c.account < 1 || typeof c.name !== 'string' ||
      !/^[a-zA-Z0-9_]{3,20}$/.test(c.name) || typeof c.nonce !== 'string' || !orienAccount.test(c.nonce))
    throw unsupported;
  if (!Number.isSafeInteger(c.expires) || c.expires * 1000 <= Date.now() || c.expires * 1000 > Date.now() + 420000)
    throw expired;
  return { account:c.account, name:c.name, orn:owner, nonce:c.nonce, expires:c.expires };
}

export function sameLink(a: ProfileChallenge, b: ProfileChallenge) {
  return a.account === b.account && a.name === b.name && a.orn === b.orn && a.nonce === b.nonce && a.expires === b.expires;
}

export function nativePayment(params: unknown, account: string, peer: ReturnType<typeof site>) {
  if (!peer.verified) throw 'WalletConnect could not verify this website. Payment blocked.';
  if (!params || typeof params !== 'object' || Array.isArray(params)) throw unsupported;
  const data = params as Record<string, unknown>;
  if (Object.keys(data).length !== 3 || data.account !== account || !orienAccount.test(account) ||
      typeof data.to !== 'string' || data.to === account || !orienAccount.test(data.to) ||
      typeof data.amount !== 'string' || data.amount === '0' ||
      !/^(0|[1-9][0-9]{0,10})(\.[0-9]{0,8}[1-9])?$/.test(data.amount)) throw unsupported;
  return { account, origin: peer.origin, to: data.to, amount: data.amount };
}

export function namespaces(proposal: ProposalTypes.Struct, networks: Network[], address: string, account = '') {
  const chains = networks.filter(n => n.chain > 0).map(n => 'eip155:' + n.chain);
  const evm = requestsEvm(proposal);
  const native = requestsOrien(proposal) && (!!account || !evm || Object.keys(proposal.requiredNamespaces).length > 0);
  if ((native && !orienAccount.test(account)) || (evm && !address)) throw unsupported;
  try {
    const approved = buildApprovedNamespaces({ proposal, supportedNamespaces: {
      ...(native ? { orien: { chains: [orienChain], accounts: [orienChain + ':' + account], methods: nativeMethods, events: [] } } : {}),
      ...(evm ? { eip155: { chains, accounts: chains.map(c => c + ':' + address), methods: [...methods], events: ['accountsChanged', 'chainChanged'] } } : {}),
    } });
    const {orien, eip155} = approved;
    if (!sessionMatches(approved, account, address) || !!orien !== native || !!eip155 !== evm ||
        (orien && (orien.chains?.some(c => c !== orienChain) || orien.events.length || orien.methods.some(m => !nativeMethods.includes(m)))) ||
        (eip155 && (!eip155.methods.every(m => methods.includes(m)) ||
          !eip155.accounts.every(a => chains.some(c => a === c + ':' + address))))) throw unsupported;
    return approved;
  } catch { throw unsupported; }
}

export function authorized(session: Pick<SessionTypes.Struct, 'expiry' | 'namespaces'> | undefined, address: string, chain: string, method: string) {
  if (!session || session.expiry * 1000 <= Date.now()) throw expired;
  if (chain === orienChain) {
    const native = session.namespaces.orien;
    if (!orienAccount.test(address) ||
      native?.accounts.length !== 1 || native.accounts[0] !== chain + ':' + address ||
      !nativeMethods.includes(method) || !native.methods.includes(method)) throw unsupported;
    return;
  }
  if (!chain.startsWith('eip155:')) throw unsupported;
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
