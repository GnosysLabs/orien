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
// Solana mainnet, by its genesis hash. A checkout paid in Solana USDC or USDT uses this one.
export const solanaChain = 'solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp';
export const solanaMethods = ['solana_signTransaction', 'solana_signAndSendTransaction', 'solana_signMessage'];
const solanaAccount = /^[1-9A-HJ-NP-Za-km-z]{32,44}$/;
function requested(proposal: ProposalTypes.Struct) {
  return Object.keys(proposal.requiredNamespaces).length ? proposal.requiredNamespaces : proposal.optionalNamespaces ?? {};
}
export function requestsOrien(proposal: ProposalTypes.Struct) {
  const entries = Object.entries(requested(proposal));
  return entries.some(([key, ns]) => (key === 'orien' || key === orienChain) &&
    (entries.length === 1 || Object.keys(proposal.requiredNamespaces).length > 0 ||
      (Array.isArray(ns.methods) && ns.methods.some(method => nativeMethods.includes(method)))));
}

const names = (ns: Record<string, unknown> | undefined, name: string) =>
  Object.keys(ns ?? {}).some(key => key === name || key.startsWith(name + ':'));

// Websites often require an Ethereum network and offer Solana as an extra.
export function requestsSolana(proposal: ProposalTypes.Struct) {
  return names(proposal.requiredNamespaces, 'solana') || names(proposal.optionalNamespaces, 'solana');
}

export function requestsEvm(proposal: ProposalTypes.Struct) {
  return names(requested(proposal), 'eip155') || !(requestsOrien(proposal) || requestsSolana(proposal));
}

export function sessionMatches(ns: SessionTypes.Namespaces, account: string, address: string, solana = '') {
  const keys = Object.keys(ns);
  return keys.length > 0 && keys.every(key => key === 'orien' || key === 'eip155' || key === 'solana')
    && (!ns.solana || (solanaAccount.test(solana) && ns.solana.accounts.length === 1
      && ns.solana.accounts[0] === solanaChain + ':' + solana))
    && (!ns.orien || (orienAccount.test(account) && ns.orien.accounts.length === 1
      && ns.orien.accounts[0] === orienChain + ':' + account))
    && (!ns.eip155 || (!!address && ns.eip155.accounts.length > 0
      && ns.eip155.accounts.every(id => id.startsWith('eip155:') && id.endsWith(':' + address))));
}

export function sessionChains(ns: SessionTypes.Namespaces) {
  return [...new Set([...(ns.orien?.accounts ?? []), ...(ns.solana?.accounts ?? []), ...(ns.eip155?.accounts ?? [])]
    .map(id => id.split(':').slice(0, 2).join(':')))];
}

export function nativeNamespace(proposal: ProposalTypes.Struct, account: string) {
  if (!requestsOrien(proposal) || requestsEvm(proposal) || requestsSolana(proposal)) throw unsupported;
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

export function namespaces(proposal: ProposalTypes.Struct, networks: Network[], address: string, account = '', solana = '') {
  const chains = networks.filter(n => n.chain > 0).map(n => 'eip155:' + n.chain);
  const evm = requestsEvm(proposal);
  const sol = requestsSolana(proposal) && solanaAccount.test(solana);
  const native = requestsOrien(proposal) && (!!account || !evm || Object.keys(proposal.requiredNamespaces).length > 0);
  if ((native && !orienAccount.test(account)) || (evm && !address)) throw unsupported;
  try {
    const approved = buildApprovedNamespaces({ proposal, supportedNamespaces: {
      ...(native ? { orien: { chains: [orienChain], accounts: [orienChain + ':' + account], methods: nativeMethods, events: [] } } : {}),
      ...(sol ? { solana: { chains: [solanaChain], accounts: [solanaChain + ':' + solana], methods: solanaMethods, events: [] } } : {}),
      ...(evm ? { eip155: { chains, accounts: chains.map(c => c + ':' + address), methods: [...methods], events: ['accountsChanged', 'chainChanged'] } } : {}),
    } });
    const {orien, eip155, solana: solanaNs} = approved;
    // One of several offered networks can be missing, never all of them. The library checks what is required.
    if (!sessionMatches(approved, account, address, solana) || !!orien !== native || (!!eip155 !== evm && !solanaNs) || (!!solanaNs && !sol) ||
        (solanaNs && (solanaNs.chains?.some(c => c !== solanaChain) || solanaNs.events.length || solanaNs.methods.some(m => !solanaMethods.includes(m)))) ||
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
  if (chain === solanaChain) {
    const ns = session.namespaces.solana;
    if (!solanaAccount.test(address) || ns?.accounts.length !== 1 || ns.accounts[0] !== chain + ':' + address)
      throw 'This wallet or network is not connected to the app.';
    if (!solanaMethods.includes(method) || !ns.methods.includes(method)) throw unsupported;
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

export type SolanaAnswer = { signature: string; transaction?: string } | { hash: string; status: string };
// What the website gets back for an approved Solana request.
export function solanaResult(method: string, answer: SolanaAnswer): { signature: string; transaction?: string } {
  const base58 = /^[1-9A-HJ-NP-Za-km-z]{64,88}$/;
  if (method === 'solana_signAndSendTransaction') {
    if (!('hash' in answer) || !base58.test(answer.hash)) throw unsupported;
    if (answer.status !== 'Pending') throw 'Broadcast not confirmed. Check Activity before trying again. ' + answer.hash;
    return { signature: answer.hash };
  }
  if (!('signature' in answer) || !base58.test(answer.signature)) throw unsupported;
  if (method === 'solana_signMessage') return { signature: answer.signature };
  if (method !== 'solana_signTransaction' || !answer.transaction) throw unsupported;
  return { signature: answer.signature, transaction: answer.transaction };
}
