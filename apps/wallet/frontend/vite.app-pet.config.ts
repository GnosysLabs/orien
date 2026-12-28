import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { compile } from 'svelte/compiler';
import { defineConfig } from 'vite';

// Builds what draws an Orien inside mini apps (src/miniapps/pet.ts) as one
// plain script for the wallet to put in an app's page. No Svelte goes along:
// only Orien.svelte's styles, taken from the component as it is.
const component = resolve(import.meta.dirname, 'src/features/pets/Orien.svelte');
export default defineConfig({
  plugins: [{
    name: 'orien-css',
    resolveId: id => id === 'virtual:orien-css' ? '\0orien-css' : undefined,
    load(id) {
      if (id !== '\0orien-css') return;
      const { css } = compile(readFileSync(component, 'utf8'), { filename: 'Orien.svelte', cssHash: () => 'orien-own' });
      // Unneeded in a shadow of its own, as is all of the egg's.
      const plain = css!.code.replaceAll('.orien-own', '').replace(/\/\*[^]*?\*\//g, '').replace(/\s*\n\s*/g, '\n')
        .split('\n').filter(line => !line.startsWith('.creature .egg')).join('\n');
      return `export default ${JSON.stringify(plain)}`;
    },
  }],
  build: {
    target: ['safari15.2', 'chrome96', 'edge96', 'firefox102'],
    outDir: resolve(import.meta.dirname, '../src/miniapps'),
    emptyOutDir: false,
    copyPublicDir: false,
    lib: { entry: resolve(import.meta.dirname, 'src/miniapps/pet.ts'), name: 'OrienPet', formats: ['iife'], fileName: () => 'orien-pet.js' },
  },
});
