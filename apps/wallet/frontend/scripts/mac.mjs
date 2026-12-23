// Local arm64 / Intel build for this Mac. Never install or publish it.
// `--test` makes a fully separate test copy (Orien Wallet Test,
// network.orien.wallet.test): its own profile folder, command-line wallet and
// Keychain items, no login item and no updates, so launching it never touches
// the installed wallet. The build is checked to really carry its test id, and
// a network.orien.wallet.test bundle without one refuses to start. Use only
// --test builds for click-through checks, and only in a throwaway macOS user
// (with its own login Keychain), never the person's own account.
// `--live` (the hot-reload app) is kept apart and checked the same way.
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'darwin') throw new Error('Build the Mac app on macOS.');
const root = fileURLToPath(new URL('../src-tauri/', import.meta.url));
const target = resolve(root, 'target');
const live = process.argv.includes('--live');
const test = process.argv.includes('--test');
if (live && test) throw new Error('Pick --live or --test, not both.');
const native = process.argv.includes('--native-walletconnect');
if (native && !test) throw new Error('Use --test for native WalletConnect experiments.');
const productName = native ? 'Orien Wallet Connect Test' : test ? 'Orien Wallet Test' : live ? 'Orien Wallet 2.0 Live' : 'Orien Wallet 2.0';
const identifier = native ? 'network.orien.wallet.test.connect' : test ? 'network.orien.wallet.test' : live ? 'network.orien.wallet2.live' : 'network.orien.wallet2.preview';
const bundle = resolve(target, 'release/bundle/macos', productName + '.app');
const env = { ...process.env, CARGO_TARGET_DIR: target };
for (const key of Object.keys(env)) {
  if (key.startsWith('APPLE_') || key.startsWith('TAURI_SIGNING_') || key === 'ORIEN_TEST_ID') delete env[key];
}
// Live keeps its own wallet too, never the installed one's.
if (test || live) env.ORIEN_TEST_ID = identifier;
function run(tool, args) {
  execFileSync(tool, args, { cwd: root, stdio: 'inherit', env });
}
// The shipped config is Orien Wallet itself (network.orien.wallet). Local
// builds keep their own name and ID so they never replace or log out the
// installed wallet.
const args = ['tauri', 'build', '--ci', '--bundles', 'app', '--no-sign', '--config', JSON.stringify({ productName, identifier, bundle: { createUpdaterArtifacts: false } })];
if (native) {
  env.VITE_ORIEN_MAC_WALLETCONNECT = 'true';
  args.push('--features', 'native-walletconnect', '--config', JSON.stringify({
    plugins: { 'deep-link': { desktop: { schemes: ['orienwallet'] } } },
  }));
}
if (live) {
  env.ORIEN_LIVE_NODE = execFileSync('which', ['node'], { encoding: 'utf8' }).trim();
  env.VITE_ORIEN_LIVE = 'true';
  args.push('--features', 'live');
}
run('cargo', [...args, '--', '--locked']);
const plist = resolve(bundle, 'Contents/Info.plist');
const actual = execFileSync('plutil', ['-extract', 'CFBundleIdentifier', 'raw', plist], { encoding: 'utf8' });
if (actual.trim() !== identifier) throw new Error('Unexpected bundle ID');
if (native) {
  const schemes = execFileSync('plutil', ['-extract', 'CFBundleURLTypes', 'json', '-o', '-', plist], { encoding: 'utf8' });
  if (!JSON.parse(schemes).some(type => type.CFBundleURLSchemes.includes('orienwallet'))) {
    throw new Error('WalletConnect URL scheme missing from test bundle');
  }
}
if (!readFileSync(resolve(bundle, 'Contents/Resources/icon.icns')).equals(readFileSync(resolve(root, '../../icons/icon.icns')))) {
  throw new Error('App icon differs from Orien Wallet');
}
if (test || live) {
  // The id must be compiled in, or the copy would read the real wallet.
  const exe = execFileSync('plutil', ['-extract', 'CFBundleExecutable', 'raw', resolve(bundle, 'Contents/Info.plist')], { encoding: 'utf8' }).trim();
  const binary = resolve(bundle, 'Contents/MacOS', exe);
  const built = execFileSync(binary, ['--test-id'], { encoding: 'utf8', env: {} }).trim();
  if (built !== identifier) throw new Error(`${productName} is not isolated (got "${built}"). Run cargo clean and rebuild.`);
}
// Keep the same RandomX JIT permission when signing the local and Live builds.
run('codesign', ['--force', '--sign', '-', '--timestamp=none', '--entitlements', resolve(root, '../../Entitlements.plist'), bundle]);
run('codesign', ['--verify', '--strict', '--deep', bundle]);
console.log(bundle);

const trim = spawnSync('python3', [
  fileURLToPath(new URL('./trim-cargo-cache.py', import.meta.url)),
  '--apply', '--keep-gib', '6',
], { stdio: 'inherit' });
if (trim.error || trim.status !== 0) console.warn('Could not trim the local Cargo cache.');
