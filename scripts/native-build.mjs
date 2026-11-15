import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
const env = {
  ...process.env,
  PATH: `${homedir()}/.cargo/bin:${process.env.PATH}`,
  VITE_SPHYRNA_ACCEPTANCE: '1'
}
const peer = spawnSync(
  'cargo',
  ['build', '-p', 'sphyrna-provider-test-support', '-p', 'sphyrna-codex', '-p', 'sphyrna-runtime', '--bins'],
  {
    stdio: 'inherit',
    env
  }
)
if (peer.status !== 0) process.exit(peer.status ?? 1)
const result = spawnSync(
  'pnpm',
  [
    '--dir',
    'apps/desktop',
    'tauri',
    'build',
    '--debug',
    '--no-bundle',
    '--features',
    'acceptance',
    '--config',
    'src-tauri/tauri.acceptance.conf.json'
  ],
  {
    stdio: 'inherit',
    env
  }
)
process.exit(result.status ?? 1)
