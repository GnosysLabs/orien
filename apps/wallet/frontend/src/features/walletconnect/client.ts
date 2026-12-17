// One relay per wallet process. No profile, address or signer lives in this singleton.
import type { IWalletKit } from '@reown/walletkit';
import type { Verify } from '@walletconnect/types';

// Public WalletConnect Pay ID only. A merchant API key must never be embedded.
const projectId = '7123402497972642469bc57e91876031';
export const payId = import.meta.env.VITE_WALLETCONNECT_PAY_ID?.trim() ?? projectId;

let opening: Promise<IWalletKit> | undefined;
const listeners = new Set<() => void>();
export const checks = new Map<number, Verify.Context>();
export function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
function notify() { for (const listener of listeners) listener(); }

export function connect() {
  return opening ??= start().catch(error => { opening = undefined; throw error; });
}
async function start() {
  // Pay's WASM loader uses Buffer.from for its Brotli-compressed module.
  if (payId && !('Buffer' in globalThis)) {
    const { Buffer } = await import('buffer/');
    Object.assign(globalThis, { Buffer });
  }
  const [{ Core }, { WalletKit }] = await Promise.all([import('@walletconnect/core'), import('@reown/walletkit')]);
  const core = new Core({
    projectId,
    telemetryEnabled: false, logger: 'silent', customStoragePrefix: 'orien-wallet-v1',
  });
  const kit = await WalletKit.init({ core, payConfig: payId ? { appId: payId, logger: 'silent' } : undefined, metadata: {
    name: 'Orien Wallet', description: 'Orien Wallet', url: 'https://orien.network',
    icons: ['https://orien.network/icon-rounded-192.png'], redirect: { native: 'orienwallet://wc' },
  } });
  kit.on('session_proposal', event => { checks.set(event.id, event.verifyContext); notify(); });
  kit.on('session_request', notify);
  kit.on('session_delete', notify);
  kit.on('session_request_expire', notify);
  kit.on('proposal_expire', ({ id }) => { checks.delete(id); notify(); });
  kit.engine.signClient.events.on('session_expire', notify);
  return kit;
}

// The plugin registers only orienwallet://wc. Never treat device-transfer
// codes or payment addresses as dApp pairing requests.
let lastLink = '';
export function links(receive: (link: string) => void) {
  const tauri = (window as unknown as {__TAURI__?: {
    core: { invoke: (name: string) => Promise<string[] | null> };
    event: { listen: (name: string, listener: (event: {payload: string[]}) => void) => Promise<() => void> };
  }}).__TAURI__;
  if (!tauri) return;
  let active = true;
  const read = (urls: string[] | null) => {
    const link = urls?.find(u => u.startsWith('orienwallet://wc'));
    if (active && link && lastLink !== link) { lastLink = link; receive(link); }
  };
  const off = tauri.event.listen('deep-link://new-url', event => read(event.payload));
  void off.then(() => tauri.core.invoke('plugin:deep-link|get_current')).then(read).catch(() => {});
  return () => { active = false; void off.then(stop => stop()).catch(() => {}); };
}

// A cold launch can deliver the URL before the wallet mounts. A running
// wallet receives a wake-up signal. Only the main window can fetch the URL.
export function macLinks(receive: (link: string) => void) {
  if (import.meta.env.VITE_ORIEN_MAC_WALLETCONNECT !== 'true') return;
  const tauri = (window as unknown as { __TAURI__?: {
    core: { invoke: (name: string) => Promise<string | null> };
  } }).__TAURI__;
  if (!tauri) return;
  let active = true;
  const read = () => {
    void tauri.core.invoke('take_wallet_link').then(link => {
      if (active && link) receive(link);
    }).catch(() => {});
  };
  window.addEventListener('orien-wallet-link', read);
  read();
  return () => {
    active = false;
    window.removeEventListener('orien-wallet-link', read);
  };
}
