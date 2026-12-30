import { defineConfig } from 'vite';
import { existsSync, readdirSync, renameSync, rmSync, statSync } from 'node:fs';
import { resolve } from 'node:path';
import base from './vite.config.ts';
import { lazy } from './scripts/v1-lazy.ts';

// Builds the 1.x app's Rays shop/look bridge as one plain script and one
// stylesheet, dropped into apps/wallet/ui next to the old index.html.
export default defineConfig(async env => {
  const shared = typeof base === 'function' ? await (base as any)(env) : base;
  const outDir = resolve(import.meta.dirname, '../ui');
  return {
    ...shared,
    define: { ...shared.define, __ORIEN_PACKS__: 'globalThis.__ORIEN_PACKS__' },
    plugins: [
      lazy(),
      ...(shared.plugins ?? []),
      {
        name: 'v1-addon-names',
        closeBundle() {
          // The stylesheet lands under v1-assets with a hash; the old page
          // loads it as v2-addons.css. Keep only the newest one.
          const dir = resolve(outDir, 'v1-assets');
          const sheets = existsSync(dir) ? readdirSync(dir).filter(n => /^orien-wallet-frontend.*\.css$/.test(n))
            .map(n => resolve(dir, n)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs) : [];
          const plain = resolve(outDir, 'orien-wallet-frontend.css');
          if (existsSync(plain)) sheets.unshift(plain);
          if (sheets[0]) renameSync(sheets[0], resolve(outDir, 'v2-addons.css'));
          for (const old of sheets.slice(1)) rmSync(old, { force: true });
        },
      },
    ],
    build: {
      ...shared.build,
      outDir,
      emptyOutDir: false,
      copyPublicDir: false,
      assetsInlineLimit: 0,
      cssCodeSplit: false,
      cssFileName: 'v2-addons',
      lib: {
        entry: resolve(import.meta.dirname, 'src/v1/v1-addons.ts'),
        name: 'OrienV1',
        formats: ['iife'],
        fileName: () => 'v2-addons.js',
      },
      rolldownOptions: { output: { inlineDynamicImports: true, assetFileNames: 'v1-assets/[name]-[hash][extname]' } },
    },
  };
});