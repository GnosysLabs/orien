// A touch screen has no pointer resting over things, but iOS keeps :hover on
// whatever was tapped last, so a tapped row or button stayed grey after the
// finger left. In the iPhone build every :hover style becomes a style for
// while the finger is down (:active), as UIKit highlights a pressed row. The
// desktop build keeps its CSS as written.
export const touchHover = (css: string): string => css.replace(/:hover\b/g, ':active');

/** Vite plugin: applies touchHover to .css files and Svelte <style> blocks. */
export function touchStates() {
  return {
    name: 'orien-touch-hover',
    enforce: 'pre' as const,
    transform(code: string, id: string) {
      if (id.includes('/node_modules/')) return;
      const path = id.split('?')[0] ?? id;
      if (path.endsWith('.css')) return { code: touchHover(code), map: null };
      if (path.endsWith('.svelte') && code.includes('<style')) {
        return {
          code: code.replace(/(<style[^>]*>)([\s\S]*?)(<\/style>)/g, (_, open, css, close) => open + touchHover(css) + close),
          map: null,
        };
      }
    },
  };
}
