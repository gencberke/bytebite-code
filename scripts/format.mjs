import { spawnSync } from 'node:child_process'
import { formatPaths } from './format-paths.mjs'
import { toolCommand } from './toolchain.mjs'
const result = spawnSync(
  ...toolCommand('pnpm', [
    'exec',
    'prettier',
    process.argv.includes('--write') ? '--write' : '--check',
    '--no-error-on-unmatched-pattern',
    ...formatPaths
  ]),
  { stdio: 'inherit' }
)
if (result.error) console.error(`prettier could not start: ${result.error.message}`)
process.exit(result.status ?? 1)
