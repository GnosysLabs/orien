// iPhone builds of Wallet 2.0. The real app is Orien Wallet
// (network.orien.wallet), the same app as 1.x on the iPhone, so it updates in
// place and keeps the wallet, its Face ID password and its alerts.
//
//   node scripts/iphone.mjs --test     Simulator copy "Orien Test"
//                                     (network.orien.wallet.test), built with
//                                     ORIEN_TEST_ID, installed and opened in the
//                                     Simulator. Its own sandbox and Keychain;
//                                     it never sees a real wallet and never
//                                     signs up for alerts.
//   node scripts/iphone.mjs            Orien Wallet for the iPhone (signed .ipa).
//                                     Nothing is installed or uploaded.
//   node scripts/iphone.mjs --install  The same, then installs it over the app on
//                                     the paired iPhone (keeps the wallet).
//
// Build the real app, install it, or upload it to TestFlight only on the
// person's go.
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'darwin') throw new Error('Build the iPhone app on macOS.');
const root = fileURLToPath(new URL('../src-tauri/', import.meta.url));
const apple = resolve(root, 'gen/apple');
const test = process.argv.includes('--test');
const install = process.argv.includes('--install');
if (test && install) throw new Error('The test copy only goes to the Simulator.');

const identifier = test ? 'network.orien.wallet.test' : 'network.orien.wallet';
const productName = test ? 'Orien Test' : 'Orien Wallet';
const env = { ...process.env, CARGO_TARGET_DIR: resolve(root, 'target') };
for (const key of Object.keys(env)) {
  if (key.startsWith('TAURI_SIGNING_') || key === 'ORIEN_TEST_ID') delete env[key];
}
if (test) env.ORIEN_TEST_ID = identifier;

function run(tool, args, options = {}) {
  return execFileSync(tool, args, { cwd: root, stdio: 'inherit', env, ...options });
}
function read(tool, args) {
  return execFileSync(tool, args, { cwd: root, encoding: 'utf8', env }).trim();
}

// `tauri ios build` writes the bundle id and name into the Xcode project.
// The committed project is the real app's, so put it back after a test build.
const project = resolve(apple, 'orien-wallet.xcodeproj/project.pbxproj');
const committed = readFileSync(project);
mkdirSync(resolve(apple, 'assets'), { recursive: true });

let built;
try {
  const config = JSON.stringify({ identifier, productName });
  if (test) {
    run('cargo', ['tauri', 'ios', 'build', '--ci', '--debug', '--target', 'aarch64-sim', '--config', config]);
    built = resolve(apple, 'build/arm64-sim', productName + '.app');
  } else {
    run('cargo', ['tauri', 'ios', 'build', '--ci', '--target', 'aarch64', '--export-method', 'debugging', '--config', config]);
    const folder = resolve(apple, 'build/arm64');
    const ipa = readdirSync(folder).find(name => name.endsWith('.ipa'));
    if (!ipa) throw new Error('No .ipa in ' + folder);
    built = resolve(folder, ipa);
  }
} finally {
  writeFileSync(project, committed);
}
if (!existsSync(built)) throw new Error('Expected ' + built);

if (test) {
  const plist = resolve(built, 'Info.plist');
  const actual = read('plutil', ['-extract', 'CFBundleIdentifier', 'raw', plist]);
  if (actual !== identifier) throw new Error(`Test copy has bundle id ${actual}, not ${identifier}.`);
  // Boot an iPhone Simulator if none is running, then install and open.
  const devices = JSON.parse(read('xcrun', ['simctl', 'list', 'devices', 'available', '--json'])).devices;
  const phones = Object.values(devices).flat().filter(d => d.name.startsWith('iPhone'));
  let device = phones.find(d => d.state === 'Booted');
  if (!device) {
    device = phones.find(d => d.name === 'iPhone 15 Pro') ?? phones.at(-1);
    if (!device) throw new Error('No iPhone Simulator. Add one in Xcode > Settings > Components.');
    run('xcrun', ['simctl', 'boot', device.udid]);
  }
  run('open', ['-a', 'Simulator']);
  run('xcrun', ['simctl', 'install', device.udid, built]);
  run('xcrun', ['simctl', 'launch', device.udid, identifier]);
  console.log(`${built}\nRunning in ${device.name} (${device.udid}).`);
} else if (install) {
  const list = resolve(root, 'target/iphone-devices.json');
  run('xcrun', ['devicectl', 'list', 'devices', '--json-output', list], { stdio: 'ignore' });
  const iphones = JSON.parse(readFileSync(list, 'utf8')).result.devices
    .filter(d => d.hardwareProperties?.deviceType === 'iPhone' && d.connectionProperties?.pairingState === 'paired');
  if (iphones.length !== 1) throw new Error(`Found ${iphones.length} paired iPhones; expected one.`);
  run('xcrun', ['devicectl', 'device', 'install', 'app', '--device', iphones[0].identifier, built]);
  console.log(`${built}\nInstalled on ${iphones[0].deviceProperties?.name ?? 'the iPhone'}.`);
} else {
  console.log(built);
}

const trim = spawnSync('python3', [
  fileURLToPath(new URL('./trim-cargo-cache.py', import.meta.url)),
  '--apply', '--keep-gib', '6',
], { stdio: 'inherit' });
if (trim.error || trim.status !== 0) console.warn('Could not trim the local Cargo cache.');
