// Local arm64 / Intel build for this Mac. Never install, publish or launch it.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'darwin') throw new Error('Build the Mac app on macOS.');
const root = fileURLToPath(new URL('../src-tauri/', import.meta.url));
const target = resolve(root, 'target');
const bundle = resolve(target, 'release/bundle/macos/Orien Wallet 2.0.app');
const env = { ...process.env, CARGO_TARGET_DIR: target };
for (const key of Object.keys(env)) {
  if (key.startsWith('APPLE_') || key.startsWith('TAURI_SIGNING_')) delete env[key];
}
function run(tool, args) {
  execFileSync(tool, args, { cwd: root, stdio: 'inherit', env });
}
run('cargo', ['tauri', 'build', '--ci', '--bundles', 'app', '--no-sign', '--', '--locked']);
const plist = resolve(bundle, 'Contents/Info.plist');
const identifier = execFileSync('plutil', ['-extract', 'CFBundleIdentifier', 'raw', plist], { encoding: 'utf8' });
if (identifier.trim() !== 'network.orien.wallet2.preview') throw new Error('Unexpected bundle ID');
if (!readFileSync(resolve(bundle, 'Contents/Resources/icon.icns')).equals(readFileSync(resolve(root, '../../icons/icon.icns')))) {
  throw new Error('App icon differs from Orien Wallet');
}
run('codesign', ['--force', '--sign', '-', '--timestamp=none', bundle]);
run('codesign', ['--verify', '--strict', '--deep', bundle]);
console.log(bundle);
