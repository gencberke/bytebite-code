import { spawnSync } from 'node:child_process'
import { formatPaths } from './format-paths.mjs'
const result = spawnSync(
  'pnpm',
  [
    'exec',
    'prettier',
    process.argv.includes('--write') ? '--write' : '--check',
    '--no-error-on-unmatched-pattern',
    ...formatPaths
  ],
  { stdio: 'inherit' }
)
process.exit(result.status ?? 1)
