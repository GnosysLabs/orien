// Local arm64 / Intel build for this Mac. Never install, publish or launch it.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'darwin') throw new Error('Build the Mac app on macOS.');
const root = fileURLToPath(new URL('../src-tauri/', import.meta.url));
const target = resolve(root, 'target');
const live = process.argv.includes('--live');
const productName = live ? 'Orien Wallet 2.0 Live' : 'Orien Wallet 2.0';
const identifier = live ? 'network.orien.wallet2.live' : 'network.orien.wallet2.preview';
const bundle = resolve(target, 'release/bundle/macos', productName + '.app');
const env = { ...process.env, CARGO_TARGET_DIR: target };
for (const key of Object.keys(env)) {
  if (key.startsWith('APPLE_') || key.startsWith('TAURI_SIGNING_')) delete env[key];
}
function run(tool, args) {
  execFileSync(tool, args, { cwd: root, stdio: 'inherit', env });
}
// The shipped config is Orien Wallet itself (network.orien.wallet). Local
// builds keep their own name and ID so they never replace or log out the
// installed wallet.
const args = ['tauri', 'build', '--ci', '--bundles', 'app', '--no-sign', '--config', JSON.stringify({ productName, identifier, bundle: { createUpdaterArtifacts: false } })];
if (live) {
  env.ORIEN_LIVE_NODE = execFileSync('which', ['node'], { encoding: 'utf8' }).trim();
  env.VITE_ORIEN_LIVE = 'true';
  args.push('--features', 'live');
}
run('cargo', [...args, '--', '--locked']);
const plist = resolve(bundle, 'Contents/Info.plist');
const actual = execFileSync('plutil', ['-extract', 'CFBundleIdentifier', 'raw', plist], { encoding: 'utf8' });
if (actual.trim() !== identifier) throw new Error('Unexpected bundle ID');
if (!readFileSync(resolve(bundle, 'Contents/Resources/icon.icns')).equals(readFileSync(resolve(root, '../../icons/icon.icns')))) {
  throw new Error('App icon differs from Orien Wallet');
}
// Keep the same RandomX JIT permission when signing the local and Live builds.
run('codesign', ['--force', '--sign', '-', '--timestamp=none', '--entitlements', resolve(root, '../../Entitlements.plist'), bundle]);
run('codesign', ['--verify', '--strict', '--deep', bundle]);
console.log(bundle);
