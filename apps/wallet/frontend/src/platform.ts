// The iPhone app is built with `vite build --mode phone` (pnpm build:phone).
// It has a tab bar instead of the sidebar, and no Exchange, mini apps or
// mining on the phone itself. The sample-data preview shows the phone layout
// with ?phone in its address, for checking it in a browser.
export const phone = import.meta.env.MODE === 'phone' ||
  (import.meta.env.MODE !== 'desktop' && typeof location !== 'undefined'
    && new URLSearchParams(location.search).has('phone'));

type Haptic = 'select' | 'success' | 'warning' | 'error';
/** A Taptic Engine tap on the iPhone (nothing elsewhere): "select" when a
 *  choice changes, the others when something finishes. */
export function haptic(kind: Haptic = 'select') {
  if (!phone) return;
  const tauri = (globalThis as { __TAURI__?: { core: { invoke: (cmd: string, args: object) => Promise<unknown> } } }).__TAURI__;
  void tauri?.core.invoke('phone_haptic', { kind }).catch(() => {});
}
