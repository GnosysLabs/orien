// The iPhone reads text at arm's length, so Apple's guidelines put body text
// at 17 pt with nothing under 11 pt; the desktop's 12–14 px text is too small
// there. Rather than restyle every screen twice, every px font size in the
// stylesheets is written as a multiple of a type scale, which only the phone
// layout sets (src/styles/phone.css):
//   font-size: 13px  ->  font-size: calc(13px * var(--type-s, 1))
// Small text grows most, headings and big figures barely. Without the
// variables (desktop) every size is exactly what was written. Sizes in rem or
// em, and line heights, are left alone, so a rule can opt out with rem.
const factor = (px: number) => (px < 15 ? 's' : px < 20 ? 'm' : 'l');
const scale = (px: string) => `calc(${px}px * var(--type-${factor(Number(px))}, 1))`;

export function scaleType(css: string): string {
  return css
    .replace(/font-size:\s*([\d.]+)px/g, (_, px) => `font-size: ${scale(px)}`)
    .replace(/font-size:\s*(clamp\([^;{}()]*\))/g, (_, value) => `font-size: calc(${value} * var(--type-l, 1))`)
    // The shorthand's size is its first px length (`font: 600 15px mono`,
    // `font: 12px/1.5 mono`).
    .replace(/(\bfont:\s*(?:[a-z-]+\s+|\d{3}\s+)*)([\d.]+)px/g, (_, head, px) => `${head}${scale(px)}`);
}

/** Vite plugin: applies scaleType to .css files and Svelte <style> blocks. */
export function typeScale() {
  return {
    name: 'orien-type-scale',
    enforce: 'pre' as const,
    transform(code: string, id: string) {
      if (id.includes('/node_modules/')) return;
      const path = id.split('?')[0] ?? id;
      if (path.endsWith('.css')) return { code: scaleType(code), map: null };
      if (path.endsWith('.svelte') && code.includes('<style')) {
        return {
          code: code.replace(/(<style[^>]*>)([\s\S]*?)(<\/style>)/g, (_, open, css, close) => open + scaleType(css) + close),
          map: null,
        };
      }
    },
  };
}
