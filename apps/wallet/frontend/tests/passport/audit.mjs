// pnpm test:passport:audit [--deployment]
// Everything is local unless --deployment is specified. That option includes
// two signed-out GETs using the Live client's native HTTP implementation.
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

const deployment = process.argv.includes('--deployment');
const run = (file, args, options = {}) => execFileSync(file, args, { stdio: 'inherit', ...options });
run(process.execPath, ['--experimental-strip-types', '--test', '--test-reporter=dot', 'tests/passport.test.ts']);
run('cargo', ['test', '--locked', '-p', 'orien-market', '--lib', '--test', 'community', '--',
  'passport', 'badges::tests', 'builder_counts_only_distinct_accepted_project_types',
  'night_seal_needs', 'crew_rays_stop_at_the_weekly_cap', 'referral_rewards_need_ten_distinct_checkpoints',
], { cwd: resolve('../../..') });

const native = resolve('src-tauri');
run('cargo', ['test', '--release', '--locked', '--features', 'live', '--lib', 'passport_', '--',
  ...(deployment ? ['--include-ignored'] : []),
], { cwd: native, env: {
  ...process.env, CARGO_TARGET_DIR: resolve(native, 'target'), ORIEN_LIVE_NODE: process.execPath,
  ORIEN_TEST_ID: 'network.orien.wallet2.live', VITE_ORIEN_LIVE: 'true',
} });
run(process.execPath, ['tests/passport/run.mjs']);
