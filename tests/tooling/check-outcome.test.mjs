import { spawnSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { NATIVE_STEP, overallStatus, stepStatus, summaryLine } from '../../scripts/check-outcome.mjs'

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
