// The iPhone app is built with `vite build --mode phone` (pnpm build:phone).
// It has a tab bar instead of the sidebar, and no Exchange, mini apps or
// mining on the phone itself. The sample-data preview shows the phone layout
// with ?phone in its address, for checking it in a browser.
export const phone = import.meta.env.MODE === 'phone' ||
  (import.meta.env.MODE !== 'desktop' && typeof location !== 'undefined'
    && new URLSearchParams(location.search).has('phone'));
