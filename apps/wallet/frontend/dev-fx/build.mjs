// Builds the profile effects preview into one self-contained page:
//   node dev-fx/build.mjs [out.html]       (default dev-fx/out/index.html)
// It runs the real effects from src/features/looks/fx (see fx/index.ts).
import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { build } from 'vite';

const here = import.meta.dirname;
const result = await build({
  configFile: false, logLevel: 'warn', root: here,
  build: { write: false, minify: true, lib: { entry: resolve(here, 'main.ts'), formats: ['iife'], name: 'fxPreview', fileName: () => 'fx.js' } },
});
const code = (Array.isArray(result) ? result[0] : result).output.find(o => o.type === 'chunk').code;
const out = resolve(process.argv[2] || resolve(here, 'out/index.html'));
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, `<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Profile effects</title>
<meta name="claude:search" content="A live preview of animated profile effects for a crypto wallet's points shop: aurora, sunbeams, nebula, fireworks, black hole, galaxy, hellfire, thunderstorm and more, each drawn on a canvas over a dark profile header. Pick an effect to see it on a full profile, a mini profile card and a shop tile, with or without a photo banner."></head><body><script>${code.replace(/<\/script/g, '<\\/script')}</script></body></html>\n`);
console.log(`preview -> ${out}`);
