// Renders still frames of profile effects to PNG contact sheets, with timing:
//   node dev-fx/shot.mjs <key|all> [--size 760x240] [--t 1,2.5,5,9] [--dense 1] [--banner plain|photo] [--dpr 1] [--out /tmp/fx-shots]
// Builds the preview first (dev-fx/build.mjs). Each sheet shows the effect
// over a mock profile header at each time; ms is update+draw per frame.
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createRequire } from 'node:module';
// Playwright isn't a dependency of the wallet: use the one installed on the machine.
const { chromium } = createRequire(import.meta.url)('playwright');

const args = process.argv.slice(2), opt = (name, fallback) => { const i = args.indexOf('--' + name); return i >= 0 ? args[i + 1] : fallback; };
const key = args[0] || 'all';
const [w, h] = opt('size', '760x240').split('x').map(Number);
const times = opt('t', '1,2.5,5,9').split(',').map(Number);
const dense = +opt('dense', '1'), banner = opt('banner', 'plain'), dpr = +opt('dpr', '1');
const outDir = resolve(opt('out', '/tmp/fx-shots'));
const html = resolve(import.meta.dirname, 'out/shot.html');
if (!args.includes('--no-build')) execFileSync('node', [resolve(import.meta.dirname, 'build.mjs'), html], { stdio: 'inherit' });
mkdirSync(outDir, { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage();
const errors = [];
page.on('pageerror', e => errors.push(String(e)));
page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('file://' + html + '?shot=1');
const keys = key === 'all' ? await page.evaluate(() => window.fxKeys) : key.split(',');
for (const k of keys) {
  const { png, ms } = await page.evaluate(([k, w, h, times, dense, banner, dpr]) => window.fxShot(k, w, h, times, dense, banner, dpr), [k, w, h, times, dense, banner, dpr]);
  const file = resolve(outDir, `${k}-${w}x${h}${banner === 'photo' ? '-photo' : ''}.png`);
  writeFileSync(file, Buffer.from(png.split(',')[1], 'base64'));
  console.log(`${k}: ${ms} ms/frame -> ${file}`);
}
if (errors.length) console.log('Errors:\n' + errors.join('\n'));
await browser.close();
