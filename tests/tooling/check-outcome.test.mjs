import { spawnSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { delimiter } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { NATIVE_STEP, overallStatus, stepStatus, summaryLine } from '../../scripts/check-outcome.mjs'
import { cargoBin, runTool } from '../../scripts/toolchain.mjs'

const step = (name, exitCode) => ({ name, status: stepStatus(name, exitCode) })

test('only the native step may need a person, and only on exit 3', () => {
  assert.equal(stepStatus('ui-lint', 0), 'passed')
  assert.equal(stepStatus(NATIVE_STEP, 3), 'needs a person')
  assert.equal(stepStatus('ui-lint', 3), 'failed')
  assert.equal(stepStatus(NATIVE_STEP, 1), 'failed')
  // A killed or unstartable command has no exit code.
  assert.equal(stepStatus(NATIVE_STEP, null), 'failed')
})

test('a failure outranks a step that needs a person, which is never reported as all passed', () => {
  const clean = [step('ui-lint', 0), step(NATIVE_STEP, 0)]
  const manual = [step('ui-lint', 0), step(NATIVE_STEP, 3)]
  const broken = [step('ui-lint', 1), step(NATIVE_STEP, 3)]
  assert.equal(overallStatus(clean), 'passed')
  assert.equal(overallStatus(manual), 'no failure, needs a person')
  assert.equal(overallStatus(broken), 'failed')
  assert.match(summaryLine(clean, false), /^All 2 checks passed\.$/)
  assert.doesNotMatch(summaryLine(manual, false), /All/)
  assert.match(summaryLine(manual, false), /1 of 2 passed; native-build-and-acceptance still needs a person/)
  assert.match(summaryLine(broken, false), /^1 of 2 checks failed: ui-lint$/)
})

test('a quick pass says the native app run was left out', () => {
  assert.match(summaryLine([step('ui-lint', 0)], true), /native app run not included/)
})

test('--all alone fails before starting any checks', () => {
  const result = spawnSync(
    process.execPath,
    [fileURLToPath(new URL('../../scripts/check.mjs', import.meta.url)), '--all'],
    { cwd: tmpdir(), encoding: 'utf8' }
  )
  assert.equal(result.status, 2)
  assert.match(result.stderr, /--all requires --quick/)
  assert.equal(result.stdout, '')
})

// Check steps start cargo, pnpm and node through scripts/toolchain.mjs.
const printPath = `const names = Object.keys(process.env).filter((name) => name.toUpperCase() === 'PATH')
console.log(JSON.stringify({ names: process.platform === 'win32' ? names.length : 1, path: process.env.PATH }))`

test('a tool finds cargo first, in its own PATH entry, ahead of the inherited PATH', () => {
  const result = runTool('node', ['-e', printPath], { encoding: 'utf8' })
  assert.equal(result.status, 0, result.stderr)
  const seen = JSON.parse(result.stdout)
  assert.equal(seen.names, 1)
  assert.deepEqual(seen.path.split(delimiter), [cargoBin, ...process.env.PATH.split(delimiter)])
})

test('pnpm starts without a shell and passes arguments through unchanged', () => {
  const args = ['two words', '"quoted"', '%PATH%', 'a&b', 'c|d', '^', '$HOME']
  const echo = ['exec', 'node', '-e', 'console.log(JSON.stringify(process.argv.slice(1)))', ...args]
  const direct = runTool('pnpm', echo, { encoding: 'utf8' })
  assert.equal(direct.status, 0, `${direct.error ?? ''}${direct.stderr}`)
  assert.deepEqual(JSON.parse(direct.stdout.trim().split('\n').at(-1)), args)

  // Run directly with node, as `node scripts/check.mjs` is: no pnpm started this process.
  const environment = Object.fromEntries(Object.entries(process.env).filter(([name]) => name !== 'npm_execpath'))
  const nested = spawnSync(
    process.execPath,
    [
      '--input-type=module',
      '-e',
      `import { runTool } from ${JSON.stringify(new URL('../../scripts/toolchain.mjs', import.meta.url).href)}
const result = runTool('pnpm', ${JSON.stringify(echo)}, { stdio: 'inherit' })
process.exit(result.error ? 70 : (result.status ?? 1))`
    ],
    { env: environment, encoding: 'utf8' }
  )
  assert.equal(nested.status, 0, nested.stderr)
  assert.deepEqual(JSON.parse(nested.stdout.trim().split('\n').at(-1)), args)
})
