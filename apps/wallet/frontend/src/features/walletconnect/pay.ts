import type { IWalletKit } from '@reown/walletkit';
import type { Network } from '../../services/portfolio.ts';
import { pairing, solanaChain } from './protocol.ts';

export type Gateway = IWalletKit['pay'];
export type Options = Awaited<ReturnType<Gateway['getPaymentOptions']>>;
export type Option = Options['options'][number];
export type Action = Awaited<ReturnType<Gateway['getRequiredPaymentActions']>>[number]['walletRpc'];
export const payOrigin = 'https://pay.walletconnect.com';

// Never send a pairing secret or a third-party URL to the payment gateway.
export function payLink(input: string): string | undefined {
  let value = input.trim();
  if (value.length > 4096) throw 'Link too long.';
  if (value.startsWith('orienwallet://')) {
    const link = new URL(value);
    if (link.host !== 'wc' || link.username || link.password || !['','/'].includes(link.pathname)) return;
    value = link.searchParams.get('uri') ?? link.searchParams.get('pay') ?? '';
  }
  if (value.startsWith('wc:')) {
    const pay = new URL(value).searchParams.get('pay');
    if (!pay) return;
    value = pay;
  }
  if (value.startsWith('https://')) {
    const url = new URL(value);
    if (url.origin !== payOrigin || url.username || url.password) throw 'Use an official WalletConnect Pay link.';
    value = url.searchParams.get('pid') ?? url.pathname.slice(1);
  }
  if (!/^pay_[a-zA-Z0-9_-]{1,200}$/.test(value)) return;
  return payOrigin + '/?pid=' + value;
}

// Checkouts show either kind of code, so Pay and Connect app both take both.
// Only a Pay link reaches the payment gateway; a pairing link only ever opens a connection.
export function readCode(input: string, payOnly = false): { pay: string } | { pair: string } {
  const pay = payLink(input);
  if (pay) return { pay };
  if (payOnly && !/^(wc:|orienwallet:\/\/)/.test(input.trim())) throw 'Scan or paste a WalletConnect Pay link.';
  const pair = pairing(input);
  if (!pair) throw 'Paste a new WalletConnect link.';
  return { pair };
}

export function amount({ value, display }: Option['amount']) {
  const places = display.decimals;
  if (!Number.isInteger(places) || places < 0 || places > 36 || !/^\d{1,90}$/.test(value))
    throw 'Invalid payment amount.';
  const digits = value.padStart(places + 1, '0');
  const point = digits.length - places;
  const fraction = digits.slice(point).replace(/0+$/, '');
  return digits.slice(0, point) + (fraction ? '.' + fraction : '') + ' ' + display.assetSymbol;
}

export function paymentNetwork(option: Option, address: string, networks: Network[], solana = ''): Network | undefined {
  if (solana && option.account === solanaChain + ':' + solana) return onSolana;
  return networks.find(net => net.chain > 0 &&
    option.account.toLowerCase() === 'eip155:' + net.chain + ':' + address.toLowerCase());
}

// Solana has no chain number of its own.
export const onSolana: Network = { chain: -1, name: 'Solana', units: ['SOL', 'USDC', 'USDT'] };

// Pay sends the signed payment itself, so signing is all it may ask for.
export function solanaPaymentCall(action: Action, account: string) {
  const { method, params, chainId } = action;
  if (chainId !== solanaChain || method !== 'solana_signTransaction' || typeof params !== 'string' || params.length > 65536)
    throw 'Unsupported payment request.';
  const args = JSON.parse(params);
  if (!Array.isArray(args) || args.length !== 1 || typeof args[0]?.transaction !== 'string') throw 'Unsupported payment request.';
  return { method, account, params: { transaction: args[0].transaction as string }, origin: payOrigin };
}

export function paymentCall(action: Action, chain: number, account: string) {
  const { method, params, chainId } = action;
  if (chainId !== 'eip155:' + chain || !['eth_signTypedData_v4','eth_sendTransaction','personal_sign'].includes(method)
      || typeof params !== 'string' || params.length > 65536) throw 'Unsupported payment request.';
  const args = JSON.parse(params, (_, v) => {
    if (typeof v === 'number' && !Number.isSafeInteger(v)) throw 'Unsafe payment value.';
    return v;
  });
  const matches = (v: unknown) => typeof v === 'string' && v.toLowerCase() === account.toLowerCase();
  if (!Array.isArray(args) || (method === 'eth_sendTransaction'
    ? args.length !== 1 || !matches(args[0]?.from)
    : args.length !== 2 || !(matches(args[0]) || (method === 'personal_sign' && matches(args[1])))))
    throw 'This request does not match the selected wallet.';
  return { chain, method, account, params: args, origin: payOrigin };
}

export function formUrl(value?: string) {
  if (!value) throw 'This checkout needs an unsupported information form.';
  const url = new URL(value);
  if (url.protocol !== 'https:' || url.port || url.username || url.password ||
      !(url.origin === payOrigin || url.hostname.endsWith('.pay.walletconnect.com')))
    throw 'Unrecognized payment form.';
  return url.href;
}
