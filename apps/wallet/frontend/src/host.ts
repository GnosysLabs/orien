// Native-only entry point. The existing wallet still ships ui/index.html.
// The host owns lock/unlock, refresh scheduling and persistence of preferences.
import { mount, unmount } from 'svelte';
import App from './App.svelte';
import { tauriSource, type WalletBridge } from './services/tauri.ts';
import type { Preferences } from './preferences.svelte.ts';

export function mountHome(target: HTMLElement, bridge: WalletBridge, initial: Preferences,
  onPreferences: (prefs: Preferences) => void) {
  const app = mount(App, { target, props: { source: tauriSource(bridge), initial, onPreferences } });
  return { refresh: () => app.refresh(), dispose: () => unmount(app) };
}
