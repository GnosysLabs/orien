import { additionalLabels } from './src/additions.ts';
import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { labels, type Pack } from './src/labels.ts';

const ui = resolve(import.meta.dirname, '../ui');
const banner = '/*! Bottts Neutral by Pablo Stanley · DiceBear\n' +
  readFileSync(resolve(ui, 'vendor/dicebear/LICENSE'), 'utf8') + '*/\n/*! Emoji Mart data\n' + readFileSync(resolve(ui, 'vendor/emoji-mart-data.LICENSE'), 'utf8') + '*/';

// Share 1.x's offline dictionaries without shipping unrelated screens, guides
// or the old DOM mutation observer. Missing labels fall back to English.
function readPacks(): Record<string, Pack> {
  const packs: Record<string, Pack> = {};
  for (const file of readdirSync(resolve(ui, 'lang')).filter(name => name.endsWith('.json'))) {
    const raw = JSON.parse(readFileSync(resolve(ui, 'lang', file), 'utf8'));
    const { code, native } = raw._meta;
    const strings: Pack['labels'] = {};
    for (const key of labels) {
      if (typeof raw[key] === 'string') strings[key] = raw[key];
    }
    packs[code] = {
      name: native,
      labels: { ...additionalLabels(code), ...strings },
      behind: raw._patterns?.find(([pattern]: string[]) => pattern === '^Behind (.+)$')?.[1] ?? 'Behind {0}',
    };
  }
  return packs;
}

export default defineConfig(({ mode }) => ({
  plugins: [
    svelte(),
    {
      name: 'orien-avatar-license',
      apply: 'build',
      generateBundle(_, bundle) {
        for (const chunk of Object.values(bundle)) {
          if (chunk.type === 'chunk' && chunk.isEntry) chunk.code = banner + '\n' + chunk.code;
        }
      },
    },
    mode === 'desktop' && {
      name: 'orien-desktop-entry',
      transformIndexHtml: {
        order: 'pre',
        handler: html => html.replace('/src/preview/main.ts', '/src/desktop/main.ts')
          .replace('Orien Wallet 2.0 · Sample data', 'Orien Wallet 2.0'),
      },
    },
  ],
  base: './',
  server: { host: '127.0.0.1', fs: { allow: [import.meta.dirname, ui, resolve(import.meta.dirname, '../../../web/src/lib/explorer-data.ts')] } },
  define: { __ORIEN_PACKS__: JSON.stringify(readPacks()) },
  build: {
    // Explicitly target the WebViews we support instead of Vite's newer defaults.
    target: ['safari15.2', 'ios16', 'chrome96', 'edge96', 'firefox102'],
    outDir: mode === 'desktop' ? 'dist-desktop' : 'dist',
    ...(mode === 'host' ? {
      outDir: 'dist-host',
      rolldownOptions: {
        input: 'src/host.ts',
        preserveEntrySignatures: 'strict',
        output: { entryFileNames: 'wallet.js', assetFileNames: 'assets/[name][extname]' },
      },
    } : {}),
  },
}));
