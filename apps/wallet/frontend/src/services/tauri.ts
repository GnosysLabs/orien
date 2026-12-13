import type { ActivityEntry, Overview, WalletControls, WalletSource } from './wallet.ts';

type Queries = {
  overview_now: Overview;
  activity: ActivityEntry[];
  wallets: { current: boolean; address: string; name: string }[];
};

// This API is supplied explicitly by the native shell after unlock. Do not
// discover a native bridge from the browser or fall back to sample balances.
export interface WalletBridge {
  controls?: WalletControls;
  core: { invoke<K extends keyof Queries>(command: K): Promise<Queries[K]> };
  event: { listen(event: 'wallet-switched', handler: () => void): Promise<() => void> };
}

export function tauriSource(bridge: WalletBridge): WalletSource {
  return {
    controls: bridge.controls,
    onSwitch: invalidate => bridge.event.listen('wallet-switched', invalidate),
    async read() {
      // overview_now reconciles persisted history. Only then read its results.
      const overview = await bridge.core.invoke('overview_now');
      const entries = await bridge.core.invoke('activity');
      // ActivityView has no owner field. Drop a response if the selected
      // account changed during these calls, even before its event arrives.
      const wallets = await bridge.core.invoke('wallets');
      const current = wallets.find(wallet => wallet.current);
      if (!current || current.address !== overview.address) {
        throw new Error('Account changed while reading activity');
      }
      return { overview, entries, walletName: current.name };
    },
  };
}
