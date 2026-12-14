import { defineConfig } from 'vite';
import { existsSync, renameSync } from 'node:fs';
import { resolve } from 'node:path';
import base from './vite.config.ts';

// Builds the 1.x app's Rays shop/look bridge as one plain script and one
// stylesheet, dropped into apps/wallet/ui next to the old index.html.
export default defineConfig(async env => {
  const shared = typeof base === 'function' ? await (base as any)(env) : base;
  const outDir = resolve(import.meta.dirname, '../ui');
  return {
    ...shared,
    plugins: [
      ...(shared.plugins ?? []),
      {
        name: 'v1-addon-names',
        closeBundle() {
          const css = resolve(outDir, 'orien-wallet-frontend.css');
          if (existsSync(css)) renameSync(css, resolve(outDir, 'v2-addons.css'));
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