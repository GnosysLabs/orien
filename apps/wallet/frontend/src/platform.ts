// The Portal is these pages in a browser, at orien.network/portal/ (pnpm build:portal, src/portal):
// everything on Orien Network, and no wallet. Nothing in it holds a key or can move ORN.
export const portal = import.meta.env.MODE === 'portal';

// The iPhone app is built with `vite build --mode phone` (pnpm build:phone).
// It has a tab bar instead of the sidebar, and no Exchange, mini apps or
// mining on the phone itself. The sample-data preview shows the phone layout
// with ?phone in its address, for checking it in a browser.
export const phone = import.meta.env.MODE === 'phone' ||
  (import.meta.env.MODE !== 'desktop' && !portal && typeof location !== 'undefined'
    && new URLSearchParams(location.search).has('phone'));

type Haptic = 'select' | 'success' | 'warning' | 'error';
// The 1.x phone app (iPhone and Android) shows some of these screens from its own bundle,
// built with `--mode v1`. It already gives every button a light tap, so there only how
// something ended is added: a success, a warning, an error.
const shell = import.meta.env.MODE === 'v1';
/** A tap you can feel on a phone (nothing elsewhere): "select" when a choice changes, the
 *  others when something finishes. */
export function haptic(kind: Haptic = 'select') {
  if (shell ? kind === 'select' : !phone) return;
  const tauri = (globalThis as { __TAURI__?: { core: { invoke: (cmd: string, args: object) => Promise<unknown> } } }).__TAURI__;
  void tauri?.core.invoke(shell ? 'haptic' : 'phone_haptic', { kind }).catch(() => {});
}

/** For a text field low on a phone's screen (`use:keepInView`): once the keyboard is up, the field
 *  is brought back into view. Nothing happens with a mouse. */
export function keepInView(node: HTMLElement) {
  if (typeof matchMedia !== 'function' || !matchMedia('(pointer: coarse)').matches) return {};
  let timer: ReturnType<typeof setTimeout> | undefined;
  const show = () => { if (document.activeElement === node) node.scrollIntoView({ block: 'center', behavior: 'smooth' }); };
  // The keyboard takes about a third of a second to rise; where the screen reports its new size, that is the cue.
  const focus = () => { clearTimeout(timer); timer = setTimeout(show, 350); };
  const view = window.visualViewport;
  node.addEventListener('focus', focus);
  view?.addEventListener('resize', show);
  return {
    destroy() {
      clearTimeout(timer);
      node.removeEventListener('focus', focus);
      view?.removeEventListener('resize', show);
    },
  };
}
