import type { IWalletKit } from '@reown/walletkit';
import type { Network } from '../../services/portfolio.ts';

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

export function amount({ value, display }: Option['amount']) {
  const places = display.decimals;
  if (!Number.isInteger(places) || places < 0 || places > 36 || !/^\d{1,90}$/.test(value))
    throw 'Invalid payment amount.';
  const digits = value.padStart(places + 1, '0');
  const point = digits.length - places;
  const fraction = digits.slice(point).replace(/0+$/, '');
  return digits.slice(0, point) + (fraction ? '.' + fraction : '') + ' ' + display.assetSymbol;
}

export function paymentNetwork(option: Option, address: string, networks: Network[]) {
  return networks.find(net => net.chain > 0 &&
    option.account.toLowerCase() === 'eip155:' + net.chain + ':' + address.toLowerCase());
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
