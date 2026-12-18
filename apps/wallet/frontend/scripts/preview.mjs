// Make a double-clickable, offline preview. Keep this separate from the
// native build so its asset loading and CSP are never changed.
import { createHash } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import { build } from 'vite';

const { output } = await build({
  mode: 'preview',
  // One file: also the crew glyphs, which the app loads one icon at a time.
  build: { write: false, modulePreload: false, assetsInlineLimit: Infinity, rollupOptions: { output: { codeSplitting: false } } },
});
const page = output.find(asset => asset.fileName === 'index.html');
const scripts = output.filter(asset => asset.type === 'chunk');
const styles = output.filter(asset => asset.fileName.endsWith('.css'));
if (!page || scripts.length !== 1 || styles.length !== 1 || output.length !== 3) {
  throw new Error('The preview needs a single self-contained bundle.');
}
const js = scripts[0].code.replace(/<\/script/gi, '<\\/script');
const hash = createHash('sha256').update(js).digest('base64');
const policy = "default-src 'none'; img-src data:; media-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'sha256-" + hash + "'";
const html = page.source
  .replace('<meta charset="UTF-8" />', tag => tag + '<meta http-equiv="Content-Security-Policy" content="' + policy + '">')
  .replace(/<script [^>]*><\/script>/, () => '<script type="module">' + js + '</script>')
  .replace(/<link rel="stylesheet"[^>]*>/, () => '<style>' + styles[0].source + '</style>');

await mkdir('dist', { recursive: true });
await writeFile('dist/Orien Wallet 2.0 Preview.html', html);
