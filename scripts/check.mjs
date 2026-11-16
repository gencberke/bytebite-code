import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
import { mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const env = { ...process.env, PATH: `${homedir()}/.cargo/bin:${process.env.PATH}` }
const output = resolve('artifacts/check', new Date().toISOString().replaceAll(':', '-'))
mkdirSync(output, { recursive: true })
const results = []
const run = (name, command, args) => {
  console.log(`Checking ${name}`)
  const result = spawnSync(command, args, { env, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
  writeFileSync(resolve(output, `${name}.log`), `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`)
  results.push({ name, status: result.status === 0 ? 'passed' : 'failed', exitCode: result.status })
  writeFileSync(resolve(output, 'results.json'), JSON.stringify(results, null, 2))
  if (result.status !== 0) {
    console.error(`${name} failed. ${output}\n${result.stderr ?? result.error ?? ''}`)
    process.exit(result.status ?? 1)
  }
}
run('documentation', 'pnpm', ['docs:check'])
run('rust-boundaries', 'pnpm', ['check:rust-boundaries'])
run('tooling-tests', 'pnpm', ['test:tooling'])
run('rust-format', 'cargo', ['fmt', '--all', '--check'])
run('ui-format', 'pnpm', ['format:check'])
run('rust-lint', 'cargo', ['clippy', '--workspace', '--all-targets', '--all-features', '--', '-D', 'warnings'])
run('normal-host', 'cargo', ['check', '-p', 'sphyrna-desktop', '--no-default-features'])
run('ui-lint', 'pnpm', ['lint'])
run('ui-system', 'pnpm', ['check:ui'])
run('contracts', 'cargo', ['run', '-p', 'sphyrna-contracts', '--bin', 'generate-contracts', '--', '--check'])
run('app-tests', 'pnpm', ['test:app'])
run('engine-integration', 'pnpm', ['test:engine'])
run('detail-stream-cost', 'node', ['tests/session-detail-cost.mjs'])
run('native-build-and-acceptance', 'pnpm', ['test:native'])
console.log(`All checks passed. Evidence: ${output}`)
