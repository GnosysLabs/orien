import { CHANGELOG } from '../../../web/src/content/changelog.ts';
import { readPacks } from './scripts/packs.ts';
import { typeScale } from './scripts/type-scale.ts';
import { touchStates } from './scripts/touch-hover.ts';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

const ui = resolve(import.meta.dirname, '../ui');
const banner = '/*! SunCalc · ' + readFileSync(resolve(import.meta.dirname, 'node_modules/suncalc/LICENSE'), 'utf8') + '*/\n' +
  '/*! Jost · ' + readFileSync(resolve(ui, 'fonts/Jost-OFL.txt'), 'utf8') + '*/\n' +
  '/*! Web3Icons · @web3icons/core 4.0.62 · https://github.com/0xa3k5/web3icons\n' +
  readFileSync(resolve(ui, 'chains/web3icons/LICENCE'), 'utf8') + '*/\n/*! Bottts Neutral by Pablo Stanley · DiceBear\n' +
  readFileSync(resolve(ui, 'vendor/dicebear/LICENSE'), 'utf8') + '*/\n/*! Emoji Mart data\n' + readFileSync(resolve(ui, 'vendor/emoji-mart-data.LICENSE'), 'utf8') + '*/';

export default defineConfig(({ mode }) => ({
  plugins: [
    // iPhone type sizes (src/styles/phone.css). The desktop build keeps its CSS as written.
    (mode === 'phone' || mode === 'preview' || mode === 'development') && typeScale(),
    // iPhone: nothing stays highlighted after a tap (scripts/touch-hover.ts).
    mode === 'phone' && touchStates(),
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
    (mode === 'desktop' || mode === 'phone') && {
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
  define: {
    __NEXUS_RELEASES__: JSON.stringify(mode === 'phone' ? [] : CHANGELOG.filter(e => !e.unreleased)
      .slice(0, 12).map(({ date, title }) => ({ date, title }))),
    __ORIEN_PACKS__: JSON.stringify(readPacks()) },
  build: {
    // Explicitly target the WebViews we support instead of Vite's newer defaults.
    target: ['safari15.2', 'ios16', 'chrome96', 'edge96', 'firefox102'],
    outDir: mode === 'desktop' ? 'dist-desktop' : mode === 'phone' ? 'dist-phone' : 'dist',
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
