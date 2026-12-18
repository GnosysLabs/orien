// Dev harness: the real V1Shop in a browser, with the sample community behind a fake Tauri bridge.
import '../src/v1/v1-addons.css';
import '../src/v1/shop-base.css';
import { mount } from 'svelte';
import V1Shop from '../src/v1/V1Shop.svelte';
import { sampleCommunity } from '../src/preview/community.ts';

const q = new URLSearchParams(location.search);
const mode = (q.get('mode') as any) || 'verified';
const community = sampleCommunity(() => 0, [], mode);
const route = (method: string, path: string, body: any) => {
  const r = (kind: string, rest: object = {}) => community.request(1, { kind, ...rest } as any);
  if (path === '/community/board') return r('board');
  if (path === '/me/shop') return r('shop');
  if (path === '/me/rays') return r('rays');
  if (path.startsWith('/community/members?q=')) return r('members', { term: decodeURIComponent(path.slice(21)) });
  if (path.startsWith('/users/')) return r('profile', { name: decodeURIComponent(path.slice(7)) });
  if (path.startsWith('/me/shop/gift/')) return r('gift_for', { id: Number(path.split('/').pop()) });
  if (path === '/me/shop/buy') return r('buy', body);
  if (path === '/me/shop/wear') return r('wear', body);
  if (path === '/me/shop/orn') return r('shop_order', body);
  if (path.startsWith('/me/shop/orn/')) return r('shop_paid', { id: Number(path.split('/').pop()) });
  throw 'unhandled ' + path;
};
(globalThis as any).__TAURI__ = { core: { invoke: async (cmd: string, args: any) => {
  switch (cmd) {
    case 'market_call': return route(args.method, args.path, args.body);
    case 'market_image': return '';
    case 'overview_now': return { address: 'sample-main-only', balance: '1,250.5', biometric: false, payments: 4 };
    case 'quote': return { amount: args.amount, fee: '0.01', total: String(Number(args.amount) + 0.01) };
    case 'send_payment_at': return { to: args.to, amount_text: args.amount, fee_text: '0.01', seq: args.at, earlier: false };
    default: return null;
  }
} } };
const host = document.createElement('div');
host.className = 'orien v1-addon-host';
document.body.appendChild(host);
const gift = q.has('gift') ? { id: 3, name: 'mira' } : undefined;
mount(V1Shop, { target: host, props: { language: q.get('lang') || 'en', gift: gift as any, close: () => {} } });
